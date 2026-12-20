# Keep the real transport in a separate VM from the missing-dependency tests.
for app <- [:plug, :cowboy, :cowboy_telemetry] do
  {:ok, _} = Application.ensure_all_started(app)
end

{:ok, _} = Plug.Cowboy.start(:normal, [])
ExUnit.start()

defmodule EchoRouter do
  use Temper.Plug.Router
  plug(Temper.Plug.Parsers, parsers: [:urlencoded])
  plug(:match)
  plug(:dispatch)

  post "/echo/:id" do
    Temper.Plug.Conn.send_resp(conn, 201, id <> ":" <> conn.params["message"])
  end

  match _ do
    Temper.Plug.Conn.send_resp(conn, 404, "missing")
  end
end

defmodule CowboyHTTPTest do
  use ExUnit.Case
  alias Plug.Adapters.Cowboy, as: Reference
  alias Temper.Plug.Adapters.Cowboy, as: Generated
  @localhost {127, 0, 0, 1}

  test "modern child specs and removed legacy calls match Plug with plug_cowboy 2.7" do
    opts = [scheme: :http, plug: EchoRouter, options: [ip: @localhost, port: 0]]
    assert apply(Generated, :child_spec, [opts]) == apply(Reference, :child_spec, [opts])

    for adapter <- [Generated, Reference],
        args <- [[:http, EchoRouter, []], [:http, EchoRouter, [], []]] do
      assert %UndefinedFunctionError{module: Plug.Cowboy, function: :child_spec, arity: 4} =
               assert_raise(UndefinedFunctionError, fn -> apply(adapter, :child_spec, args) end)
    end
  end

  test "an HTTP listener dispatches form posts and shuts down" do
    for adapter <- [Generated, Reference] do
      ref = make_ref()
      opts = [ref: ref, ip: @localhost, port: 0, transport_options: [num_acceptors: 2]]
      {:ok, _} = apply(adapter, :http, [EchoRouter, [], opts])

      try do
        port = :ranch.get_port(ref)
        assert post(port, "/echo/42") == {"HTTP/1.1 201 Created", "42:hello world"}
        assert post(port, "/missing") == {"HTTP/1.1 404 Not Found", "missing"}
      after
        assert :ok = apply(adapter, :shutdown, [ref])
      end
    end
  end

  defp post(port, path) do
    {:ok, socket} = :gen_tcp.connect(@localhost, port, [:binary, active: false], 5000)

    try do
      form = "message=hello+world"

      :ok =
        :gen_tcp.send(socket, [
          "POST #{path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n",
          "content-type: application/x-www-form-urlencoded\r\n",
          "content-length: #{byte_size(form)}\r\n\r\n",
          form
        ])

      [headers, body] = :binary.split(read(socket, ""), "\r\n\r\n")
      [status | _] = :binary.split(headers, "\r\n")
      {status, body}
    after
      :gen_tcp.close(socket)
    end
  end

  defp read(socket, data) do
    case :gen_tcp.recv(socket, 0, 5000) do
      {:ok, chunk} -> read(socket, data <> chunk)
      {:error, :closed} -> data
    end
  end
end
