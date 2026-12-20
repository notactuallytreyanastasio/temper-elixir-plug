defmodule EchoRouter do
  use Plug.Router
  plug(Plug.Parsers, parsers: [:urlencoded], pass: ["application/octet-stream"])
  plug(Plug.MethodOverride)
  plug(:match)
  plug(:dispatch)

  post "/echo/:id" do
    %Plug.Conn{adapter: {Plug.Cowboy.Conn, _}} = conn
    # Leave the response in :set for the unmodified Cowboy handler to send.
    Plug.Conn.resp(conn, 201, id <> ":" <> conn.params["message"])
  end

  patch "/echo/:id" do
    Plug.Conn.send_resp(conn, 200, conn.method <> ":" <> id <> ":" <> conn.params["message"])
  end

  post "/stream" do
    # The client waits for the first echo before sending the rest of the body.
    {:more, first, conn} = Plug.Conn.read_body(conn, length: 1, read_length: 2)
    conn = Plug.Conn.put_resp_header(conn, "content-type", "application/octet-stream")
    %Plug.Conn{state: :chunked} = conn = Plug.Conn.send_chunked(conn, 200)
    {:ok, conn} = Plug.Conn.chunk(conn, first)
    # Emit from the request process itself, after the response has started.
    :telemetry.execute([:echo_router, :stream, :reading], %{}, %{worker: self()})
    {:ok, last, conn} = Plug.Conn.read_body(conn)
    {:ok, ^conn} = Plug.Conn.chunk(conn, [[], ""])
    {:ok, conn} = Plug.Conn.chunk(conn, [last, [0, 255]])
    conn
  end

  post "/bad-query" do
    try do
      Plug.Conn.Query.decode("x=%FF")
      raise "accepted invalid UTF-8"
    rescue
      error in Plug.Conn.InvalidQueryError ->
        Plug.Conn.send_resp(conn, Plug.Exception.status(error), "bad query")
    end
  end

  match _ do
    Plug.Conn.send_resp(conn, 404, "missing")
  end
end
