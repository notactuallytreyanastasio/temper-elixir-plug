#!/bin/sh
# Compile the generated project as an ordinary path dependency. An optional
# directory of unpacked source trees lets CI run without registry access.
set -eu
fixture=$(cd "$(dirname "$0")" && pwd)
native=false
if [ "${1:-}" = "--connection" ]; then
    native=true
    export TEMPER_MIDDLEWARE="$(cd "$2/temper.out/elixir/middleware" && pwd)"
    shift 2
else
    export TEMPER_MIDDLEWARE="$fixture/temper.out/elixir/middleware"
fi
test -f "$TEMPER_MIDDLEWARE/mix.exs"
if [ "$#" -eq 1 ]; then
    export PLUG_SOURCES="$(cd "$1" && pwd)"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir test lib
# Compile a separate Temper client into the downstream application.
cp -R "$fixture/order_client" orders
if [ "$native" = true ]; then
    for name in putHeader halt Connection; do
        echo '{"C":"Temper.Plug.Conn"}' >"orders/http/_connected/$name.types.json"
    done
    echo '{"C":"Temper.Plug.Conn","W":"pid()"}' >orders/http/_connected/transferUpload.types.json
fi
echo '    export let name = "orders";' >orders/config.temper.md
# Run the portable order tests once before both consumers run generated ExUnit.
if [ "$native" = false ]; then
    "${TEMPER:-temper}" test -w "$work/orders" -b interp
