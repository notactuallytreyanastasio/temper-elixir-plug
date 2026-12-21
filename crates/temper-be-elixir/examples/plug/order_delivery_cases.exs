Code.require_file("order_delivery_inputs.exs", __DIR__)

defmodule Consumer.OrderDeliveryTest do
  use ExUnit.Case, async: true

  @bytes <<0, 255, 1, 128, 2, 3>>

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
      compare(fn {client, api, audit} ->
        original = client.conn(method, "/orders/export")

        pending =
          original
          |> audit.("corrected")
          |> Consumer.OrderDeliveryInputs.repair(api, mode)

        sent =
          case mode do
            "response" -> api.send_resp(pending, 200, "initial")
            "chunks" -> deliver(api, pending, :chunked, path)
            "file" -> deliver(api, pending, :file, path)
            "range" -> deliver(api, pending, :range, path)
          end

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

  defp swap_owner({client, api, audit}, method, mode, result, path) do
    {owner, original} = request_owner(client, method)
    {other, replacement} = request_owner(client, if(method == :head, do: :get, else: :head))
    status = if mode == :range, do: 206, else: 201

    pending =
      original
      |> audit.("corrected")
      |> api.register_before_send(fn prepared ->
        changed = Consumer.OrderDeliveryInputs.swap(prepared, replacement, api, status)
        if result == :reject, do: %{changed | state: :unset}, else: changed
      end)

    sent =
      case result do
        :send ->
          deliver(api, pending, mode, path)

        :reject ->
          assert_raise ArgumentError,
                       "cannot send/change response from run_before_send callback",
                       fn ->
                         deliver(api, pending, mode, path)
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
      reference = {Plug.Test, Plug.Conn, &Consumer.OrderReference.audit_order/2}
      generated = {Temper.Plug.Test, Temper.Plug.Conn, &Temper.Orders.audit_order/2}
      assert run.(generated) === run.(reference)
    end
  else
    defp compare(run), do: run.({Plug.Test, Plug.Conn, &Temper.Orders.audit_order/2})
  end

  @tag :tmp_dir
  test "a missing file fails after callbacks on GET and is never opened on HEAD", %{tmp_dir: dir} do
    for mode <- [:file, :range], method <- [:get, :head] do
      compare(&missing_file(&1, method, mode, dir))
    end
  end

  defp missing_file({client, api, audit}, method, mode, dir) do
    path = Path.join(dir, "#{client}-#{method}-#{mode}.bin")
    trace = make_ref()
    status = if mode == :range, do: 206, else: 200

    pending =
      client.conn(method, "/orders/export")
      |> api.register_before_send(fn conn ->
        send(self(), {trace, conn.state, api.get_resp_header(conn, "x-order-audit")})
        conn
      end)
      |> audit.("checked")

    unless method == :head do
      error = assert_raise File.Error, fn -> deliver(api, pending, mode, path) end
      assert error.reason == :enoent
      assert_received {^trace, :set_file, ["checked"]}
      refute_received {^trace, _, _}
      refute_received {:plug_conn, :sent}
      assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(pending) end
      File.write!(path, @bytes)
    end

    sent = deliver(api, pending, mode, path)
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

  defp retry({client, api, audit}, method, mode, failure, path) do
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
        :header -> audit.(original, "bad\nlabel")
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

    error = assert_raise exception, fn -> deliver(api, broken, mode, path <> ".missing") end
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

    ready = original |> audit.("corrected") |> api.register_before_send(observe.(:inner))
    sent = deliver(api, ready, mode, path)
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

  defp deliver(api, conn, :response, _), do: api.send_resp(conn, 200, "initial")

  defp deliver(api, conn, :chunked, _) do
    started = api.send_chunked(conn, 200)
    {:ok, first} = api.chunk(started, [<<0>>, [255, 1]])
    {:ok, last} = api.chunk(first, <<128, 2, 3>>)
    last
  end

  defp deliver(api, conn, :file, path), do: api.send_file(conn, 200, path)
  defp deliver(api, conn, :range, path), do: api.send_file(conn, 206, path, 1, 3)
end
