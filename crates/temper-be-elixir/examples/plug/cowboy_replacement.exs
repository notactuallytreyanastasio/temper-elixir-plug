unless Code.ensure_loaded?(EchoStream), do: Code.require_file("cowboy_stream.ex", __DIR__)
unless Code.ensure_loaded?(EchoRouter), do: Code.require_file("cowboy_router.ex", __DIR__)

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

  test "Cowboy loads the expected handler and adapter BEAMs" do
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
