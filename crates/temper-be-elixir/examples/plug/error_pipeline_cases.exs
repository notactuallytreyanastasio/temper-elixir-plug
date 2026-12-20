defmodule Consumer.Rejected do
  defexception message: "rejected", plug_status: 422
end

for {name, handler, api} <- [
      {Consumer.ReferenceErrors, Plug.ErrorHandler, Plug.Conn},
      {Consumer.GeneratedErrors, Temper.Plug.ErrorHandler, Temper.Plug.Conn}
    ] do
  pipeline =
    quote do
      use unquote(handler)
      @api unquote(api)

      def call(conn, {timing, kind}) do
        if timing == :after_send, do: @api.send_resp(conn, 202, "accepted")

        case kind do
          :error -> raise Consumer.Rejected
          :exit -> exit(:stopped)
          :throw -> throw(:cancel)
        end
      end

      @impl true
      def handle_errors(conn, %{kind: kind, reason: reason, stack: [_ | _]}) do
        send(self(), {:event, {:handler, kind, reason, conn.status}})
        @api.send_resp(conn, conn.status, "failed")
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

  defp run(test, api, pipeline, opts) do
    input =
      Enum.reduce([:first, :second], test.conn(:get, "/submit"), fn label, conn ->
        api.register_before_send(conn, fn current ->
          send(self(), {:event, {label, current.status}})
          api.put_resp_header(current, "x-callback", Atom.to_string(label))
        end)
      end)

    caught =
      try do
        pipeline.call(input, opts)
        :returned
      catch
        kind, reason -> {kind, reason}
      end

    {caught, test.sent_resp(input), events([])}
  end

  for timing <- [:before_send, :after_send] do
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
