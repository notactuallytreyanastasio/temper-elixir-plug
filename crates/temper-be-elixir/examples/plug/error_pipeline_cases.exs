defmodule Consumer.Rejected do
  defexception message: "rejected", plug_status: 422
end

# Wrap the test transport so a rejected write cannot change its stored body.
defmodule Consumer.InterruptedTransport do
  def send_chunked({{adapter, state}, remaining, reason}, status, headers) do
    {:ok, body, next} = adapter.send_chunked(state, status, headers)
    {:ok, body, {{adapter, next}, remaining, reason}}
  end

  def chunk({_, 0, reason}, data) do
    send(self(), {:event, {:rejected, IO.iodata_to_binary(data), reason}})
    {:error, reason}
  end

  def chunk({{adapter, state}, remaining, reason}, data) do
    {:ok, body, next} = adapter.chunk(state, data)
    {:ok, body, {{adapter, next}, remaining - 1, reason}}
  end
end

for {name, handler, api} <- [
      {Consumer.ReferenceErrors, Plug.ErrorHandler, Plug.Conn},
      {Consumer.GeneratedErrors, Temper.Plug.ErrorHandler, Temper.Plug.Conn}
    ] do
  pipeline =
    quote do
      use unquote(handler)
      @api unquote(api)

      @wrapper Module.concat(@api, WrapperError)

      def call(conn, :wrapped) do
        current = @api.put_resp_header(conn, "x-stage", "updated")
        @wrapper.reraise(current, :error, %Consumer.Rejected{}, [{Consumer, :submit, 1, []}])
      end

      def call(conn, :callback) do
        conn
        |> @api.register_before_send(fn current ->
          send(self(), {:event, {:interrupted, current.status}})
          raise Consumer.Rejected
        end)
        |> @api.send_resp(202, "accepted")
      end

      def call(conn, {:nested, timing, kind}) do
        conn
        |> @api.put_private(:renderer_failure, timing)
        |> @api.put_resp_header("x-stage", "inner")
        |> call({:before_send, kind})
      end

      def call(conn, {:disconnect, remaining, reason}) do
        transport = {Consumer.InterruptedTransport, {conn.adapter, remaining, reason}}
        chunks = [[[], ""], ["a", 0], [], ["b", 255], "unreachable"]
        call(%{conn | adapter: transport}, {:stream, chunks, :error})
      end

      def call(conn, {:stream, chunks, kind}) do
        current = @api.send_chunked(conn, 200)
        send(self(), {:event, {:started, current.status, current.state, current.resp_headers}})

        # A per-request buffer must be released even when the producer fails.
        source =
          Stream.resource(
            fn ->
              buffer = :ets.new(:chunks, [:ordered_set, :private])
              :ets.insert(buffer, Enum.with_index(chunks, fn chunk, i -> {i, chunk} end))
              {buffer, 0}
            end,
            fn {buffer, i} ->
              case :ets.take(buffer, i) do
                [{_, data}] -> {[data], {buffer, i + 1}}
                [] -> fail(kind)
              end
            end,
            fn {buffer, _} ->
              unread = :ets.info(buffer, :size)
              :ets.delete(buffer)
              send(self(), {:event, {:cleanup, unread, :ets.info(buffer)}})
            end
          )

        Enum.reduce_while(source, current, fn data, acc ->
          case @api.chunk(acc, data) do
            {:ok, next} ->
              send(self(), {:event, {:body, next.resp_body}})
              {:cont, next}

            {:error, _} = error ->
              {:halt, error}
          end
        end)
      end

      def call(conn, {timing, kind}) do
        if timing == :after_send, do: @api.send_resp(conn, 202, "accepted")

        fail(kind)
      end

      defp fail(kind) do
        case kind do
          :error -> raise Consumer.Rejected
          :exit -> exit(:stopped)
          :throw -> throw(:cancel)
        end
      end

      @impl true
      def handle_errors(conn, %{kind: kind, reason: reason, stack: [_ | _]}) do
        send(self(), {:event, {:handler, kind, reason, conn.status}})

        case conn.private[:renderer_failure] do
          nil ->
            @api.send_resp(conn, conn.status, "failed")

          timing ->
            if timing == :after_send, do: @api.send_resp(conn, conn.status, "inner")
            throw(:render_failed)
        end
      end
    end

  Module.create(name, pipeline, Macro.Env.location(__ENV__))
end