fi
"${TEMPER:-temper}" build -w "$work/orders" -b elixir
cp orders/temper.out/elixir/orders/lib/main.ex lib/orders.ex
cp orders/temper.out/elixir/orders/test/main_test.exs test/orders_generated_test.exs
# The gate imports its own library root and shares the order HTTP adapter.
cp -R "$fixture/key_policy" policy
echo '    export let name = "key-validation";' >policy/validation/config.temper.md
cp -R orders/http policy/http
echo '    export let name = "policy";' >policy/config.temper.md
"${TEMPER:-temper}" build -w "$work/policy" -b elixir
cp policy/temper.out/elixir/policy/lib/main.ex lib/policy.ex
cp "$fixture/key_policy_cases.exs" test/key_policy_test.exs
cp "$fixture/order_reference.ex" lib/
cp "$fixture/order_submission_routes.ex" lib/
cp "$fixture/order_book.ex" lib/
cp "$fixture/order_queue.ex" lib/
cp "$fixture/order_book_inputs.exs" test/
cp "$fixture/order_attachment_inputs.exs" test/
cp "$fixture/order_attachment_cases.exs" test/order_attachment_test.exs
cp "$fixture/order_actor_cases.exs" test/order_actor_test.exs
cp "$fixture/ssl_handshake_cases.exs" test/ssl_handshake_test.exs
cp "$fixture/order_book_cases.exs" test/order_book_test.exs
cp "$fixture/order_submission_inputs.exs" test/
cp "$fixture/order_submission_cases.exs" test/order_submission_test.exs
cp "$fixture/order_contracts.exs" test/
cp "$fixture/chunk_transport.exs" test/
cp "$fixture/order_delivery_inputs.exs" test/
cp "$fixture/order_delivery_cases.exs" test/
cp "$fixture/order_client_cases.exs" test/order_client_test.exs
cp "$fixture/order_search_cases.exs" test/order_search_test.exs
cp "$fixture/order_search_inputs.exs" test/
cp "$fixture/order_form_inputs.exs" test/
cp "$fixture/order_form_cases.exs" test/order_form_test.exs
cp "$fixture/router_cases.exs" test/router_test.exs
cp "$fixture/request_pipeline_cases.exs" test/request_pipeline_test.exs
cp "$fixture/parser_chain_cases.exs" test/parser_chain_test.exs
cp "$fixture/upload_pipeline_cases.exs" test/upload_pipeline_test.exs
cp "$fixture/route_pipeline_cases.exs" test/route_pipeline_test.exs
cp "$fixture/catalog.ex" "$fixture/cart.ex" lib/
cp "$fixture/reference_offers.exs" "$fixture/catalog_cases.exs" test/
cp "$fixture/negotiation_cases.exs" test/negotiation_test.exs
cp "$fixture/proxy_inputs.exs" test/
cp "$fixture/mounted_pipeline_cases.exs" test/mounted_pipeline_test.exs
cp "$fixture/search_pipeline_cases.exs" test/search_pipeline_test.exs
cp "$fixture/static_pipeline_cases.exs" test/static_pipeline_test.exs
cp "$fixture/static_range_inputs.exs" test/
cp "$fixture/static_range_cases.exs" test/static_range_test.exs
cp "$fixture/cart_pipeline_cases.exs" test/cart_pipeline_test.exs
cp "$fixture/session_load_cases.exs" test/session_load_test.exs
cp "$fixture/cookie_store_cases.exs" test/cookie_store_test.exs
cp "$fixture/session_commit_cases.exs" test/session_commit_test.exs
cp "$fixture/ets_store_cases.exs" test/ets_store_test.exs
cp "$fixture/session_pipeline_cases.exs" test/session_pipeline_test.exs
cp "$fixture/session_overlap_cases.exs" test/session_overlap_test.exs
cp "$fixture/session_handoff_cases.exs" test/session_handoff_test.exs
cp "$fixture/error_pipeline_cases.exs" test/error_pipeline_test.exs
cp "$fixture/stream_pipeline_cases.exs" test/stream_pipeline_test.exs
cp "$fixture/iodata_cases.exs" test/iodata_test.exs
cp "$fixture/relay_pipeline_cases.exs" test/relay_pipeline_test.exs
cp "$fixture/form_pipeline_cases.exs" test/form_pipeline_test.exs
cp "$fixture/correlation_pipeline_cases.exs" test/correlation_pipeline_test.exs
cp "$fixture/mime_cases.exs" test/mime_test.exs
cp "$fixture/cowboy_cases.exs" test/cowboy_test.exs
cp "$fixture/multipart_body_cases.exs" test/multipart_body_test.exs
cp "$fixture/multipart_budget_cases.exs" test/multipart_budget_test.exs
cp "$fixture/multipart_header_cases.exs" test/multipart_header_test.exs
cp "$fixture/multipart_builder_cases.exs" test/multipart_builder_test.exs
cp "$fixture/multipart_content_cases.exs" test/multipart_content_test.exs
cp "$fixture/csrf_exception_cases.exs" test/csrf_exception_test.exs
cp "$fixture/csrf_state_cases.exs" test/csrf_state_test.exs
cp "$fixture/csrf_token_cases.exs" test/csrf_token_test.exs
cp "$fixture/csrf_host_cases.exs" test/csrf_host_test.exs
cp "$fixture/csrf_middleware_cases.exs" test/csrf_middleware_test.exs
cp "$fixture/debugger_cases.exs" test/debugger_test.exs
# Compile these before consolidation, as a downstream application would.
cat >lib/exceptions.ex <<'EXCEPTIONS'
# Exception.blame_mfa/3 needs a compiled module with debug information.
defmodule Consumer.DebuggerClauses do
  for n <- 1..12 do
    def choose(unquote(n), x) when is_integer(x) and (x > 0 or x < -5), do: x
  end
end

defmodule Consumer.ActionError do
  defexception message: "test action"
end

defimpl Temper.Plug.Exception, for: Consumer.ActionError do
  def status(_), do: 409
  def actions(_), do: [%{label: "Retry <job>", handler: {Process, :send, [self(), :retried, []]}}]
end

defmodule Consumer.LegacyError do
  defexception message: "legacy", plug_status: 404
end

defmodule Consumer.CustomError do
  defexception message: "custom", plug_status: 400
end

defimpl Plug.Exception, for: [Consumer.LegacyError, Consumer.CustomError] do
  def status(_), do: 409
  def actions(_), do: [%{label: "Retry", handler: {IO, :puts, ["retry"]}}]
end

defimpl Temper.Plug.Exception, for: Consumer.CustomError do
  def status(_), do: 422
  def actions(_), do: []
