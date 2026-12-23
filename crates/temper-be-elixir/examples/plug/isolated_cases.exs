defmodule Isolated.Parser do
  @behaviour Temper.Plug.Parsers
  @impl true
  def init(opts), do: Keyword.fetch!(opts, :marker)
  @impl true
  def parse(conn, "application", "sample", _, marker), do: {:ok, %{"marker" => marker}, conn}
end

defmodule Isolated.Store do
  @behaviour Temper.Plug.Session.Store
  @impl true
  def init(opts), do: Keyword.fetch!(opts, :marker)
  @impl true
  def get(_, cookie, marker), do: {cookie, %{"marker" => marker}}
  @impl true
  def put(_, _, _, marker), do: marker
  @impl true
  def delete(_, _, _), do: :ok
end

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

  defmodule OverrideParams do
    defstruct []
    def fetch(_, "_method"), do: {:ok, "patch"}
  end

  test "native method overrides read Access structs and skip unfetched bodies" do
    request = Test.conn(:post, "/")
    assert %Conn.Unfetched{} = request.body_params
    assert Temper.Plug.MethodOverride.call(request, []) === request
    parsed = %{request | body_params: %OverrideParams{}}
    assert Temper.Plug.MethodOverride.call(parsed, []) === %{parsed | method: "PATCH"}
    assert_raise FunctionClauseError, fn -> apply(Temper.Plug.MethodOverride, :call, [%{}, []]) end
  end

  test "header validation defaults to Plug's setting without plug.app" do
    conn = Test.conn(:get, "/")
    assert_raise Conn.InvalidHeaderError, fn -> Conn.put_req_header(conn, "X-Bad", "test") end
    Application.put_env(:plug, :validate_header_keys_during_test, false)
    on_exit(fn -> Application.delete_env(:plug, :validate_header_keys_during_test) end)
    assert %Conn{} = Conn.put_req_header(conn, "X-Bad", "test")
  end

  test "custom parser and session modules use the generated contracts" do
    opts = Temper.Plug.Parsers.init(parsers: [{Isolated.Parser, marker: "parser"}])
    config = Session.init(store: Isolated.Store, key: "sid", marker: "store")

    conn =
      Test.conn(:post, "/", "payload")
      |> Conn.put_req_header("content-type", "application/sample")
      |> Test.put_req_cookie("sid", "session")
      |> Temper.Plug.Parsers.call(opts)
      |> Session.call(config)
      |> Conn.fetch_session()

    assert conn.params == %{"marker" => "parser"}
    assert Conn.get_session(conn, :marker) == "store"
  end

  test "multipart files preserve bytes and invalid text escapes the parser wrapper" do
    opts = Temper.Plug.Parsers.init(parsers: [:multipart])
    bytes = <<255, 0, 13>>

    request = fn filename ->
      body =
        "--xyz\r\nContent-Disposition: form-data; name=part" <>
          filename <> "\r\n\r\n" <> bytes <> "\r\n--xyz--\r\n"

      Test.conn(:post, "/?page=7", body)
      |> Conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")
      |> Temper.Plug.Parsers.call(opts)
    end

    parsed = request.("; filename=photo.bin")
    assert %{"part" => %Upload{path: path, filename: "photo.bin"}, "page" => "7"} = parsed.params
    assert File.read!(path) == bytes
    assert_raise Temper.Plug.Parsers.BadEncodingError, fn -> request.("") end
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

  test "recycled cookies retain verified nil and false and reject a different key" do
    base = %{Test.conn(:get, "/") | secret_key_base: String.duplicate("a", 64)}

    sent =
      base
      |> Conn.put_resp_cookie("signed", nil, sign: true)
      |> Conn.put_resp_cookie("encrypted", false, encrypt: true)
      |> Conn.send_resp(200, "ok")

    assert sent.cookies === base.cookies
    assert_raise Conn.AlreadySentError, fn -> Conn.delete_resp_cookie(sent, "signed") end

    next = Test.recycle_cookies(%{Test.conn(:get, "/") | secret_key_base: base.secret_key_base}, sent)
    opts = [signed: "signed", encrypted: "encrypted"]
    verified = Conn.fetch_cookies(next, opts)
    assert verified.cookies === %{"signed" => nil, "encrypted" => false}
    assert verified.req_cookies["signed"] === sent.resp_cookies["signed"].value
    assert verified.req_cookies["encrypted"] === sent.resp_cookies["encrypted"].value

    updated =
      verified
      |> Conn.delete_resp_cookie("signed")
      |> Conn.put_resp_cookie("encrypted", nil, encrypt: true)

    assert updated.cookies === %{"encrypted" => nil}
    assert updated.req_cookies === verified.req_cookies
    assert updated.resp_cookies["signed"].max_age == 0
    assert is_binary(updated.resp_cookies["encrypted"].value)

    changed = %{verified | secret_key_base: String.duplicate("b", 64)}
    rejected = Conn.fetch_cookies(changed, opts)
    assert rejected.cookies === %{}
    assert rejected.req_cookies === verified.req_cookies
    assert Conn.fetch_cookies(%{rejected | secret_key_base: base.secret_key_base}, opts) === verified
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

defmodule Isolated.RemoteTypesTest do
  use ExUnit.Case

  defp forms(module) do
    # Read the original package BEAMs, including pre-consolidation protocols.
    path =
      if :application.get_application(module) == {:ok, :temper_middleware} do
        Application.app_dir(:temper_middleware, "ebin/#{module}.beam") |> String.to_charlist()
      else
        :code.which(module)
      end

    {:ok, {^module, [abstract_code: {:raw_abstract_v1, forms}]}} =
      :beam_lib.chunks(path, [:abstract_code])

    forms
  end

  defp references({:remote_type, _, [{:atom, _, owner}, {:atom, _, name}, args]}) do
    [{owner, name, length(args)} | references(args)]
  end

  defp references(term) when is_tuple(term), do: references(Tuple.to_list(term))
  defp references(term) when is_list(term), do: Enum.flat_map(term, &references/1)
  defp references(_), do: []

  test "every remote type resolves to an exported type without Plug" do
    assert :code.lib_dir(:plug) == {:error, :bad_name}

    uses =
      for module <- Application.spec(:temper_middleware, :modules),
          {:attribute, _, kind, body} <- forms(module),
          kind in [:type, :opaque, :spec, :callback],
          {owner, name, arity} <- references(body),
          into: MapSet.new(),
          do: {module, owner, name, arity}

    assert {Temper.Plug.Builder, Temper.Plug, :opts, 0} in uses
    assert {Temper.Plug.Parsers, Temper.Plug.Conn.Utils, :params, 0} in uses
    assert {Temper.Plug.Conn, Temper.Plug.Conn.Adapter, :peer_data, 0} in uses

    for {owner, entries} <- Enum.group_by(uses, &elem(&1, 1)) do
      assert Code.ensure_loaded?(owner), "unavailable type provider for #{inspect(entries)}"

      exports = for {:attribute, _, :export_type, types} <- forms(owner), type <- types, do: type

      for {module, _, name, arity} <- entries do
        assert {name, arity} in exports,
               "#{inspect(module)} uses missing type #{inspect(owner)}.#{name}/#{arity}"
      end
    end
  end
end
