defmodule Isolated.Router do
  use Temper.Plug.Router
  plug(Temper.Plug.Parsers, parsers: [:urlencoded])
  plug(:match)
  plug(:dispatch)

  post "/items/:id" do
    send_resp(conn, :created, [id, "/", conn.params["name"], "/", conn.params["page"]])
  end
end

defmodule IsolatedTest do
  use ExUnit.Case
  alias Temper.Plug.{Conn, Exception, Session, Test, Upload}

  test "Mix starts the generated application without Plug" do
    assert :code.lib_dir(:plug) == {:error, :bad_name}
    refute Code.ensure_loaded?(Plug)
    refute Code.ensure_loaded?(Plug.Exception)
    assert {:ok, []} = Application.ensure_all_started(:temper_middleware)
    assert Process.whereis(Upload)
    assert :ets.whereis(Temper.Plug.Keys) != :undefined
    file = Upload.random_file!("isolated")
    assert File.exists?(file)
    assert :ok = Upload.give_away(%Upload{path: file}, self())
  end

  test "native routing, form parsing and response delivery" do
    sent =
      Test.conn(:post, "/items/42?page=3", "name=Jane+Doe")
      |> Conn.put_req_header("content-type", "application/x-www-form-urlencoded")
      |> Isolated.Router.call([])

    assert %Conn{state: :sent} = sent
    assert {201, _, "42/Jane Doe/3"} = Test.sent_resp(sent)
  end

  test "header validation defaults to Plug's setting without plug.app" do
    conn = Test.conn(:get, "/")
    assert_raise Conn.InvalidHeaderError, fn -> Conn.put_req_header(conn, "X-Bad", "test") end
    Application.put_env(:plug, :validate_header_keys_during_test, false)
    on_exit(fn -> Application.delete_env(:plug, :validate_header_keys_during_test) end)
    assert %Conn{} = Conn.put_req_header(conn, "X-Bad", "test")
  end

  test "local exception fallback preserves status and actions" do
    error = assert_raise Conn.InvalidQueryError, fn -> Conn.Query.decode("x=%FF") end
    assert Exception.status(error) == 400
    assert Exception.status(%RuntimeError{}) == 500
    assert Exception.actions(error) == []
  end

  test "unconfigured connections preserve the missing adapter diagnostic" do
    assert %Conn{adapter: {Plug.MissingAdapter, nil}} = conn = %Conn{}
    error = assert_raise UndefinedFunctionError, fn -> Conn.send_resp(conn, 200, "ok") end
    assert {error.module, error.function, error.arity} == {Plug.MissingAdapter, :send_resp, 4}
  end

  test "session shorthand selects the generated store across two requests" do
    table = :ets.new(:session, [:public])
    config = Session.init(store: :ets, key: "sid", table: table)
    assert config.store == Session.ETS
    assert config.store_config == table

    sent =
      Test.conn(:get, "/")
      |> Session.call(config)
      |> Conn.fetch_session()
      |> Conn.put_session(:user, "alice")
      |> Conn.send_resp(200, "ok")

    next =
      Test.conn(:get, "/")
      |> Test.recycle_cookies(sent)
      |> Session.call(config)
      |> Conn.fetch_session()

    assert Conn.get_session(next, :user) == "alice"
  end
end