end
EXCEPTIONS
cat >mix.exs <<'MIX'
defmodule Consumer.MixProject do
  use Mix.Project

  def project do
    deps = [
      {:temper_middleware, path: System.fetch_env!("TEMPER_MIDDLEWARE")},
      {:temper_key_validation, path: "policy/temper.out/elixir/key-validation"}
    ]
    [app: :consumer, version: "0.1.0", deps: deps ++ sources(System.get_env("PLUG_SOURCES"))]
  end

  defp sources(nil), do: [{:plug, "~> 1.18.1"}]

  defp sources(root) do
    for app <- [:plug, :mime, :plug_crypto, :telemetry] do
      {app, path: Path.join(root, Atom.to_string(app)), override: true}
    end
  end
end
MIX
echo 'ExUnit.start()' >test/test_helper.exs
if [ "$native" = true ]; then
    # Compile the dependency with the same overrides as Plug's upstream tests.
    mkdir config
    cat >config/config.exs <<'CONFIG'
import Config
config :plug, statuses: %{418 => "Totally not a teapot", 998 => "Not An RFC Status Code"}
CONFIG
    cp "$fixture/native_connection_cases.exs" test/native_connection_test.exs
    cat >test/consumer_test.exs <<'NATIVE'
defmodule Consumer.NativeTest do
  use ExUnit.Case

  test "native exceptions prefer generated protocols and retain host extensions" do
    alias Temper.Plug.Exception, as: Generated
    assert Protocol.consolidated?(Generated)
    assert Protocol.consolidated?(Plug.Exception)
    legacy = %Consumer.LegacyError{}
    custom = %Consumer.CustomError{}
    assert Generated.status(legacy) == 409
    assert Generated.actions(legacy) == Plug.Exception.actions(legacy)
    assert Plug.Exception.status(custom) == 409
    assert Generated.status(custom) == 422
    assert Generated.actions(custom) == []
  end

  test "Elixir diagnoses a host struct crossing the native connection boundary" do
    {_, diagnostics} =
      Code.with_diagnostics(fn ->
        Code.compile_string("""
        defmodule Consumer.InvalidAssign do
          def run, do: Temper.Plug.Conn.assign(%Plug.Conn{}, :item, "42")
        end
        """)
      end)

    assert [%{severity: :warning, message: message}] = diagnostics
    assert message =~ "incompatible types"
    assert message =~ "Temper.Plug.Conn.assign/3"
    assert_raise FunctionClauseError, fn -> apply(Consumer.InvalidAssign, :run, []) end
  end

  test "consolidated Inspect selects the packaged implementation for each struct" do
    assert Protocol.consolidated?(Inspect)
    assert Inspect.impl_for!(%Plug.Conn{}) == Inspect.Plug.Conn
    assert Inspect.impl_for!(%Temper.Plug.Conn{}) == Inspect.Temper.Plug.Conn

    for module <- [Temper.Plug.Conn, Inspect.Temper.Plug.Conn] do
      assert :application.get_application(module) == {:ok, :temper_middleware}
    end
  end
end
NATIVE
else
cat >test/consumer_test.exs <<'TEST'
Code.require_file("test/main_test.exs", System.fetch_env!("TEMPER_MIDDLEWARE"))

defmodule Consumer.JsonPipeline do
  use Temper.Plug.Builder
  plug Temper.Plug.Parsers, parsers: [:urlencoded, :multipart, :json], json_decoder: JSON
end

defmodule Consumer.Errors do
  use Temper.Plug.Builder
  use Temper.Plug.ErrorHandler
  plug :fail

  defp fail(conn, _) do
    Temper.Plug.Conn.WrapperError.reraise(conn, :error, Map.get(conn.private, :reason, RuntimeError.exception("failure")), [{__MODULE__, :fail, 2, []}])
  end
end

defmodule Consumer.Accounts do
  use Temper.Plug.Router
  plug :match
  plug :dispatch

  get "/report/:year.json" do
    Temper.Plug.Conn.send_resp(conn, 200, conn.params["account"] <> ":" <> year)
  end