defmodule Consumer.ErrorPipelineTest do
  use ExUnit.Case, async: true

  defp events(acc) do
    receive do
      {:event, event} -> events([event | acc])
      {:plug_conn, :sent} -> events([:sent | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp run(test, api, pipeline, opts, method \\ :get) do
    input =
      Enum.reduce([:first, :second], test.conn(method, "/submit"), fn label, conn ->
        api.register_before_send(conn, fn current ->
          send(self(), {:event, {label, current.status}})
          api.put_resp_header(current, "x-callback", Atom.to_string(label))
        end)
      end)

    caught =
      try do
        {:returned, pipeline.call(input, opts)}
      catch
        :error, %{__struct__: wrapper, kind: :error, reason: reason, stack: stack} ->
          assert wrapper == Module.concat(api, WrapperError)
          {:wrapped, reason, stack}

        kind, reason ->
          {kind, reason}
      end

    response =
      case opts do
        {mode, _, _} when mode in [:stream, :disconnect] ->
          assert_raise RuntimeError, ~r/no sent response available/, fn ->
            test.sent_resp(input)
          end

          :streamed

        _ ->
          test.sent_resp(input)
      end

    {caught, response, events([])}
  end

  for {method, snapshots} <- [
        {:get, [<<97, 0, 255>>, <<97, 0, 255>>, <<97, 0, 255, 98, 1>>]},
        {:head, ["", "", ""]}
      ] do
    test "failed chunk producer on #{method} cleans up without sending another response" do
      method = unquote(method)

      for chunks <- [[], [["a", [0, 255]]], [["a", [0, 255]], [[], ""], ["b" | <<1>>]]],
          {kind, reason} <- [error: %Consumer.Rejected{}, throw: :cancel, exit: :stopped] do
        opts = {:stream, chunks, kind}
        expected = run(Plug.Test, Plug.Conn, Consumer.ReferenceErrors, opts, method)
        actual = run(Temper.Plug.Test, Temper.Plug.Conn, Consumer.GeneratedErrors, opts, method)
        assert actual === expected
        {{^kind, ^reason}, :streamed, trace} = actual
        assert [{:second, 200}, {:first, 200}, {:started, 200, :chunked, headers} | rest] = trace
        assert {"x-callback", "first"} in headers

        bodies = Enum.take(unquote(snapshots), length(chunks))
        assert rest == Enum.map(bodies, &{:body, &1}) ++ [{:cleanup, 0, :undefined}, :sent]
      end
    end
  end

  test "write rejection halts the stream without reading another chunk" do
    for reason <- [:closed, :timeout], remaining <- [0, 1] do
      opts = {:disconnect, remaining, reason}
      expected = run(Plug.Test, Plug.Conn, Consumer.ReferenceErrors, opts)
      actual = run(Temper.Plug.Test, Temper.Plug.Conn, Consumer.GeneratedErrors, opts)
      assert actual === expected
      {{:returned, {:error, ^reason}}, :streamed, trace} = actual

      assert [
               {:second, 200},
               {:first, 200},
               :sent,
               {:started, 200, :chunked, _},
               {:body, ""} | rest
             ] =
               trace

      {prefix, rejected, unread} =
        case remaining do
          0 -> {[], <<97, 0>>, 3}
          1 -> {[{:body, <<97, 0>>}, {:body, <<97, 0>>}], <<98, 255>>, 1}
        end

      assert rest == prefix ++ [{:rejected, rejected, reason}, {:cleanup, unread, :undefined}]
    end
  end

  defp recovery(failure) do
    expected = run(Plug.Test, Plug.Conn, Consumer.ReferenceErrors, failure)
    actual = run(Temper.Plug.Test, Temper.Plug.Conn, Consumer.GeneratedErrors, failure)
    assert actual === expected
    {caught, {422, headers, "failed"}, trace} = actual

    delivered = [
      {:handler, :error, %Consumer.Rejected{}, 422},
      {:second, 422},
      {:first, 422},
      :sent
    ]

    {caught, headers, trace, delivered}
  end

  test "wrapped error carries updated headers and the original stack" do
    {caught, headers, trace, delivered} = recovery(:wrapped)
    assert caught == {:wrapped, %Consumer.Rejected{}, [{Consumer, :submit, 1, []}]}
    assert {"x-stage", "updated"} in headers
    assert trace == delivered
  end

  test "a failed before-send callback lets the handler send from the initial connection" do
    {caught, _, trace, delivered} = recovery(:callback)
    assert caught == {:error, %Consumer.Rejected{}}
    assert trace == [{:interrupted, 202} | delivered]
  end

  for timing <- [:before_send, :after_send] do
    test "a nested handler fails #{timing} and the outer handler respects delivery" do
      for {kind, reason, code} <- [
            {:error, %Consumer.Rejected{}, 422},
            {:throw, :cancel, 500},
            {:exit, :stopped, 500}
          ] do
        opts = {:nested, unquote(timing), kind}
        expected = run(Plug.Test, Plug.Conn, Consumer.ReferenceErrors, opts)
        actual = run(Temper.Plug.Test, Temper.Plug.Conn, Consumer.GeneratedErrors, opts)
        assert actual === expected
        {{:throw, :render_failed}, {status, headers, body}, trace} = actual
        assert {"x-callback", "first"} in headers
        inner = {:handler, kind, reason, code}
        delivery = [{:second, status}, {:first, status}, :sent]

        if unquote(timing) == :before_send do
          assert {status, body} == {500, "failed"}
          refute List.keymember?(headers, "x-stage", 0)
          assert trace == [inner, {:handler, :throw, :render_failed, 500} | delivery]
        else
          assert {status, body} == {code, "inner"}
          assert {"x-stage", "inner"} in headers
          assert trace == [inner | delivery]
        end
      end
    end

    test "error, throw and exit #{timing} preserve callback order and deliver exactly once" do
      for {kind, reason, code} <- [
            {:error, %Consumer.Rejected{}, 422},
            {:throw, :cancel, 500},
            {:exit, :stopped, 500}
          ] do
        opts = {unquote(timing), kind}
        expected = run(Plug.Test, Plug.Conn, Consumer.ReferenceErrors, opts)
        actual = run(Temper.Plug.Test, Temper.Plug.Conn, Consumer.GeneratedErrors, opts)
        assert actual === expected
        {{^kind, ^reason}, {status, headers, body}, trace} = actual
        assert {"x-callback", "first"} in headers

        if unquote(timing) == :before_send do
          assert {status, body} == {code, "failed"}
          assert trace == [{:handler, kind, reason, code}, {:second, code}, {:first, code}, :sent]
        else
          assert {status, body} == {202, "accepted"}
          assert trace == [{:second, 202}, {:first, 202}, :sent]
        end
      end
    end
  end
end
