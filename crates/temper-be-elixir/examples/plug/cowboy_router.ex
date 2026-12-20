defmodule EchoRouter do
  use Plug.Router
  plug(Plug.Parsers, parsers: [:urlencoded])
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
