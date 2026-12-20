defmodule EchoRouter do
  use Plug.Router
  plug(Plug.Parsers, parsers: [:urlencoded])
  plug(:match)
  plug(:dispatch)

  post "/echo/:id" do
    %Plug.Conn{adapter: {Plug.Cowboy.Conn, _}} = conn
    # Leave the response in :set for the unmodified Cowboy handler to send.
    Plug.Conn.resp(conn, 201, id <> ":" <> conn.params["message"])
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

defmodule ReplacementPackageTest do
  use ExUnit.Case

  test "the replacement owns Plug and starts its upload service" do
    assert Application.spec(:plug, :vsn) == ~c"1.18.1-temper.0"
    assert Application.spec(:plug, :mod) == {Plug.Application, []}
    refute :plug in Application.spec(:plug, :applications)
    assert :application.get_application(Temper.Middleware) == {:ok, :plug}

    for module <- [
          Plug,
          Plug.Conn,
          Plug.Conn.Adapter,
          Plug.Exception,
          Plug.Upload,
          Plug.Application
        ] do
      assert :application.get_application(module) == {:ok, :plug}
    end

    refute Code.ensure_loaded?(Temper.Plug.Conn)
    assert :application.get_application(Plug.Crypto) == {:ok, :plug_crypto}
    assert Process.whereis(Plug.Upload)
    assert :ets.whereis(Plug.Keys) != :undefined
    assert File.exists?(Plug.Upload.random_file!("replacement"))
  end

  test "Cowboy loads the precompiled handler and adapter" do
    for module <- [Plug.Cowboy, Plug.Cowboy.Handler, Plug.Cowboy.Conn] do
      path =
        Path.join([
          System.fetch_env!("COWBOY_TRANSPORT"),
          "plug_cowboy",
          "ebin",
          "#{module}.beam"
        ])

      assert List.to_string(:code.which(module)) == path
    end

    assert [Plug.Conn.Adapter] == Plug.Cowboy.Conn.__info__(:attributes)[:behaviour]
  end
end
