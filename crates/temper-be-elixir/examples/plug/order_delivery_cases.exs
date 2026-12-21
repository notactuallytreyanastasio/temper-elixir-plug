Code.require_file("chunk_transport.exs", __DIR__)
Code.require_file("order_delivery_inputs.exs", __DIR__)

defmodule Consumer.OrderDeliveryTest do
  use ExUnit.Case, async: true

  @bytes <<0, 255, 1, 128, 2, 3>>

  test "the export stops at the first failed write and preserves binary iodata" do
    parts = [[<<0>>, [255, 1]], [128 | <<2>>], <<3>>]
    chunks = [[], hd(parts), [[], ""], Enum.at(parts, 1), "", List.last(parts)]
    reason = {:closed, <<255, 0>>}

    for method <- [:get, :head],
        {input, transport, writes, expected} <- [
          {[], {0, reason}, [], ""},
          {[[], [[], ""]], {0, reason}, [], ""},
          {chunks, :ack, parts, ""},
          {chunks, {3, reason}, parts, @bytes},
          {chunks, {0, reason}, Enum.take(parts, 1), :error},
          {chunks, {1, reason}, Enum.take(parts, 2), :error},
          {chunks, {2, reason}, parts, :error}
        ] do
      compare(fn {client, api, orders} ->
        request = client.conn(method, "/orders/export")
        conn = %{request | adapter: {Consumer.ChunkTransport, {request.adapter, transport}}}
        pending = orders.audit_order(conn, "streaming")
        result = Consumer.OrderDeliveryInputs.deliver(pending, orders, api, "chunks", "", input)
        assert_received {:stream, {:start, 200, headers}}
        assert {"x-order-audit", "streaming"} in headers
        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}

        for data <- writes do
          assert_received {:stream, {:write, actual}}
          assert actual === data
        end

        refute_received {:stream, _}

        if expected == :error do
          assert result === {:error, reason}
          result
        else
          sent = result
          assert sent.state == :chunked
          assert sent.resp_body == if(method == :head, do: "", else: expected)
          {sent.status, sent.resp_headers, sent.resp_body}
        end
      end)
    end
  end

  @tag :tmp_dir
  test "file production stops on error and releases the reader", %{tmp_dir: dir} do
    path = Path.join(dir, "source.bin")
    File.write!(path, @bytes)

    for method <- [:get, :head],
        {count, fail_at, transport, expected} <- [
          {0, nil, {0, :closed}, []},
          {3, nil, {3, :closed}, [0, 1, 2]},
          {3, nil, {0, :closed}, [0]},
          {3, 2, {1, :closed}, [0, 1]},
          {3, 0, {3, :closed}, [0]},
          {3, 1, {3, :closed}, [0, 1]}
        ] do
      compare(fn {client, api, orders} ->
        request = client.conn(method, "/orders/export")
        conn = %{request | adapter: {Consumer.ChunkTransport, {request.adapter, transport}}}

        run = fn ->
          File.open!(path, [:read, :binary], fn file ->
            send(self(), {:file, file, Process.monitor(file)})

            produce = fn index ->
              send(self(), {:stream, {:pull, index}})
              if index == fail_at, do: raise("read failed")
              IO.binread(file, 2)
            end

            Consumer.OrderDeliveryInputs.stream(conn, orders, api, "chunks", path, count, produce)
          end)
        end

        result =
          cond do
            fail_at in expected ->
              assert_raise RuntimeError, "read failed", run
              :read_error

            length(expected) < count ->
              assert {:error, :closed} = run.()

            true ->
              sent = run.()
              assert sent.resp_body == if(method == :head or count == 0, do: "", else: @bytes)
              {sent.state, sent.resp_body}
          end

        assert_received {:file, file, monitor}
        assert_receive {:DOWN, ^monitor, :process, ^file, _}, 1000
        assert_received {:stream, {:start, 200, _}}
        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}

        events =
          Enum.flat_map(expected, fn i ->
            if i == fail_at do
              [{:pull, i}]
            else
              [{:pull, i}, {:write, binary_part(@bytes, i * 2, 2)}]
            end
          end)

        for event <- events do
          assert_received {:stream, actual}
          assert actual === event
        end

        refute_received {:stream, _}
        result
      end)
    end
  end

  # Plug.Test reads to EOF. Cowboy treats :all as the entire file size,
  # so the live endpoint always supplies an explicit count for offsets.
  @tag :tmp_dir
  test "the connected four-argument send_file preserves Plug.Test offset semantics", %{
    tmp_dir: dir
  } do
    path = Path.join(dir, "records.bin")
    File.write!(path, @bytes)

    for method <- [:get, :head], offset <- [0, 3, 5] do
      compare(fn {client, _api, orders} ->
        conn = client.conn(method, "/orders/export")

        sent =
          case orders do
            Consumer.OrderReference ->
              Plug.Conn.send_file(conn, 206, path, offset)

            Temper.Orders ->
              alias Temper.Orders.Http.Connection
              conn |> Connection.new() |> Connection.send_file_from(206, path, offset)
          end

        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
        assert sent.state == :file
        expected = if method == :head, do: "", else: binary_part(@bytes, offset, 6 - offset)
        assert {206, _, ^expected} = response = client.sent_resp(conn)
        response
      end)
    end
  end

  @tag :tmp_dir
  test "the export path is supplied by the listener and unknown modes never open it", %{
    tmp_dir: dir
  } do
    path = Path.join(dir, "order.bin")
    File.write!(path, @bytes)

    for method <- [:get, :head],
        {mode, status, body} <- [
          {"response", 200, "initial"},
          {"tail", 206, <<128, 2, 3>>},
          {"unknown", 404, "unknown export"}
        ] do
      compare(fn {client, _api, orders} ->
        conn = client.conn(method, "/orders/export")
        file = if mode == "tail", do: path, else: path <> ".missing"

        assert {:ok, sent} =
                 orders.export_order(
                   conn,
                   mode,
                   file,
                   1,
                   fn _ -> flunk("unexpected read") end,
                   &{:ok, &1},
                   fn _ -> flunk("unexpected stream") end,
                   fn _, _ -> flunk("unexpected write") end
                 )

        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
        assert sent.state == if(mode == "tail", do: :file, else: :sent)
        expected = if method == :head, do: "", else: body
        assert {^status, _, ^expected} = response = client.sent_resp(conn)
        response
      end)
    end
  end

  @tag :tmp_dir
  test "file and chunk callbacks can retry before delivery", %{tmp_dir: dir} do
    path = Path.join(dir, "order.bin")
    File.write!(path, @bytes)

    for method <- [:get, :head],
        mode <- [:chunked, :file, :range],
        failure <- [:header, :state, :cookie] do
      compare(&retry(&1, method, mode, failure, path))
    end
  end

  @tag :tmp_dir
  test "the outer callback can repair the state and cookie in a single send", %{tmp_dir: dir} do
    path = Path.join(dir, "order.bin")
    File.write!(path, @bytes)

    for method <- [:get, :head],
        {mode, state} <- [
          {"response", :sent},
          {"chunks", :chunked},
          {"file", :file},
          {"range", :file}
        ] do
      compare(fn {client, api, orders} ->
        original = client.conn(method, "/orders/export")

        pending =
          original
          |> orders.audit_order("corrected")
          |> Consumer.OrderDeliveryInputs.repair(api, mode)

        sent = Consumer.OrderDeliveryInputs.deliver(pending, orders, api, mode, path)

        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
        assert sent.state == state
        assert sent.status == if(mode == "range", do: 206, else: 202)
        assert sent.resp_body == expected_bytes(method, mode)
        assert api.get_resp_header(sent, "x-order-audit") == ["corrected"]
        assert api.get_resp_header(sent, "x-repaired") == [mode]
        assert api.get_resp_header(sent, "set-cookie") == ["export=ready; path=/; HttpOnly"]

        if state == :chunked do
          assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(original) end
        else
          assert client.sent_resp(original) == {sent.status, sent.resp_headers, sent.resp_body}
        end

        {sent.state, sent.status, sent.resp_headers, sent.resp_body}
      end)
    end
  end

  @tag :tmp_dir
  test "the original request owns delivery even when a hook swaps the adapter and owner", %{
    tmp_dir: dir
  } do
    path = Path.join(dir, "order.bin")
    File.write!(path, @bytes)

    for method <- [:get, :head],
        mode <- [:response, :chunked, :file, :range],
        result <- [:send, :reject] do
      compare(&swap_owner(&1, method, mode, result, path))
    end
  end

  # Each request is created in its own process. The caller sends the
  # inspection message after delivery, so it follows any adapter messages
  # and owner notifications from that same caller in the mailbox.
  defp request_owner(client, method) do
    caller = self()

    task =
      Task.async(fn ->
        conn = client.conn(method, "/orders/export")
        send(caller, {self(), conn})

        receive do
          {:inspect_delivery, expected} ->
            if expected != :none, do: assert_received({:plug_conn, :sent})
            refute_received {:plug_conn, :sent}

            if expected == :complete do
              client.sent_resp(conn)
            else
              assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(conn) end
              nil
            end
        end
      end)

    pid = task.pid
    assert_receive {^pid, conn}, 1000
    {task, conn}
  end

  defp swap_owner({client, api, orders}, method, mode, result, path) do
    {owner, original} = request_owner(client, method)
    {other, replacement} = request_owner(client, if(method == :head, do: :get, else: :head))
    status = if mode == :range, do: 206, else: 201

    pending =
      original
      |> orders.audit_order("corrected")
      |> api.register_before_send(fn prepared ->
        changed = Consumer.OrderDeliveryInputs.swap(prepared, replacement, api, status)
        if result == :reject, do: %{changed | state: :unset}, else: changed
      end)

    sent =
      case result do
        :send ->
          deliver(orders, api, pending, mode, path)

        :reject ->
          assert_raise ArgumentError,
                       "cannot send/change response from run_before_send callback",
                       fn ->
                         deliver(orders, api, pending, mode, path)
                       end

          nil
      end

    expected =
      cond do
        result == :reject -> :none
        mode == :chunked -> :chunked
        true -> :complete
      end

    send(owner.pid, {:inspect_delivery, expected})
    send(other.pid, {:inspect_delivery, :none})
    refute_received {:plug_conn, :sent}
    assert Task.await(other) == nil
    observed = Task.await(owner)

    if sent do
      assert sent.owner == other.pid
      assert sent.status == status
      assert api.get_resp_header(sent, "x-order-audit") == ["corrected"]
      assert api.get_resp_header(sent, "x-source") == ["callback"]
      expected = expected_bytes(method, mode)
      assert sent.resp_body == expected
      response = if mode != :chunked, do: {status, sent.resp_headers, expected}
      assert observed == response
      {observed, sent.state, sent.resp_headers, sent.resp_body}
    else
      assert observed == nil
    end
  end

  # The replacement package owns Plug's module names. Only the two
  # side-by-side builds also have an upstream adapter in the same VM.
  if Code.ensure_loaded?(Temper.Plug.Test) do
    defp compare(run) do
      reference = {Plug.Test, Plug.Conn, Consumer.OrderReference}
      generated = {Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}
      assert run.(generated) === run.(reference)
    end
  else
    defp compare(run), do: run.({Plug.Test, Plug.Conn, Temper.Orders})
  end

  @tag :tmp_dir
  test "a missing file fails after callbacks on GET and is never opened on HEAD", %{tmp_dir: dir} do
    for mode <- [:file, :range], method <- [:get, :head] do
      compare(&missing_file(&1, method, mode, dir))
    end
  end

  defp missing_file({client, api, orders}, method, mode, dir) do
    path = Path.join(dir, "#{client}-#{method}-#{mode}.bin")
    trace = make_ref()
    status = if mode == :range, do: 206, else: 200

    pending =
      client.conn(method, "/orders/export")
      |> api.register_before_send(fn conn ->
        send(self(), {trace, conn.state, api.get_resp_header(conn, "x-order-audit")})
        conn
      end)
      |> orders.audit_order("checked")

    unless method == :head do
      error = assert_raise File.Error, fn -> deliver(orders, api, pending, mode, path) end
      assert error.reason == :enoent
      assert_received {^trace, :set_file, ["checked"]}
      refute_received {^trace, _, _}
      refute_received {:plug_conn, :sent}
      assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(pending) end
      File.write!(path, @bytes)
    end

    sent = deliver(orders, api, pending, mode, path)
    assert_received {^trace, :set_file, ["checked"]}
    refute_received {^trace, _, _}
    assert_received {:plug_conn, :sent}
    refute_received {:plug_conn, :sent}
    assert sent.state == :file
    assert {^status, headers, body} = response = client.sent_resp(pending)
    assert {"x-order-audit", "checked"} in headers
    assert body == expected_bytes(method, mode)
    response
  end

  defp expected_bytes(:head, _), do: ""
  defp expected_bytes(:get, :response), do: "callback"
  defp expected_bytes(:get, "response"), do: "repaired"
  defp expected_bytes(:get, mode) when mode in [:range, "range"], do: <<255, 1, 128>>
  defp expected_bytes(:get, _), do: @bytes

  defp retry({client, api, orders}, method, mode, failure, path) do
    trace = make_ref()
    status = if mode == :range, do: 206, else: 200
    pending = if mode == :chunked, do: :set_chunked, else: :set_file

    observe = fn phase ->
      fn conn ->
        values = api.get_resp_header(conn, "x-order-audit")
        send(self(), {trace, phase, conn.state, conn.status, values})
        conn
      end
    end

    original =
      client.conn(method, "/orders/export")
      |> api.register_before_send(observe.(:outer))

    # An invalid header raises mid-chain. A state change is detected only
    # after the remaining callbacks have seen the replacement response.
    oversized = api.put_resp_cookie(original, "overflow", String.duplicate("a", 4097))

    broken =
      case failure do
        :header -> orders.audit_order(original, "bad\nlabel")
        :cookie -> oversized
        :state -> api.register_before_send(oversized, &api.resp(&1, 409, "replacement"))
      end
      |> api.register_before_send(observe.(:inner))

    exception =
      case failure do
        :header -> Module.concat(original.__struct__, InvalidHeaderError)
        :cookie -> Module.concat(original.__struct__, CookieOverflowError)
        :state -> ArgumentError
      end

    error =
      assert_raise exception, fn -> deliver(orders, api, broken, mode, path <> ".missing") end

    assert_received {^trace, :inner, ^pending, ^status, []}

    if failure == :state do
      assert Exception.message(error) ==
               "cannot send/change response from run_before_send callback"

      assert_received {^trace, :outer, :set, 409, []}
    end

    if failure == :cookie, do: assert_received({^trace, :outer, ^pending, ^status, []})
    refute_received {^trace, _, _, _, _}
    refute_received {:plug_conn, :sent}
    assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(original) end

    ready =
      original |> orders.audit_order("corrected") |> api.register_before_send(observe.(:inner))

    sent = deliver(orders, api, ready, mode, path)
    assert_received {^trace, first, ^pending, ^status, []}
    assert first == :inner
    assert_received {^trace, :outer, ^pending, ^status, ["corrected"]}
    assert_received {:plug_conn, :sent}
    refute_received {:plug_conn, :sent}
    refute_received {^trace, _, _, _, _}
    assert api.get_resp_header(original, "x-order-audit") == []
    assert api.get_resp_header(sent, "x-order-audit") == ["corrected"]
    assert api.get_resp_header(sent, "set-cookie") == []
    assert sent.status == status
    assert sent.state == if(mode == :chunked, do: :chunked, else: :file)
    assert sent.resp_body == expected_bytes(method, mode)

    if mode == :chunked do
      assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(original) end
    else
      assert client.sent_resp(original) == {status, sent.resp_headers, sent.resp_body}
    end

    {Exception.message(error), sent.state, sent.status, sent.resp_headers, sent.resp_body}
  end

  defp deliver(orders, api, conn, mode, path) do
    name = if mode == :chunked, do: "chunks", else: Atom.to_string(mode)
    Consumer.OrderDeliveryInputs.deliver(conn, orders, api, name, path)
  end
end
