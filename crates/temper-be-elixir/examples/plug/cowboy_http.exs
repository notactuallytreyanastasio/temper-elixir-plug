# Keep the real transport in a separate VM from the missing-dependency tests.
for app <- [:plug, :cowboy, :cowboy_telemetry] do
  {:ok, _} = Application.ensure_all_started(app)
end

unless Application.spec(:plug_cowboy), do: {:ok, _} = Plug.Cowboy.start(:normal, [])
ExUnit.start()

if System.argv() == ["replacement"] do
  Code.require_file("cowboy_replacement.exs", __DIR__)
else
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
end

defmodule CowboyHTTPTest do
  use ExUnit.Case
  @replacement System.argv() == ["replacement"]
  @adapters (if @replacement do
               [Plug.Adapters.Cowboy]
             else
               [Temper.Plug.Adapters.Cowboy, Plug.Adapters.Cowboy]
             end)
  @localhost {127, 0, 0, 1}

  test "modern child specs and removed legacy calls match Plug with plug_cowboy 2.7" do
    opts = [scheme: :http, plug: EchoRouter, options: [ip: @localhost, port: 0]]

    for adapter <- @adapters do
      assert apply(adapter, :child_spec, [opts]) == Plug.Cowboy.child_spec(opts)
    end

    for adapter <- @adapters,
        args <- [[:http, EchoRouter, []], [:http, EchoRouter, [], []]] do
      assert %UndefinedFunctionError{module: Plug.Cowboy, function: :child_spec, arity: 4} =
               assert_raise(UndefinedFunctionError, fn -> apply(adapter, :child_spec, args) end)
    end
  end

  test "an HTTP listener dispatches form posts and shuts down" do
    exercise(:http, [], :gen_tcp, [])
  end

  test "HTTPS verifies a temporary localhost certificate and dispatches form posts" do
    localhost = {:Extension, {2, 5, 29, 17}, false, [dNSName: ~c"localhost"]}

    certs =
      :public_key.pkix_test_data(%{
        root: [key: {:rsa, 2048, 65537}, digest: :sha256],
        intermediates: [],
        peer: [key: {:rsa, 2048, 65537}, digest: :sha256, extensions: [localhost]]
      })

    server = Keyword.take(certs, [:cert, :key])

    client = [
      verify: :verify_peer,
      cacerts: certs[:cacerts],
      server_name_indication: ~c"localhost"
    ]

    exercise(:https, server, :ssl, client)
  end

  defp exercise(scheme, server, transport, client) do
    for adapter <- @adapters do
      ref = make_ref()
      opts = [ref: ref, ip: @localhost, port: 0, transport_options: [num_acceptors: 2]]
      {:ok, _} = apply(adapter, scheme, [EchoRouter, [], opts ++ server])

      try do
        port = :ranch.get_port(ref)

        assert post(transport, client, port, "/echo/42") ==
                 {"HTTP/1.1 201 Created", "42:hello world"}

        assert post(transport, client, port, "/missing") == {"HTTP/1.1 404 Not Found", "missing"}

        if @replacement do
          assert post(transport, client, port, "/echo/42", "_method=pAtCh&message=edited") ==
                   {"HTTP/1.1 200 OK", "PATCH:42:edited"}

          assert post(transport, client, port, "/bad-query") ==
                   {"HTTP/1.1 400 Bad Request", "bad query"}
        end
      after
        assert :ok = apply(adapter, :shutdown, [ref])
      end
    end
  end

  defp post(transport, client, port, path, form \\ "message=hello+world") do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      :ok =
        transport.send(socket, [
          "POST #{path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n",
          "content-type: application/x-www-form-urlencoded\r\n",
          "content-length: #{byte_size(form)}\r\n\r\n",
          form
        ])

      [headers, body] = :binary.split(read(transport, socket, ""), "\r\n\r\n")
      [status | _] = :binary.split(headers, "\r\n")
      {status, body}
    after
      transport.close(socket)
    end
  end

  defp read(transport, socket, data) do
    case transport.recv(socket, 0, 5000) do
      {:ok, chunk} -> read(transport, socket, data <> chunk)
      {:error, :closed} -> data
    end
  end
end