end

defmodule Consumer.Router do
  use Temper.Plug.Router
  plug Temper.Plug.Parsers, parsers: [:urlencoded]
  plug :match
  plug :dispatch

  forward "/accounts/:account", via: [:get, :head], to: Consumer.Accounts
  match _, do: Temper.Plug.Conn.send_resp(conn, 404, "missing")
end

defmodule Consumer.LegacyPipeline do
  use Temper.Plug.Builder
  plug :prepare
  plug :finish

  defp prepare(conn, _) do
    apply(Temper.Plug.Conn, :async_assign, [conn, :asset, fn -> "/site.css" end])
  end

  defp finish(conn, _) do
    ready = apply(Temper.Plug.Conn, :await_assign, [conn, :asset])
    pushed = apply(Temper.Plug.Conn, :push!, [ready, ready.assigns.asset])
    Temper.Plug.Conn.send_resp(pushed, 200, pushed.assigns.asset)
  end
end

defmodule Consumer.Assets do
  use Temper.Plug.Builder
  plug Temper.Plug.Static, at: "/assets", from: Path.dirname(__ENV__.file), only: ["sample.bin"]
  plug :missing

  defp missing(conn, _), do: Temper.Plug.Conn.send_resp(conn, 404, "missing")
end

defmodule ConsumerTest do
  use ExUnit.Case

  test "a legacy pipeline can await an assign, push an asset and send the response" do
    conn = Temper.Plug.Test.conn(:get, "/") |> Consumer.LegacyPipeline.call([])
    assert Temper.Plug.Test.sent_pushes(conn) == [{"/site.css", [{"accept", "text/css"}]}]
    assert {200, _, "/site.css"} = Temper.Plug.Test.sent_resp(conn)
  end

  test "legacy test clients import both generated APIs and warn about migration" do
    {_, diagnostics} = Code.with_diagnostics(fn ->
      Code.compile_string("""
      defmodule Consumer.LegacyClient do
        use Temper.Plug.Test

        def imports, do: __ENV__.functions
        def run do
          conn(:get, "/legacy") |> send_resp(200, "legacy") |> sent_resp()
        end
      end
      """)
    end)

    assert [%{severity: :warning, message: message}] = diagnostics
    assert message =~ "is deprecated"
    assert message =~ "import Temper.Plug.Test"
    assert message =~ "import Temper.Plug.Conn"
    imports = apply(Consumer.LegacyClient, :imports, [])
    assert {:conn, 2} in imports[Temper.Plug.Test]
    assert {:send_resp, 3} in imports[Temper.Plug.Conn]
    assert {200, _, "legacy"} = apply(Consumer.LegacyClient, :run, [])
  end

  test "static byte ranges halt the generated pipeline before its fallback" do
    File.write!(Path.join(__DIR__, "sample.bin"), <<0, 255, 127, 128>>)
    conn = Temper.Plug.Test.conn(:get, "/assets/sample.bin")
           |> Temper.Plug.Conn.put_req_header("range", "bytes=1-2")
           |> Consumer.Assets.call([])
    assert conn.halted
    assert {conn.status, conn.resp_body} == {206, <<255, 127>>}
    assert Temper.Plug.Conn.get_resp_header(conn, "content-range") == ["bytes 1-2/4"]
    assert Consumer.Assets.call(Temper.Plug.Test.conn(:get, "/assets/other.bin"), []).status == 404
  end

  test "generated routers forward through the parser and preserve the original request" do
    input = Temper.Plug.Test.conn(:get, "/accounts/a%20b/report/2025.json?account=old")
    conn = Consumer.Router.call(input, [])
    assert {conn.status, conn.resp_body} == {200, "a b:2025"}
    assert conn.path_info == input.path_info
    assert conn.script_name == input.script_name
    assert conn.path_params == %{"account" => "a b", "glob" => ["report", "2025.json"], "year" => "2025"}
    assert Temper.Plug.Router.match_path(conn) == "/accounts/:account/*glob/report/:year.json"
  end

  test "consolidated exception protocols prefer generated implementations and honor host extensions" do
    alias Temper.Plug.Exception, as: Generated
    assert Protocol.consolidated?(Generated)
    assert Protocol.consolidated?(Plug.Exception)
    assert Generated.status(%Consumer.CustomError{}) == 422
    assert Generated.actions(%Consumer.CustomError{}) == []
    assert Plug.Exception.status(%Consumer.CustomError{}) == 409
    assert Generated.actions(%Consumer.LegacyError{}) == Plug.Exception.actions(%Consumer.LegacyError{})
    for {reason, expected} <- [{%Consumer.LegacyError{}, 409}, {%Consumer.CustomError{}, 422}] do
      input = Plug.Test.conn(:get, "/") |> Plug.Conn.put_private(:reason, reason)
      assert_raise Temper.Plug.Conn.WrapperError, fn -> Consumer.Errors.call(input, []) end
      assert {^expected, _, _} = Plug.Test.sent_resp(input)
      assert_received {:plug_conn, :sent}
    end
  end

  test "generated request failures retain their rescue identity and flow through the error handler" do
    for {reason, expected} <- [{%Temper.Plug.BadRequestError{}, 400}, {%Temper.Plug.TimeoutError{}, 408}] do
      rescued =
        try do
          raise reason
        rescue
          error in [Plug.BadRequestError, Plug.TimeoutError] -> flunk(inspect(error))
          error in [Temper.Plug.BadRequestError, Temper.Plug.TimeoutError] -> error
        end

      assert rescued === reason
      input = Plug.Test.conn(:get, "/") |> Plug.Conn.put_private(:reason, reason)
      failure = assert_raise Temper.Plug.Conn.WrapperError, fn -> Consumer.Errors.call(input, []) end
      assert failure.reason === reason
      assert {^expected, _, _} = Plug.Test.sent_resp(input)
      assert_received {:plug_conn, :sent}
    end
  end

  test "generated error handler responds once and preserves the wrapper" do
    input = Plug.Test.conn(:get, "/")
    failure = assert_raise Temper.Plug.Conn.WrapperError, fn -> Consumer.Errors.call(input, []) end
    assert failure.conn === input
    assert failure.stack == [{Consumer.Errors, :fail, 2, []}]
    assert_received {:plug_conn, :sent}
    refute_received {:plug_conn, :sent}
    assert {500, _, "Something went wrong"} = Plug.Test.sent_resp(input)
  end

  test "generated session middleware persists, renews and drops an ETS session" do
    table = :ets.new(:sessions, [:set, :private])
    config = Temper.Plug.Session.init(store: :ets, key: "example", table: table)
    assert config.store == Temper.Plug.Session.ETS
    assert config.store_config == table
    load = fn conn ->
      conn |> Temper.Plug.Session.call(config) |> Temper.Plug.Conn.fetch_session()
    end

    first =
      Temper.Plug.Test.conn(:get, "/")
      |> Temper.Plug.Session.call(config)
      |> Temper.Plug.Test.init_test_session(visits: 1)
      |> Temper.Plug.Conn.send_resp(200, "created")

    sid = first.resp_cookies["example"].value
    next = Temper.Plug.Test.conn(:get, "/") |> Temper.Plug.Test.recycle_cookies(first) |> load.()
    assert Temper.Plug.Conn.get_session(next, "visits") == 1

    renewed =
      next
      |> Temper.Plug.Conn.configure_session(renew: true)
      |> Temper.Plug.Conn.send_resp(200, "renewed")

    fresh = renewed.resp_cookies["example"].value
    refute fresh == sid
    refute :ets.member(table, sid)
    assert :ets.member(table, fresh)

    dropped =
      Temper.Plug.Test.conn(:get, "/")
      |> Temper.Plug.Test.recycle_cookies(renewed)
      |> load.()
      |> Temper.Plug.Conn.configure_session(drop: true)
      |> Temper.Plug.Conn.send_resp(200, "dropped")

    assert dropped.resp_cookies["example"].max_age == 0
    assert :ets.info(table, :size) == 0
    clean = Temper.Plug.Test.conn(:get, "/") |> Temper.Plug.Test.recycle_cookies(dropped)
    assert Temper.Plug.Conn.get_req_header(clean, "cookie") == []
  end

  test "restarting the application replaces only its own upload service and key cache" do
    supervisor = Process.whereis(Temper.Plug.Application)
    assert is_pid(supervisor)
    assert [{Temper.Plug.Upload, worker, :worker, _}] = Supervisor.which_children(supervisor)
    assert worker == Process.whereis(Temper.Plug.Upload)
    cache = :ets.whereis(Temper.Plug.Keys)
    upstream_cache = :ets.whereis(Plug.Keys)
    assert is_reference(cache) and is_reference(upstream_cache)
    assert cache != upstream_cache

    conn = %{Temper.Plug.Test.conn(:get, "/") | secret_key_base: :crypto.strong_rand_bytes(64)}
    size = :ets.info(cache, :size)
    response =
      conn
      |> Temper.Plug.Conn.put_resp_cookie("signed", "one", sign: true)
      |> Temper.Plug.Conn.put_resp_cookie("encrypted", "two", encrypt: true)
    assert :ets.info(cache, :size) > size
    opts = Temper.Plug.Session.COOKIE.init(signing_salt: "session")
    assert opts.key_opts[:cache] == Temper.Plug.Keys
    session = Temper.Plug.Session.COOKIE.put(conn, nil, %{"id" => 42}, opts)

    transient = Temper.Plug.Upload.random_file!("transient")
    assert :ok = Supervisor.terminate_child(supervisor, Temper.Plug.Upload)
    refute File.exists?(transient)
    refute Process.alive?(worker)
    assert {:ok, replacement} = Supervisor.restart_child(supervisor, Temper.Plug.Upload)
    assert :ets.whereis(Temper.Plug.Keys) == cache
    assert :ets.info(cache, :size) > size

    path = Temper.Plug.Upload.random_file!("owned")
    upstream = Plug.Upload.random_file!("reference")
    try do
      assert :ok = Application.stop(:temper_middleware)
      refute Process.alive?(supervisor)
      refute Process.alive?(replacement)
      assert :ets.whereis(Temper.Plug.Keys) == :undefined
      assert :ets.whereis(Plug.Keys) == upstream_cache
      refute File.exists?(path)
      refute File.dir?(Path.dirname(path))
      assert File.exists?(upstream)
    after
      {:ok, _} = Application.ensure_all_started(:temper_middleware)
    end

    assert is_pid(Process.whereis(Temper.Plug.Upload))
    assert :ets.whereis(Temper.Plug.Keys) != cache
    assert :ets.info(Temper.Plug.Keys, :size) == 0
    request = Temper.Plug.Test.recycle_cookies(conn, response)
    fetched = Temper.Plug.Conn.fetch_cookies(request, signed: ["signed"], encrypted: ["encrypted"])
    assert fetched.cookies == %{"signed" => "one", "encrypted" => "two"}
    assert :ets.info(Temper.Plug.Keys, :size) > 0
    assert {_, %{"id" => 42}} = Temper.Plug.Session.COOKIE.get(conn, session, opts)
  end

  test "generated multipart reads resume across a buffered boundary" do
    wire = "--xyz\r\nX-Part: first\r\n\r\nbody\r\n--xyz--\r\n"
    input = Plug.Test.conn(:post, "/", wire)
            |> Plug.Conn.put_req_header("content-type", "multipart/mixed; boundary=xyz")
    {:ok, [{"x-part", "first"}], conn} = Temper.Plug.Conn.read_part_headers(input)
    {:ok, "body", conn} = Temper.Plug.Conn.read_part_body(conn, [])
    assert {:done, _} = Temper.Plug.Conn.read_part_headers(conn)
  end

  test "multipart dispatcher merges file bytes with query fields" do
    wire = "--xyz\r\nContent-Disposition: form-data; name=pic; filename=photo.bin\r\n\r\n" <>
           <<255, 0, 13>> <> "\r\n--xyz--\r\n"
    input = Plug.Test.conn(:post, "/?keep=1", wire)
            |> Plug.Conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")
    opts = Temper.Plug.Parsers.init(parsers: [:urlencoded, :multipart])
    parsed = Temper.Plug.Parsers.call(input, opts)
    assert %{"pic" => %Plug.Upload{path: path, filename: "photo.bin"}, "keep" => "1"} = parsed.params
    assert File.read!(path) == <<255, 0, 13>>
    assert is_pid(Process.whereis(Temper.Plug.Upload))
    assert :ok = Temper.Plug.Upload.give_away(parsed.params["pic"], self())
    assert {:error, :unknown_path} = Plug.Upload.give_away(path, self())
  end

  test "generated transport reads and delivers a request without a Plug.Test payload" do
    request = Temper.Plug.Test.conn(:post, "https://example.org/data?page=2", ~s({"ok":true}))
              |> Temper.Plug.Conn.put_req_header("content-type", "application/json")
    parsed = Consumer.JsonPipeline.call(request, [])
    assert parsed.params == %{"page" => "2", "ok" => true}
    assert {Temper.Plug.Adapters.Test.Conn, %{req_body: ""}} = parsed.adapter
    sent = Temper.Plug.Conn.send_resp(parsed, 200, ["o", "k"])
    assert Temper.Plug.Test.sent_resp(sent) == {200, sent.resp_headers, "ok"}
    assert_received {:plug_conn, :sent}
  end

  test "generated adapter passes an intact payload through the JSON pipeline" do
    source = Plug.Test.conn(:post, "/", ~s({"ok":true}))
    uri = URI.parse("https://example.org:8443//upload/%2F/?view=short")
    headers = [{"content-type", "application/json"}]
    request = Temper.Plug.Conn.Adapter.conn(source.adapter, "POST", uri, {127, 0, 0, 1}, headers)
    output = Consumer.JsonPipeline.call(request, [])
    assert output.owner == self()
    assert output.path_info == ["upload", "%2F"]
    assert output.request_path == "//upload/%2F/"
    assert output.port == 8443
    assert output.params == %{"view" => "short", "ok" => true}
    sent = Temper.Plug.Conn.send_resp(output, 201, "created")
    assert Plug.Test.sent_resp(sent) == {201, sent.resp_headers, "created"}
  end

  test "compiled dispatcher decodes structured JSON through Temper.Plug.Builder" do
    input = Plug.Test.conn(:post, "/?id=1", ~s({"id":2,"tags":[null,"π"]}))
            |> Plug.Conn.put_req_header("content-type", "application/vnd.api+json")
    output = Consumer.JsonPipeline.call(input, [])
    assert output.params == %{"id" => 2, "tags" => [nil, "π"]}
    assert output.query_params == %{"id" => "1"}
  end

  test "compiled dispatcher merges form, query and path fields" do
    conn = Plug.Test.conn(:post, "/?id=query&keep=1", "id=body&tags[]=one&tags[]=two")
           |> Plug.Conn.put_req_header("content-type", "application/x-www-form-urlencoded")
    opts = Temper.Plug.Parsers.init(parsers: [:urlencoded])
    parsed = Temper.Plug.Parsers.call(%{conn | path_params: %{"id" => "path"}}, opts)
    assert parsed.params == %{"id" => "path", "keep" => "1", "tags" => ["one", "two"]}
    assert parsed.body_params["id"] == "body"
  end

  test "compiled dependency runs module and function plugs" do
    assert :application.get_application(Temper.Plug) == {:ok, :temper_middleware}
    input = Plug.Test.conn(:head, "/")
    steps = [{Temper.Plug.Head, []}, &Temper.Plug.Conn.halt/1]
    assert Temper.Plug.run(input, steps) === Plug.run(input, steps)
    assert Temper.Plug.run(input, steps).halted
  end
end
TEST
fi
export MIX_ENV=test
mix deps.get
mix compile --warnings-as-errors
PLUG_TMPDIR="$work/uploads" mix test --warnings-as-errors
