unless Code.ensure_loaded?(Plug.Conn), do: Mix.install([{:plug, "1.18.1"}])
Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
Code.require_file("temper.out/elixir/middleware/lib/bindings.ex", __DIR__)
Code.require_file("temper.out/elixir/middleware/lib/application.ex", __DIR__)

defmodule Pipeline do
  use Temper.Plug.Builder
  plug(Temper.Plug.Head)
  plug(Temper.Plug.Parsers, parsers: [:urlencoded])
  plug(Temper.Plug.MethodOverride)
  plug(:finish)

  defp finish(conn, _opts),
    do:
      conn
      |> Temper.Plug.Conn.put_resp_header("x-method", conn.method)
      |> Temper.Plug.Conn.put_resp_content_type("text/plain")
      |> Temper.Plug.Conn.send_resp(200, conn.method)
end

defmodule ReferencePipeline do
  use Plug.Builder
  plug(Plug.Head)
  plug(Plug.Parsers, parsers: [:urlencoded])
  plug(Plug.MethodOverride)
  plug(:finish)

  defp finish(conn, _opts),
    do:
      conn
      |> Plug.Conn.put_resp_header("x-method", conn.method)
      |> Plug.Conn.put_resp_content_type("text/plain")
      |> Plug.Conn.send_resp(200, conn.method)
end

defmodule HaltPipeline do
  use Temper.Plug.Builder
  plug(:prepare)
  plug(:maybe_stop)
  plug(:finish)

  defp prepare(conn, _opts), do: conn.assigns.implementation.assign(conn, :prepared, true)
  defp maybe_stop(%{request_path: "/continue"} = conn, _opts), do: conn
  defp maybe_stop(conn, _opts), do: conn.assigns.implementation.halt(conn)
  defp finish(conn, _opts), do: send_resp(conn, 200, "finished")
end

defmodule ForwardProbe do
  def call(conn, opts), do: observe(conn, opts)

  def observe(conn, opts) do
    conn
    |> Plug.Conn.assign(:scope, {conn.path_info, conn.script_name, opts})
    |> Map.merge(%{path_info: ["changed"], script_name: ["changed"]})
    |> Plug.Conn.halt()
  end
end

defmodule DispatchProbe do
  def init(:fail), do: raise("init failed")
  def init(:bad_call), do: :bad_call

  def init(parent) do
    send(parent, :init)
    {:ready, parent}
  end

  def call(_, :bad_call), do: raise("call failed")

  def call(conn, {:ready, parent}) do
    send(parent, {:called, conn.method})
    conn
  end
end

defmodule PushProbe do
  def push({ref, reply}, path, headers) do
    send(self(), {ref, path, headers})
    reply.()
  end
end

defmodule InformProbe do
  def inform({ref, reply}, code, headers) do
    send(self(), {ref, code, headers})
    reply.()
  end
end

defmodule UpgradeProbe do
  def upgrade({ref, reply}, protocol, args) do
    send(self(), {ref, protocol, args})
    reply.()
  end
end

defmodule MetadataProbe do
  for name <- [:get_peer_data, :get_sock_data, :get_ssl_data, :get_http_protocol] do
    def unquote(name)({ref, reply}) do
      send(self(), {ref, unquote(name)})
      reply.()
    end
  end
end

defmodule Plug.Parsers.CUSTOM do
  def init(opts), do: Keyword.fetch!(opts, :step)
end

defmodule ParserProbe do
  def init(opts) do
    send(self(), {:init, opts})
    Keyword.fetch!(opts, :step)
  end

  def parse(conn, type, subtype, params, step) do
    send(self(), {:parse, step, type, subtype, params, conn.assigns})

    case step do
      :next -> {:next, Plug.Conn.assign(conn, :passed, true)}
      :ok -> {:ok, %{"body" => 2, "path" => 2}, Plug.Conn.assign(conn, :parsed, true)}
      :large -> {:error, :too_large, conn}
      :invalid -> :invalid
      :unexpected -> raise "unexpected parser invocation"
    end
  end
end

defmodule FormReader do
  def read(conn, opts, ref, result) do
    send(self(), {ref, conn, opts})
    result.(conn)
  end
end

defmodule PartProbe do
  def read_req_body({[], _} = state, _), do: {:ok, "", state}
  def read_req_body({[:timeout], _}, _), do: {:error, :timeout}

  def read_req_body({[chunk | rest], history}, opts) do
    status = if rest == [], do: :ok, else: :more
    {status, chunk, {rest, [opts | history]}}
  end
end

defmodule BodyProbe do
  def read_req_body({ref, result}, opts) do
    send(self(), {ref, opts})

    case result do
      :raise -> raise "reader failed"
      _ -> result
    end
  end
end

defmodule BodyPipeline do
  use Temper.Plug.Builder
  plug(:consume)
  plug(:echo)

  defp consume(conn, _opts), do: consume(conn, conn.assigns.api, [])

  defp consume(conn, api, chunks) do
    case api.read_body(conn, length: conn.assigns.limit) do
      {:more, data, next} -> consume(next, api, [data | chunks])
      {:ok, data, next} -> api.assign(next, :chunks, Enum.reverse([data | chunks]))
      {:error, _} -> api.halt(conn)
    end
  end

  defp echo(conn, _opts), do: conn.assigns.api.send_resp(conn, 200, conn.assigns.chunks)
end

defmodule CookieReadProbe do
  defstruct [:ref, :entries]

  def fetch(%{ref: ref, entries: entries}, key) do
    send(self(), {ref, key})
    if key == "stop", do: raise("lookup failed")
    Map.fetch(entries, key)
  end
end

defmodule DeliveryProbe do
  def send_file(:fail, _, _, _, _, _), do: {:error, :closed}

  def send_file(ref, status, headers, file, offset, length) do
    send(self(), {ref, :file, status, headers, file, offset, length})
    {:ok, :delivered, {:next, ref}}
  end

  def send_chunked(:fail, _, _), do: {:error, :closed}

  def send_chunked(ref, status, headers) do
    send(self(), {ref, :begin, status, headers})
    {:ok, :streaming, {:next, ref}}
  end

  def chunk({ref, reply}, data) do
    send(self(), {ref, :chunk, data})
    reply
  end

  def send_resp(:fail, _, _, _), do: {:error, :closed}

  def send_resp(ref, status, headers, body) do
    send(self(), {ref, status, headers, body})
    {:ok, :delivered, {:next, ref}}
  end
end

{:ok, _} = Application.ensure_all_started(:telemetry)
ExUnit.start()

defmodule ReferenceErrors do
  use Plug.ErrorHandler
  def call(conn, action), do: action.(conn)

  @impl true
  def handle_errors(conn, info), do: send(self(), {:handled, conn, info})
end

defmodule GeneratedErrors do
  use Temper.Plug.ErrorHandler
  def call(conn, action), do: action.(conn)

  @impl true
  def handle_errors(conn, info), do: send(self(), {:handled, conn, info})
end

defmodule DeferredParserCause do
  defexception [:owner, :text]

  @impl true
  def message(error) do
    send(error.owner, :formatted)
    error.text
  end
end

defmodule PlugParityTest do
  use ExUnit.Case, async: true

  test "Plug accepts a generated host token in a separate request process" do
    fixture = String.duplicate("synthetic-fixture", 8)
    target = "https://one.example/submit"

    {state, token} =
      Task.async(fn ->
        :ok = Temper.Plug.CSRFProtection.load_state(fixture, nil)
        token = Temper.Plug.CSRFProtection.get_csrf_token_for(target)
        {Temper.Plug.CSRFProtection.dump_state(), token}
      end)
      |> Task.await()

    conn =
      Plug.Test.conn(:post, target)
      |> Map.replace!(:secret_key_base, fixture)
      |> Plug.Test.init_test_session(%{"_csrf_token" => state})
      |> Plug.Conn.put_req_header("x-csrf-token", token)
      |> Plug.CSRFProtection.call(Plug.CSRFProtection.init([]))
      |> Plug.Conn.send_resp(200, "accepted")

    assert Plug.Test.sent_resp(conn) == {200, conn.resp_headers, "accepted"}
    assert Plug.Conn.get_session(conn, "_csrf_token") === state
    assert Process.get(:plug_unmasked_csrf_token) == nil
  end

  test "unfetched access matches every callback and never invokes an updater" do
    never = fn _ -> send(self(), :updated); :pop end
    for aspect <- [:cookies, :query_params, :params, :body_params, :other, nil, "cookies", "params", "query_params", "body_params"],
        key <- [:id, "π", <<255>>, %{nested: [1, 2]}, String.duplicate("π", 512)],
        {operation, args} <- [fetch: [key], get: [key, :default], pop: [key], get_and_update: [key, never]] do
      reference = %Plug.Conn.Unfetched{aspect: aspect}
      generated = %Temper.Plug.Conn.Unfetched{aspect: aspect}
      expected = assert_raise ArgumentError, fn ->
        apply(Plug.Conn.Unfetched, operation, [reference | args])
      end
      assert_raise ArgumentError, expected.message, fn ->
        apply(Temper.Plug.Conn.Unfetched, operation, [generated | args])
      end
      refute_received :updated
    end
  end

  test "dynamic access dispatches through the generated struct" do
    for aspect <- [:cookies, :params, :query_params, :body_params],
        access <- [
          fn value -> value["foo"] end,
          fn value -> Access.get(value, "foo", :fallback) end,
          fn value -> Access.pop(value, "foo") end,
          fn value -> Access.get_and_update(value, "foo", fn _ -> flunk("unexpected update") end) end
        ] do
      expected = assert_raise ArgumentError, fn -> access.(%Plug.Conn.Unfetched{aspect: aspect}) end
      assert_raise ArgumentError, expected.message, fn ->
        access.(%Temper.Plug.Conn.Unfetched{aspect: aspect})
      end
    end
  end

  test "native exception defaults, overrides and status dispatch agree with Plug" do
    for reference <- [
          Plug.BadRequestError, Plug.TimeoutError, Plug.Conn.NotSentError,
          Plug.CSRFProtection.InvalidCSRFTokenError, Plug.CSRFProtection.InvalidCrossOriginRequestError,
          Plug.Conn.AlreadySentError, Plug.Conn.CookieOverflowError, Plug.Conn.InvalidHeaderError,
          Plug.Conn.InvalidQueryError, Plug.Router.InvalidSpecError, Plug.Router.MalformedURIError,
          Plug.Static.InvalidPathError, Plug.Parsers.RequestTooLargeError
        ] do
      generated = Module.concat(Temper, reference)
      overrides = if Map.has_key?(reference.__struct__(), :plug_status), do: [[plug_status: :conflict]], else: []
      for options <- [[], "overridden", [message: "new message"]] ++ overrides do
        expected = reference.exception(options)
        actual = generated.exception(options)
        assert is_exception(actual, generated)
        assert Map.from_struct(actual) === Map.from_struct(expected)
        assert Exception.message(actual) === Exception.message(expected)
        assert Temper.Plug.Exception.status(actual) === Plug.Exception.status(expected)
        assert Plug.Exception.status(actual) === Plug.Exception.status(expected)
        assert_raise generated, Exception.message(expected), fn -> raise actual end
      end
    end
  end

  test "parser cause rendering is deferred and preserves inspected text" do
    for text <- ["quoted \"text\"\nnext", "π", <<255, 0>>] do
      cause = %DeferredParserCause{owner: self(), text: text}
      expected = Plug.Parsers.ParseError.exception(exception: cause)
      actual = Temper.Plug.Parsers.ParseError.exception(exception: cause)
      assert actual.exception === cause
      assert Temper.Plug.Exception.status(actual) == 400
      assert Plug.Exception.status(actual) == 400
      refute_received :formatted
      message = Exception.message(expected)
      assert_received :formatted
      assert Exception.message(actual) === message
      assert_received :formatted
      refute_received :formatted
    end
  end

  test "unsupported media messages preserve native conversion and raw bytes" do
    for media <- [nil, :json, "", "text/plain", "application/π", <<255, 0>>] do
      expected = Plug.Parsers.UnsupportedMediaTypeError.exception(media_type: media)
      actual = Temper.Plug.Parsers.UnsupportedMediaTypeError.exception(media_type: media)
      assert Map.from_struct(actual) === Map.from_struct(expected)
      assert Exception.message(actual) === Exception.message(expected)
      assert Temper.Plug.Exception.status(actual) == 415
      assert Plug.Exception.status(actual) == 415
    end
  end

  test "nullable exception defaults preserve nil, empty and overridden messages" do
    for {reference, status} <- [{Plug.UploadError, 500}, {Plug.Parsers.BadEncodingError, 400}],
        options <- [[], [message: nil], "", "nil", [message: "invalid π"]] do
      generated = Module.concat(Temper, reference)
      expected = reference.exception(options)
      actual = generated.exception(options)
      assert Map.from_struct(actual) === Map.from_struct(expected)
      assert generated.message(actual) === reference.message(expected)
      assert Temper.Plug.Exception.status(actual) == status
      assert Plug.Exception.status(actual) == status
      assert assert_raise(generated, fn -> raise actual end) === actual
    end
  end

  test "exception fallback resolves explicit statuses and rejects invalid values" do
    alias Temper.Plug.Exception, as: Generated
    for reason <- [%RuntimeError{}, %Plug.BadRequestError{}, %Plug.TimeoutError{},
                   %{plug_status: :conflict}, %{plug_status: 503}, :unknown, nil] do
      assert Generated.impl_for(reason) == Generated.Any
      assert Generated.status(reason) == Plug.Exception.status(reason)
      assert Generated.actions(reason) == Plug.Exception.actions(reason)
    end

    for invalid <- [99, 1000, nil, :unknown_status] do
      assert_raise FunctionClauseError, fn -> Plug.Exception.status(%{plug_status: invalid}) end
      assert_raise FunctionClauseError, fn -> Generated.status(%{plug_status: invalid}) end
    end
  end
  import Plug.Test

  setup_all do
    unless Process.whereis(Temper.Plug.Application),
      do: {:ok, _} = Temper.Plug.Application.start(:normal, [])
    unless Process.whereis(Plug.Crypto.Application),
      do: Plug.Crypto.Application.start(:normal, [])

    unless Process.whereis(Plug.Application), do: Plug.Application.start(:normal, [])

    :ok
  end

  defp wait_for_removal(path, attempts \\ 100)
  defp wait_for_removal(path, 0), do: refute(File.exists?(path))
  defp wait_for_removal(path, attempts) do
    if File.exists?(path) do
      Process.sleep(10)
      wait_for_removal(path, attempts - 1)
    end
  end

  test "generated upload values have the upstream fields and defaults" do
    for fields <- [[], [path: "/tmp/file", filename: "file", content_type: "text/plain"]] do
      assert Map.from_struct(struct!(Temper.Plug.Upload, fields)) ==
               Map.from_struct(struct!(Plug.Upload, fields))
    end
  end

  test "upload transfer rejects unknown paths and stale owners without deleting the file" do
    for api <- [Plug.Upload, Temper.Plug.Upload] do
      owner = self()
      recipient = spawn(fn -> receive do :done -> :ok end end)
      on_exit(fn -> send(recipient, :done) end)
      path = api.random_file!("part")
      assert {:error, :unknown_path} = api.give_away(path <> ".missing", recipient)
      assert {:error, :unknown_path} = api.give_away(path, owner, recipient)
      assert :ok = api.give_away(%Plug.Upload{path: path}, recipient)
      assert {:error, :unknown_path} = api.give_away(path, recipient, owner)
      assert File.exists?(path)
      send(recipient, :done)
      wait_for_removal(path)
    end
  end

  test "only one concurrent transfer wins and stale monitor messages cannot delete the upload" do
    owner = self()
    path = Temper.Plug.Upload.random_file!("race")
    assert :ok = Temper.Plug.Upload.give_away(path, owner)
    recipients = for _ <- 1..12, do: spawn(fn -> receive do :done -> :ok end end)
    on_exit(fn -> Enum.each(recipients, &send(&1, :done)) end)
    results = recipients |> Task.async_stream(fn pid ->
      {pid, Temper.Plug.Upload.give_away(path, pid, owner)}
    end) |> Enum.map(fn {:ok, result} -> result end)
    assert [{winner, :ok}] = Enum.filter(results, fn {_, reply} -> reply == :ok end)
    assert Enum.count(results, fn {_, r} -> r == {:error, :unknown_path} end) == 11
    send(Temper.Plug.Upload, {:DOWN, make_ref(), :process, winner, :normal})
    assert :ok = Temper.Plug.Upload.give_away(path, owner, winner)
    assert File.exists?(path)
    assert :ok = Temper.Plug.Upload.give_away(path, winner)
    send(winner, :done)
    wait_for_removal(path)
  end

  test "upload paths stay under the generated private directory" do
    for prefix <- ["../escape", "sub/path", "sub\\path", <<0>>] do
      assert_raise ArgumentError, fn -> Temper.Plug.Upload.random_file(prefix) end
    end
    path = Temper.Plug.Upload.random_file!("part")
    assert Bitwise.band(File.stat!(Path.dirname(path)).mode, 0o777) == 0o700
    assert {:error, :unknown_path} = Plug.Upload.give_away(path, self())
    assert File.exists?(path)
  end

  test "ETS hits refresh only the timestamp and misses leave the table empty" do
    for store <- [Plug.Session.ETS, Temper.Plug.Session.ETS] do
      table = :ets.new(:records, [:private])
      assert {nil, %{}} == store.get(%{}, "key", table)
      assert :ets.info(table, :size) == 0
      :ets.insert(table, {"key", %{n: 1}, {0, 0, 0}})
      assert {"key", %{n: 1}} == store.get(%{}, "key", table)
      assert [{"key", %{n: 1}, stamp}] = :ets.lookup(table, "key")
      assert stamp > {0, 0, 0}
      assert "key" == store.put(%{}, "key", %{n: 2}, table)
      assert {"key", %{n: 2}} == store.get(%{}, "key", table)
      assert :ok == store.delete(%{}, "key", table)
      assert :ets.info(table, :size) == 0
    end
  end

  test "record reservation preserves occupied entries and stops after 100 attempts" do
    table = :ets.new(:reservations, [:private])
    :ets.insert(table, {:taken, :original})
    claim = fn key -> :ets.insert_new(table, {key, :new}) end
    count = fn -> :ets.update_counter(table, :tries, 1, {:tries, 0}) end
    candidate = fn -> if count.() < 3, do: :taken, else: :available end
    assert :available == Temper.Middleware.reserve_record(candidate, claim, fn -> flunk() end)
    assert [{:tries, 3}] == :ets.take(table, :tries)
    retry = fn ->
      count.()
      :taken
    end
    assert :full == Temper.Middleware.reserve_record(retry, claim, fn -> :full end)
    assert [{:tries, 100}] == :ets.lookup(table, :tries)
    assert [{:taken, :original}] == :ets.lookup(table, :taken)
    assert [{:available, :new}] == :ets.lookup(table, :available)
  end

  test "counted reservations accept the final candidate and stop on callback errors" do
    table = :ets.new(:attempts, [:private])
    candidate = fn -> :ets.update_counter(table, :tries, 1, {:tries, 0}) end
    exhausted = fn count -> send(self(), {:exhausted, count}) end

    assert Temper.Middleware.reserve_counted(candidate, &(&1 == 100), exhausted) == 100
    assert [{:tries, 100}] == :ets.take(table, :tries)
    refute_received {:exhausted, _}

    assert {:exhausted, 100} =
             Temper.Middleware.reserve_counted(candidate, fn _ -> false end, exhausted)

    assert_received {:exhausted, 100}
    assert [{:tries, 100}] == :ets.take(table, :tries)

    assert catch_throw(Temper.Middleware.reserve_counted(candidate, &throw/1, exhausted)) == 1
    assert [{:tries, 1}] == :ets.take(table, :tries)
    refute_received {:exhausted, _}
    :ets.delete(table)
  end

  test "test request cookies preserve duplicate, short and unrelated header values" do
    for key <- ["id", "id2", "", "π", <<255>>] do
      headers = [
        {"cookie", key <> "=old"}, {"cookie", ""}, {"cookie", key <> "2=keep"},
        {"cookie", "other=" <> key <> "=keep"}, {"x", key <> "=keep"},
        {"cookie", key <> "="}, {"Cookie", key <> "=keep"}
      ]
      request = %{conn(:get, "/") | req_headers: headers}
      assert Temper.Plug.Test.delete_req_cookie(request, key) === Plug.Test.delete_req_cookie(request, key)
      assert Temper.Plug.Test.put_req_cookie(request, key, "new") === Plug.Test.put_req_cookie(request, key, "new")
    end
  end

  test "fetched request cookies reject both mutation helpers" do
    request = conn(:get, "/") |> Temper.Plug.Conn.fetch_cookies()
    for client <- [Plug.Test, Temper.Plug.Test] do
      assert_raise ArgumentError, ~r/after cookies were fetched/, fn -> client.delete_req_cookie(request, "a") end
      assert_raise ArgumentError, ~r/after cookies were fetched/, fn -> client.put_req_cookie(request, "a", "b") end
    end
  end

  test "recycling uses raw cookie values even if the fetched map was transformed" do
    origin = conn(:get, "/") |> Plug.Test.put_req_cookie("a", "raw") |> Plug.Test.put_req_cookie("b", "old")
    previous = %{Temper.Plug.Conn.fetch_cookies(origin) |
      cookies: %{"a" => :decoded}, resp_cookies: %{"b" => %{max_age: 0}, "c" => %{value: ""}}}
    next = conn(:get, "/") |> Plug.Test.put_req_cookie("d", "existing")
    actual = Temper.Plug.Test.recycle_cookies(next, previous)
    assert actual === Plug.Test.recycle_cookies(next, previous)
    assert Temper.Plug.Conn.fetch_cookies(actual).req_cookies == %{"a" => "raw", "c" => "", "d" => "existing"}
  end

  test "test sessions merge repeated keys and preserve nil and opaque values" do
    request = conn(:get, "/")
    entries = [foo: 1, foo: 2, keep: make_ref()]
    init = fn client ->
      request |> client.init_test_session(entries) |> client.init_test_session(%{"foo" => nil})
    end
    actual = init.(Temper.Plug.Test)
    assert actual === init.(Plug.Test)
    assert Temper.Plug.Conn.get_session(actual, :foo, :absent) == nil
    assert Temper.Plug.Conn.get_session(actual, :keep) == entries[:keep]
  end

  test "generated test connections match Plug across raw and structured inputs" do
    snapshot = fn %{adapter: {_, state}} = request ->
      %{request | adapter: {:transport, Map.delete(state, :ref)}}
    end

    for method <- [:get, :head, :post, "patch"],
        path <- ["/", "https://example.org:8443//a/%2F/?id=original", "http://example.org"],
        input <- [nil, <<255, 0>>, [id: 3, items: [[key: "value"]]], %{"n" => [1, 2]}] do
      expected = Plug.Test.conn(method, path, input)
      actual = Temper.Plug.Test.conn(method, path, input)
      assert snapshot.(actual) === snapshot.(expected)
    end
  end

  test "sent response lookup isolates refs, retains a single result and rejects duplicates" do
    for client <- [Plug.Test, Temper.Plug.Test] do
      first = client.conn(:get, "/")
      second = client.conn(:get, "/")
      assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(first) end
      a = Temper.Plug.Conn.send_resp(first, 201, "one")
      b = Temper.Plug.Conn.send_resp(second, 202, "two")
      assert {202, _, "two"} = client.sent_resp(b)
      assert {201, _, "one"} = client.sent_resp(a)
      assert {201, _, "one"} = client.sent_resp(a)
      {_, %{ref: ref}} = first.adapter
      send(self(), {ref, {201, [], "duplicate"}})
      assert_raise RuntimeError, ~r/more than once/, fn -> client.sent_resp(first) end
      assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(first) end
    end
  end

  test "transport notification helpers drain only the requested kind and reference" do
    request = Temper.Plug.Test.conn(:get, "/") |> Temper.Plug.Test.put_http_protocol(:"HTTP/2")
    assert Temper.Plug.Conn.get_http_protocol(request) == :"HTTP/2"
    {adapter, payload} = request.adapter
    other = Temper.Plug.Test.conn(:get, "/")
    adapter.inform(payload, 100, [])
    adapter.push(payload, "/asset", [])
    adapter.inform(payload, 103, [])
    assert Temper.Plug.Test.sent_informs(other) == []
    assert Temper.Plug.Test.sent_informs(request) == [{100, []}, {103, []}]
    assert Temper.Plug.Test.sent_informs(request) == []
    assert Temper.Plug.Test.sent_pushes(request) == [{"/asset", []}]
    assert Temper.Plug.Test.sent_pushes(request) == []
  end

  @transports [Plug.Adapters.Test.Conn, Temper.Plug.Adapters.Test.Conn]

  defp transport_state(method) do
    %{method: method, owner: self(), ref: make_ref(), chunks: nil, req_body: <<255, 0, 207, 128>>}
  end

  test "test transport reads byte boundaries and keeps the unconsumed suffix" do
    for adapter <- @transports do
      state = transport_state("POST")
      assert {:more, "", ^state} = adapter.read_req_body(state, length: 0)
      assert {:more, <<255, 0, 207>>, tail} = adapter.read_req_body(state, length: 3)
      assert tail == %{state | req_body: <<128>>}
      assert {:ok, <<128>>, done} = adapter.read_req_body(tail, length: 1)
      assert {:ok, "", ^done} = adapter.read_req_body(done)
      assert {:ok, <<255, 0, 207, 128>>, ^done} = adapter.read_req_body(state, length: 8)
      assert_raise ArgumentError, fn -> adapter.read_req_body(state, length: -1) end
    end
  end

  test "HEAD suppresses file access, body conversion and chunk writes" do
    for adapter <- @transports do
      %{ref: ref} = state = transport_state("HEAD")
      assert {:ok, "", ^state} = adapter.send_resp(state, 200, [], :invalid_iodata)
      assert_receive {^ref, {200, [], ""}}
      assert {:ok, "", ^state} = adapter.send_file(state, 204, [], :invalid_path, 0, :all)
      assert_receive {^ref, {204, [], ""}}
      assert {:ok, "", ^state} = adapter.chunk(state, :invalid_iodata)
      refute_received {^ref, _}
    end
  end

  @tag :tmp_dir
  test "test transport delivers whole files and exact byte ranges", %{tmp_dir: dir} do
    path = Path.join(dir, "payload")
    bytes = <<255, 0, 1, 128>>
    File.write!(path, bytes)
    on_exit(fn -> File.rm!(path) end)
    for adapter <- @transports, {offset, count, expected} <- [{0, :all, bytes}, {1, 2, <<0, 1>>}, {2, :all, <<1, 128>>}] do
      %{ref: ref} = state = transport_state("GET")
      assert {:ok, ^expected, ^state} = adapter.send_file(state, 206, [], path, offset, count)
      assert_receive {^ref, {206, [], ^expected}}
    end
  end

  test "nested response iodata is delivered to the owner and chunks accumulate" do
    for adapter <- @transports do
      %{ref: ref} = state = transport_state("GET")
      task = Task.async(fn -> adapter.send_resp(state, 200, [], [0, [<<255>>, "x"]]) end)
      assert {:ok, <<0, 255, 120>>, ^state} = Task.await(task)
      assert_receive {^ref, {200, [], <<0, 255, 120>>}}
      assert {:ok, "", open} = adapter.send_chunked(state, 200, [])
      assert {:ok, "ab", next} = adapter.chunk(open, ["a", [98]])
      assert {:ok, "abc", final} = adapter.chunk(next, "c")
      assert final == %{state | chunks: "abc"}
      refute_received {^ref, _}
    end
  end

  test "test transport notifications keep order and report refused upgrades" do
    for adapter <- @transports do
      %{ref: ref} = state = transport_state("GET")
      assert :ok = adapter.inform(state, 103, [])
      assert :ok = adapter.push(state, "/a", [])
      assert {:ok, ^state} = adapter.upgrade(state, :supported, [1])
      assert {:error, :not_supported} = adapter.upgrade(state, :not_supported, [2])
      events = for _ <- 1..4 do
        assert_receive {^ref, kind, event}
        {kind, event}
      end
      assert events == [inform: {103, []}, push: {"/a", []}, upgrade: {:supported, [1]}, upgrade: {:not_supported, [2]}]
    end
  end

  test "generated test payload supports metadata queries and test header validation" do
    input = conn(:get, "/")
    {_, state} = input.adapter
    request = %{input | adapter: {Temper.Plug.Adapters.Test.Conn, state}}
    for callback <- [:get_peer_data, :get_sock_data, :get_ssl_data, :get_http_protocol] do
      assert apply(Temper.Plug.Conn, callback, [request]) == apply(Plug.Conn, callback, [input])
    end
    assert_raise Plug.Conn.InvalidHeaderError, fn ->
      Temper.Plug.Conn.put_req_header(request, "Mixed-Case", "value")
    end
  end

  test "adapter construction preserves the entire connection including raw path bytes" do
    adapter = {__MODULE__, %{ref: make_ref()}}
    headers = [{"x-example", "first"}, {"x-example", "second"}]
    for path <- ["", "/", "//a///b/", "π/%2F/+/", <<255, 47, 128>>],
        query <- [nil, "", "x=%2F&y=a+b", <<255>>],
        {scheme, port} <- [{"https", 8443}, {"http", nil}],
        ip <- [{127, 0, 0, 1}, {0, 0, 0, 0, 0, 0, 0, 1}] do
      uri = %URI{scheme: scheme, port: port, host: "example.org", path: path, query: query}
      expected = Plug.Conn.Adapter.conn(adapter, "PATCH", uri, ip, headers)
      actual = Temper.Plug.Conn.Adapter.conn(adapter, "PATCH", uri, ip, headers)
      assert actual === expected
      assert actual.owner == self()
    end
  end

  test "adapter owner is the calling process even when the payload was created elsewhere" do
    source = conn(:get, "/")
    uri = URI.parse("http://example.org/")
    task = Task.async(fn ->
      Temper.Plug.Conn.Adapter.conn(source.adapter, "GET", uri, source.remote_ip, [])
    end)
    assert Task.await(task).owner == task.pid
  end

  test "adapter construction matches malformed URI and missing path failures" do
    for module <- [Plug.Conn.Adapter, Temper.Plug.Conn.Adapter] do
      build = fn uri -> module.conn({__MODULE__, nil}, "GET", uri, {127, 0, 0, 1}, []) end
      assert_raise MatchError, fn -> build.(%{}) end
      assert_raise ArgumentError, fn -> build.(%URI{scheme: "http"}) end
      assert_raise ArgumentError, fn -> build.(%URI{path: "/"}) end
    end
  end

  test "session modules, atom shorthand and Unicode case conversion match Plug" do
    for name <- [Plug.Session.ETS, Temper.Plug.Session.ETS, :ets, :cookie, :cOoKiE, :straße, :Elixir, :"Elixir.", :""] do
      assert Temper.Plug.Session.Store.get(name) == Plug.Session.Store.get(name)
    end
  end

  test "session resolution rejects non-atom configuration" do
    for resolver <- [Plug.Session.Store, Temper.Plug.Session.Store] do
      assert_raise ArgumentError, fn -> resolver.get("cookie") end
    end
  end

  test "cookie shorthand selects the generated store and keeps explicit modules" do
    for {name, expected} <- [{:cookie, Temper.Plug.Session.COOKIE},
                            {Plug.Session.COOKIE, Plug.Session.COOKIE}] do
      assert %{store: ^expected} = Temper.Plug.Session.init(
        store: name, key: "example", signing_salt: "test signing")
    end
    assert :ok = Temper.Plug.Session.COOKIE.delete(conn(:get, "/"), nil, %{})
  end

  test "fresh cookies round trip between the generated and reference stores" do
    base = :crypto.strong_rand_bytes(64)
    input = %{conn(:get, "/") | secret_key_base: base}
    data = %{"locale" => "日本語", "cart" => [1, 2, 3]}
    generated = Temper.Plug.Session.COOKIE
    reference = Plug.Session.COOKIE

    for encryption <- [nil, "test encryption"], prederive <- [false, true] do
      options = [signing_salt: "test signing", encryption_salt: encryption, log: false]
      options = if prederive, do: [secret_key_base: base] ++ options, else: options
      cfg = generated.init(options)
      refute Map.has_key?(cfg, :secret_key_base)
      ref = reference.init(options)
      left = generated.put(input, nil, data, cfg)
      right = reference.put(input, nil, data, ref)
      assert {:term, ^data} = reference.get(input, left, ref)
      assert {:term, ^data} = generated.get(input, right, cfg)
      if is_nil(encryption), do: assert(left == right)
    end
  end

  test "ETS shorthand uses generated code and explicit store modules keep their identity" do
    for {name, expected} <- [{:ets, Temper.Plug.Session.ETS}, {Plug.Session.ETS, Plug.Session.ETS}] do
      assert %{store: ^expected, store_config: :records} =
               Temper.Plug.Session.init(store: name, key: "example", table: :records)

      assert_raise KeyError, fn -> Temper.Plug.Session.init(store: name, key: "example") end
    end
  end

  test "concurrent ETS writers can read back their own records" do
    table = :ets.new(:records, [:public])
    store = Temper.Plug.Session.ETS
    1..32
    |> Task.async_stream(fn n ->
      key = store.put(%{}, nil, %{n: n}, table)
      assert {^key, %{n: ^n}} = store.get(%{}, key, table)
      :ok
    end)
    |> Enum.each(fn result -> assert {:ok, :ok} == result end)

    assert :ets.info(table, :size) == 32
  end

  defp caught(fun) do
    fun.()
    flunk("expected a nonlocal return")
  catch
    kind, reason -> {kind, reason, __STACKTRACE__}
  end

  test "custom error callbacks receive normalized reasons before the original failure escapes" do
    input = conn(:get, "/")
    stack = [{Example, :run, 1, []}]
    for api <- [ReferenceErrors, GeneratedErrors],
        {kind, reason} <- [error: :badarg, throw: :halted, exit: {:shutdown, 7}] do
      action = fn _ -> :erlang.raise(kind, reason, stack) end
      assert {^kind, ^reason, ^stack} = caught(fn -> api.call(input, action) end)
      assert_received {:handled, ready, %{kind: ^kind, reason: normalized, stack: ^stack}}
      assert ready === %{input | status: 500}
      assert normalized === Exception.normalize(kind, reason, stack)
      refute_received {:handled, _, _}
    end
  end

  test "the handler uses the failing connection and stack from native and generated wrappers" do
    initial = conn(:get, "/")
    updated = Plug.Conn.assign(initial, :stage, :dispatch)
    stack = [{Example, :dispatch, 2, []}]
    reason = Plug.Conn.InvalidQueryError.exception(message: "bad query")

    for {api, wrapper} <- [
          {ReferenceErrors, Plug.Conn.WrapperError},
          {GeneratedErrors, Plug.Conn.WrapperError},
          {GeneratedErrors, Temper.Plug.Conn.WrapperError}
        ] do
      action = fn _ -> wrapper.reraise(updated, :error, reason, stack) end
      assert {:error, raised, ^stack} = caught(fn -> api.call(initial, action) end)
      assert is_struct(raised, wrapper)
      assert raised.conn === updated
      assert_received {:handled, ready, %{kind: :error, reason: ^reason, stack: ^stack}}
      assert ready === %{updated | status: Plug.Exception.status(reason)}
    end
  end

  test "an existing sent marker is requeued once and suppresses custom handlers" do
    input = conn(:get, "/")
    for api <- [ReferenceErrors, GeneratedErrors] do
      send(self(), {:plug_conn, :sent})
      assert catch_throw(api.call(input, fn _ -> throw(:done) end)) == :done
      assert_received {:plug_conn, :sent}
      refute_received {:plug_conn, :sent}
      refute_received {:handled, _, _}
      assert api.call(input, & &1) === input
    end
  end

  test "wrapper errors keep the initial connection, reason, banner and real raise stack" do
    original = conn(:get, "/first")
    replacement = conn(:get, "/later")
    later = [{Example, :handle, 2, []}]

    for api <- [Plug.Conn.WrapperError, Temper.Plug.Conn.WrapperError],
        reason <- [RuntimeError.exception("oops"), :badarg, {:unexpected, 42}] do
      stack = [{Example, :send, 1, [file: ~c"example.ex", line: 9]}]
      assert {:error, wrapper, ^stack} = caught(fn -> api.reraise(original, :error, reason, stack) end)
      assert is_struct(wrapper, api)
      assert %{conn: ^original, kind: :error, reason: ^reason, stack: ^stack} = wrapper
      assert Exception.message(wrapper) == Exception.format_banner(:error, reason, stack)
      assert {:error, ^wrapper, ^stack} = caught(fn -> api.reraise(wrapper) end)
      assert {:error, ^wrapper, ^stack} =
               caught(fn -> api.reraise(replacement, :error, wrapper, later) end)
    end
  end

  test "throw and exit leave even a wrapped reason untouched" do
    for api <- [Plug.Conn.WrapperError, Temper.Plug.Conn.WrapperError], kind <- [:exit, :throw] do
      stack = [{Example, :terminate, 1, []}]
      wrapper = struct!(api, kind: :error, reason: :old, stack: [])
      assert {^kind, ^wrapper, ^stack} = caught(fn -> api.reraise(:unused, kind, wrapper, stack) end)
    end
  end

  test "legacy wrapper entry point uses an empty stack" do
    for api <- [Plug.Conn.WrapperError, Temper.Plug.Conn.WrapperError] do
      assert {:error, wrapper, []} = caught(fn -> apply(api, :reraise, [:conn, :error, :badarg]) end)
      assert %{conn: :conn, kind: :error, reason: :badarg, stack: []} = wrapper
    end
  end

  test "logger defers status formatting when its log level is disabled" do
    for middleware <- [Plug.Logger, Temper.Plug.Logger] do
      # A process filter runs after Logger has evaluated the message.
      # Set the module level so Logger skips the formatter entirely.
      previous = Logger.get_module_level(middleware)
      Logger.put_module_level(middleware, :error)
      on_exit(fn ->
        Logger.delete_module_level(middleware)
        for {mod, level} <- previous, do: Logger.put_module_level(mod, level)
      end)

      assert middleware.init([]) == :info
      pending = middleware.call(conn(:get, "/"), middleware.init(log: :debug))
      [finish] = pending.private.before_send
      assert is_nil(pending.status)
      assert finish.(pending) === pending
    end
  end

  test "logger observes regular and chunked delivery with the original path" do
    for {middleware, connection} <- [{Plug.Logger, Plug.Conn}, {Temper.Plug.Logger, Temper.Plug.Conn}],
        {mode, label} <- [regular: "Sent", chunked: "Chunked"] do
      output =
        ExUnit.CaptureLog.capture_log([format: "$message\n"], fn ->
          input = conn(:post, "/one//two/?query=1")
          pending = middleware.call(input, middleware.init(log: :warning))
          case mode do
            :regular -> connection.send_resp(pending, 202, "ok")
            :chunked -> connection.send_chunked(pending, 202)
          end
        end)

      assert ["POST /one//two/", response] = String.split(output, "\n", trim: true)
      assert response =~ ~r/^#{label} 202 in [0-9]+[µm]s$/u
    end
  end

  def record_event(event, measurements, metadata, pid) do
    send(pid, {event, measurements, metadata})
  end

  test "telemetry captures the connection at send time in callback order" do
    id = make_ref()
    start = [:temper, :example, :start]
    stop = [:temper, :example, :stop]
    :ok = :telemetry.attach_many(id, [start, stop], &__MODULE__.record_event/4, self())
    on_exit(fn -> :telemetry.detach(id) end)

    for {middleware, connection} <- [{Plug.Telemetry, Plug.Conn}, {Temper.Plug.Telemetry, Temper.Plug.Conn}] do
      initial = conn(:get, "/")
      opts = middleware.init(event_prefix: [:temper, :example], tag: id)
      pending = middleware.call(initial, opts)
      assert_received {^start, %{system_time: system}, %{conn: ^initial, options: [tag: ^id]}}
      assert is_integer(system)
      refute_received {^stop, _, _}
      changed = connection.register_before_send(pending, &connection.assign(&1, :latest, true))
      assert %{state: :sent} = connection.send_resp(changed, 202, "accepted")
      assert_received {^stop, %{duration: elapsed}, %{conn: updated, options: [tag: ^id]}}
      assert is_integer(elapsed) and elapsed >= 0
      assert %{status: 202, state: :set, assigns: %{latest: true}} = updated
      refute_received {^stop, _, _}
    end
  end

  test "both comparisons run in order before rejection" do
    check = fn expected, actual ->
      send(self(), {:compared, expected, actual})
      Plug.Crypto.secure_compare(expected, actual)
    end
    deny = fn -> send(self(), :rejected) end
    assert :rejected == Temper.Middleware.basic_access(:ok, "a", "b", "x", "b", check, deny)
    assert_received first
    assert first == {:compared, "a", "x"}
    assert_received second
    assert second == {:compared, "b", "b"}
    assert_received :rejected
    refute_received {:compared, _, _}
  end

  test "basic credentials preserve every byte and use only the first colon" do
    for byte <- 0..255 do
      user = <<byte, 0>>
      password = <<?:, byte, ?:>>
      header = Plug.BasicAuth.encode_basic_auth(user, password)
      assert Temper.Plug.BasicAuth.encode_basic_auth(user, password) === header
      input = %{conn(:get, "/") | req_headers: [{"authorization", header}]}
      assert Temper.Plug.BasicAuth.parse_basic_auth(input) === Plug.BasicAuth.parse_basic_auth(input)
    end
  end

  test "malformed basic headers preserve Plug's parse and challenge outcomes" do
    valid = Plug.BasicAuth.encode_basic_auth("a", "b")
    for header <- ["", "Basic", "Basic ", "basic YTpi", " Basic YTpi", "Basic  YTpi",
                   "Basic YTpi ", "Basic YTpi=", "Basic !!!", "Basic YQ==", "Basic Og==",
                   "Basic " <> <<255>>, "Basic\tYTpi", "Bearer YTpi", valid],
        values <- [[header], [header, valid], [valid, header]] do
      input = %{conn(:get, "/") | req_headers: Enum.map(values, &{"authorization", &1})}
      opts = [username: "a", password: "b"]
      assert Temper.Plug.BasicAuth.parse_basic_auth(input) === Plug.BasicAuth.parse_basic_auth(input)
      assert Temper.Plug.BasicAuth.basic_auth(input, opts) === Plug.BasicAuth.basic_auth(input, opts)
    end
  end

  test "basic auth preserves binary fields and rejects duplicate headers in a pipeline" do
    for {user, password} <- [{"", ""}, {"abc", ":x:"}, {<<255>>, <<0, 254>>}] do
      token = Plug.BasicAuth.encode_basic_auth(user, password)
      assert Temper.Plug.BasicAuth.encode_basic_auth(user, password) == token
      opts = [username: user, password: password, realm: ~s(a"b)]
      for n <- 0..2 do
        input = %{conn(:get, "/") | req_headers: List.duplicate({"authorization", token}, n)}
        assert Temper.Plug.BasicAuth.parse_basic_auth(input) === Plug.BasicAuth.parse_basic_auth(input)
        expected = Plug.BasicAuth.basic_auth(input, opts)
        output = Temper.Plug.run(input, [
          fn c -> Temper.Plug.BasicAuth.basic_auth(c, opts) end,
          fn c -> %{c | assigns: %{continued: true}} end
        ])
        assert output === if(n == 1, do: %{expected | assigns: %{continued: true}}, else: expected)
        assert Temper.Plug.BasicAuth.request_basic_auth(input, opts) === Plug.BasicAuth.request_basic_auth(input, opts)
      end
    end
  end

  test "SSL option order, defaults, flags, errors and overrides agree with Plug" do
    for credentials <- [
          [], [key: "example"], [cert: "example"], [sni_hosts: []], [sni_fun: nil],
          [certs_keys: [%{key: "example", cert: "example"}]], [keyfile: "relative", certfile: "relative"]
        ],
        profile <- [nil, :strong, :compatible, :unknown],
        versions <- [[], [versions: []], [versions: [:"tlsv1.3"]], [versions: [:"tlsv1.2", :"tlsv1.3"]]],
        extra <- [[], [password: "example", reuse_sessions: false, secure_renegotiate: false],
                  [ciphers: ["invalid"]], [ciphers: [], eccs: [], honor_cipher_order: false]] do
      options = [:inet6, {:cipher_suite, profile} | credentials ++ versions ++ extra]
      assert Temper.Plug.SSL.configure(options) === Plug.SSL.configure(options), inspect(options)
    end
  end

  test "SSL normalizes absolute option paths and preserves nested pair order" do
    first = %{keyfile: __ENV__.file, certfile: __ENV__.file, password: "example"}
    second = %{key: "example", cert: "example"}
    options = [:inet6, certs_keys: [first, second], cacertfile: __ENV__.file,
               dhfile: to_charlist(__ENV__.file), password: "é"]
    assert Temper.Plug.SSL.configure(options) === Plug.SSL.configure(options)
  end

  test "SSL rewrites precede host exclusions and lazy redirect host selection" do
    for host <- ["localhost", "secure.example"], proto <- ["http", "https"] do
      headers = [{"x-forwarded-host", host}, {"x-forwarded-proto", proto}]
      input = %{conn(:get, "/") | req_headers: headers}
      # A host provider must never run on either bypass path.
      opts = [rewrite_on: [:x_forwarded_host, :x_forwarded_proto], log: false,
              host: {Map, :fetch!, [%{}, :unexpected]}]
      if host == "localhost" or proto == "https" do
        expected = Plug.SSL.call(input, Plug.SSL.init(opts))
        assert Temper.Plug.run(input, [{Temper.Plug.SSL, opts}]) === expected
      else
        assert_raise KeyError, fn -> Temper.Plug.run(input, [{Temper.Plug.SSL, opts}]) end
      end
    end
  end

  test "SSL redirects preserve path and query bytes and halt the pipeline" do
    for method <- [:get, :head, :patch], query <- ["", "a=1&a=%20+b", <<255>>] do
      opts = [host: "cdn.example:8443", log: false]
      run = fn api ->
        input = %{conn(method, "http://example.com/%2F") | query_string: query}
        output = api.run(input, [{Module.concat(api, SSL), opts}, fn _ -> flunk("continued") end])
        assert output.halted
        {output.status, output.resp_headers, output.state, sent_resp(output)}
      end
      assert run.(Temper.Plug) === run.(Plug)
    end
  end

  test "proxy rewrites preserve ordering, duplicate values and nonstandard ports" do
    proto = :x_forwarded_proto
    port = :x_forwarded_port

    for {scheme, current} <- [{:http, 80}, {:https, 443}, {:http, 8000}, {:https, 80}],
        requested <- ["http", "https", "HTTPS", "http,https", <<255>>],
        supplied <- ["80", "443", "+007", "-1", "34359738368", "80 ", "", <<255>>],
        rules <- [[proto, port], [port, proto], [proto, port, proto]] do
      headers = [{"x-forwarded-proto", requested}, {"x-forwarded-port", supplied}]
      input = %{conn(:get, "/") | scheme: scheme, port: current, req_headers: headers}
      assert Temper.Plug.RewriteOn.call(input, rules) === Plug.RewriteOn.call(input, rules)
    end

    for field <- [:scheme, :host, :port, :remote_ip], values <- [[], ["http", "https"]] do
      input = %{conn(:get, "/") | req_headers: for(value <- values, do: {"x-custom", value})}
      rules = [{field, "x-custom"}]
      assert Plug.RewriteOn.call(input, rules) === input
      assert Temper.Plug.RewriteOn.call(input, rules) === input
    end
  end

  test "forwarded addresses split once and configured providers run in the pipeline" do
    for address <- ["::1,127.0.0.1", "127.0.0.1, ::1", ",127.0.0.1", " ::1", "bad", "::1," <> <<255>>] do
      headers = [{"x-forwarded-for", address}, {"x-forwarded-host", "a,b"}]
      input = %{conn(:get, "/") | req_headers: headers}
      opts = {List, :flatten, [[:x_forwarded_for, [:x_forwarded_host]]]}
      expected = Plug.RewriteOn.call(input, Plug.RewriteOn.init(opts))
      assert Temper.Plug.run(input, [{Temper.Plug.RewriteOn, opts}]) === expected
    end
  end

  test "request IDs use the first header and count bytes at both boundaries" do
    opts = [http_header: "x-trace", assign_as: :trace, logger_metadata_key: :trace_id]
    assert Temper.Plug.RequestId.init(opts) === Plug.RequestId.init(opts)
    second = String.duplicate("s", 25)

    for first <- [String.duplicate("a", 19), String.duplicate("π", 10),
                  String.duplicate("a", 200), String.duplicate("a", 201),
                  :binary.copy(<<255>>, 21)] do
      input = %{conn(:get, "/") | req_headers: [{"x-trace", first}, {"x-trace", second}]}

      for mod <- [Plug.RequestId, Temper.Plug.RequestId] do
        output = mod.call(input, mod.init(opts))
        [id] = Plug.Conn.get_resp_header(output, "x-trace")
        assert output.assigns.trace === id
        assert Logger.metadata()[:trace_id] === id
        assert output.req_headers === input.req_headers

        if byte_size(first) in 20..200 do
          assert id === first
        else
          refute id in [first, second]
          assert <<_time::64, process::24, _counter::32>> = Base.url_decode64!(id)
          assert process == :erlang.phash2({node(), self()}, 16_777_216)
        end
      end
    end
  end

  test "request IDs propagate through the generated pipeline and log before a failed write" do
    ids =
      for _ <- 1..16 do
        output = Temper.Plug.run(conn(:get, "/"), [{Temper.Plug.RequestId, [assign_as: :id]}])
        assert output.assigns.id == Logger.metadata()[:request_id]
        assert [output.assigns.id] == Plug.Conn.get_resp_header(output, "x-request-id")
        output.assigns.id
      end

    assert length(Enum.uniq(ids)) == length(ids)

    for mod <- [Plug.RequestId, Temper.Plug.RequestId] do
      id = String.duplicate("z", 20)
      input = %{conn(:get, "/") | state: :sent, req_headers: [{"x-request-id", id}]}
      Logger.metadata(request_id: nil)
      assert_raise Plug.Conn.AlreadySentError, fn -> mod.call(input, mod.init([])) end
      assert Logger.metadata()[:request_id] === id
    end
  end

  test "connection maps retain arbitrary values and enforce atom keys on single writes" do
    base =
      conn(:get, "/")
      |> Plug.Conn.assign(:keep, make_ref())
      |> Plug.Conn.put_private(:keep, self())

    for fun <- [:assign, :put_private], state <- [:unset, :sent, :upgraded] do
      input = %{base | state: state}

      for key <- [:new, :keep, nil, false],
          value <- [nil, self(), make_ref(), &Function.identity/1] do
        assert apply(Temper.Plug.Conn, fun, [input, key, value]) ===
                 apply(Plug.Conn, fun, [input, key, value])
      end

      for module <- [Plug.Conn, Temper.Plug.Conn], key <- ["name", 1, {}] do
        assert_raise FunctionClauseError, fn -> apply(module, fun, [input, key, :value]) end
      end
    end
  end

  test "merges consume enumerables once, including non-atom and repeated keys" do
    input =
      conn(:get, "/")
      |> Plug.Conn.assign(:keep, :original)
      |> Plug.Conn.put_private(:keep, :original)

    pairs = [{:keep, :first}, {"keep", :binary}, {:keep, :last}, {7, nil}]

    for fun <- [:merge_assigns, :merge_private] do
      for entries <- [[], pairs, Map.new(pairs)] do
        assert apply(Temper.Plug.Conn, fun, [input, entries]) ===
                 apply(Plug.Conn, fun, [input, entries])
      end

      stream = Stream.each(pairs, &send(self(), {:entry, &1}))

      assert apply(Temper.Plug.Conn, fun, [input, stream]) ===
               apply(Plug.Conn, fun, [input, pairs])

      for pair <- pairs do
        assert_received {:entry, actual}
        assert actual === pair
      end

      refute_received {:entry, _}

      for entries <- [nil, [:invalid], [{:a, 1}, :bad]] do
        errors =
          for module <- [Plug.Conn, Temper.Plug.Conn] do
            try do
              apply(module, fun, [input, entries])
              :unexpected_success
            rescue
              error -> {error.__struct__, Exception.message(error)}
            end
          end

        assert [{type, message}, {type, message}] = errors
      end
    end
  end

  test "halt only sets the halted field and is idempotent in every response state" do
    base = conn(:get, "/") |> Plug.Conn.assign(:opaque, make_ref())

    for state <- [:unset, :set, :set_chunked, :set_file, :file, :chunked, :sent, :upgraded],
        halted <- [false, true] do
      input = %{base | state: state, halted: halted}
      output = Temper.Plug.Conn.halt(input)
      assert output === Plug.Conn.halt(input)
      assert Temper.Plug.Conn.halt(output) === output
    end
  end

  test "Plug.Builder stops before the response adapter only on halt" do
    for implementation <- [Plug.Conn, Temper.Plug.Conn] do
      input = conn(:get, "/stop") |> Plug.Conn.assign(:implementation, implementation)
      expected = input |> Plug.Conn.assign(:prepared, true) |> Plug.Conn.halt()
      output = HaltPipeline.call(input, [])
      assert output === expected
      assert_raise RuntimeError, ~r/no sent response/, fn -> sent_resp(output) end

      sent = Plug.Conn.send_resp(input, 202, "accepted")

      assert HaltPipeline.call(sent, []) ===
               sent |> Plug.Conn.assign(:prepared, true) |> Plug.Conn.halt()

      assert {202, _, "accepted"} = sent_resp(sent)

      continued =
        conn(:get, "/continue")
        |> Plug.Conn.assign(:implementation, implementation)
        |> HaltPipeline.call([])

      refute continued.halted
      assert {200, _, "finished"} = sent_resp(continued)
    end
  end

  test "portable traversal checks only reached items and passes state before the item" do
    stop = fn n ->
      send(self(), {:stop, n})
      n > 10
    end

    step = fn n, digit ->
      send(self(), {:step, n, digit})
      n * 10 + digit
    end

    assert Temper.Middleware.run_steps(5, [], stop, step) == 5
    refute_received _
    assert Temper.Middleware.run_steps(0, [1, 2, 3, 4], stop, step) == 12

    for expected <- [{:stop, 0}, {:step, 0, 1}, {:stop, 1}, {:step, 1, 2}, {:stop, 12}] do
      assert_received actual
      assert actual == expected
    end

    refute_received _

    assert Temper.Middleware.run_steps(0, List.duplicate(1, 100_000), fn _ -> false end, &+/2) ==
             100_000
  end

  test "generated unary pipeline matches Plug.run through halt and adapter delivery" do
    run = fn conn, steps -> Temper.Middleware.run_pipeline(conn, steps, & &1.halted) end
    input = conn(:head, "/")
    head = &Temper.Plug.Head.call(&1, [])
    prepare = &Temper.Plug.Conn.assign(&1, :method, &1.method)
    stop = &Temper.Plug.Conn.halt/1
    later = fn _ -> flunk("called a step after halt") end

    for steps <- [[], [head], [head, prepare], [head, prepare, stop, later]],
        initial <- [input, stop.(input)] do
      assert run.(initial, steps) === Plug.run(initial, steps)
    end

    finish = &Temper.Plug.Conn.send_resp(&1, 200, &1.assigns.method)

    for runner <- [run, &Plug.run/2], {method, body} <- [head: "", get: "GET"] do
      output = runner.(conn(method, "/"), [head, prepare, finish])
      assert output.state == :sent
      assert output.assigns.method == "GET"
      # The test adapter remembers HEAD even when middleware rewrites it.
      assert {200, _, ^body} = sent_resp(output)
    end
  end

  test "generated pipeline propagates step exceptions and stops checking after halt" do
    input = conn(:get, "/")
    failed = fn _ -> raise "step failed" end

    stop = fn c ->
      send(self(), :checked)
      c.halted
    end

    assert_raise RuntimeError, "step failed", fn ->
      Temper.Middleware.run_pipeline(input, [failed], stop)
    end

    assert_received :checked
    assert Temper.Middleware.run_pipeline(input, [&Plug.Conn.halt/1, failed, failed], stop).halted
    assert_received :checked
    assert_received :checked
    refute_received :checked
  end

  test "forward scopes both path fields and restores them after dispatch" do
    opts = make_ref()

    for path <- [[], ["one"], ["a", "b", "c"], ["β", "x", "z", "y"]],
        script <- [[], ["app", "v1"]],
        requested <- 0..10,
        target <- [ForwardProbe, {ForwardProbe, :observe}] do
      input = %{conn(:get, "/") | path_info: path, script_name: script}
      suffix = List.duplicate("unrelated", requested)
      result = Temper.Plug.forward(input, suffix, target, opts)
      assert result === Plug.forward(input, suffix, target, opts)
      assert result.path_info == path and result.script_name == script
      assert result.halted
    end
  end

  test "module initialization and calls interleave with unary steps" do
    for runner <- [Plug, Temper.Plug] do
      parent = self()

      step = fn conn ->
        send(parent, {:unary, conn.method})
        conn
      end

      input = conn(:head, "/")

      steps = [
        {DispatchProbe, parent},
        step,
        {DispatchProbe, parent},
        &Plug.Conn.halt/1,
        {DispatchProbe, parent}
      ]

      assert runner.run(input, steps) === Plug.Conn.halt(input)

      for expected <- [:init, {:called, "HEAD"}, {:unary, "HEAD"}, :init, {:called, "HEAD"}] do
        assert_received actual
        assert actual == expected
      end

      refute_received :init
      assert runner.run(Plug.Conn.halt(input), steps, :invalid_options) === Plug.Conn.halt(input)
      refute_received :init
      assert_raise FunctionClauseError, fn -> runner.run(input, [fn -> :wrong_arity end]) end

      assert_raise RuntimeError, "init failed", fn ->
        runner.run(input, [{DispatchProbe, :fail}])
      end

      assert_raise RuntimeError, "call failed", fn ->
        runner.run(input, [{DispatchProbe, :bad_call}])
      end
    end
  end

  test "Plug.run skips initialization after halt and skips all steps on pre-halted input" do
    input = conn(:head, "/")

    for {head, stop, later} <- [
          {Plug.Head, &Plug.Conn.halt/1, Plug.MethodOverride},
          {Temper.Plug.Head, &Temper.Plug.Conn.halt/1, Temper.Plug.MethodOverride}
        ] do
      # Invalid options would raise if the later module were initialized.
      steps = [{head, []}, stop, {later, [:unexpected]}]
      assert Plug.run(input, steps) === Plug.Conn.halt(%{input | method: "GET"})
      halted = stop.(input)
      assert Plug.run(halted, steps) === halted
      assert_raise FunctionClauseError, fn -> Plug.run(input, [{later, [:unexpected]}]) end
    end
  end

  defp prepare(module, operation, args) do
    {:ok, apply(module, operation, args)}
  rescue
    # The module differs for a failed resp/3 clause. Preserve the function
    # and arity so a status conversion failure cannot masquerade as one.
    e in FunctionClauseError ->
      {:clause, e.function, e.arity}

    e in [ArgumentError, Plug.Conn.AlreadySentError, Plug.Conn.InvalidHeaderError] ->
      {:error, e.__struct__, Exception.message(e)}
  end

  test "status lookup matches Plug for every numeric code and built-in atom" do
    for code <- 99..1000, op <- [:code, :reason_atom, :reason_phrase] do
      assert prepare(Temper.Plug.Conn.Status, op, [code]) ===
               prepare(Plug.Conn.Status, op, [code]),
             inspect({op, code})
    end

    for {code, _} <- Temper.Middleware.statuses() do
      atom = Plug.Conn.Status.reason_atom(code)
      assert Temper.Plug.Conn.Status.code(atom) === code
    end

    for invalid <- [:unknown_status, 200.0, "ok", nil, %{}, []] do
      assert_raise FunctionClauseError, fn -> Temper.Plug.Conn.Status.code(invalid) end
      assert_raise FunctionClauseError, fn -> Plug.Conn.Status.code(invalid) end
    end
  end

  test "response preparation preserves iodata and matches validation order in every state" do
    base = conn(:get, "/") |> Plug.Conn.assign(:opaque, make_ref())

    for state <- [:unset, :set, :set_chunked, :set_file, :file, :chunked, :sent, :upgraded],
        status <- [99, 100, 200, 999, 1000, :ok, :not_found, :invalid, nil, "200"] do
      input = %{base | state: state, status: 201, resp_body: "prior"}

      assert prepare(Temper.Plug.Conn, :put_status, [input, status]) ===
               prepare(Plug.Conn, :put_status, [input, status])

      for body <- ["", <<255>>, [], ["a", [98], <<0>>], [1 | "tail"], [:invalid], nil, :bad, 123] do
        args = [input, status, body]

        assert prepare(Temper.Plug.Conn, :resp, args) === prepare(Plug.Conn, :resp, args),
               inspect({state, status, body})
      end
    end

    refute_received {:plug_conn, :sent}
  end

  test "three-argument sends propagate preparation errors before adapter dispatch" do
    for state <- [:sent, :unset], status <- [:invalid, :ok], body <- [nil, :invalid] do
      input = %{conn(:get, "/") | state: state}
      args = [input, status, body]
      assert prepare(Temper.Plug.Conn, :send_resp, args) === prepare(Plug.Conn, :send_resp, args)
      assert_raise RuntimeError, ~r/no sent response/, fn -> sent_resp(input) end
    end

    refute_received {:plug_conn, :sent}
  end

  @tag :tmp_dir
  test "file delivery honors byte offsets, length defaults and HEAD", %{tmp_dir: dir} do
    path = Path.join(dir, "東京.bin")
    bytes = <<0, 255, "東京", 1, 2, 3>>
    File.write!(path, bytes)
    on_exit(fn -> File.rm!(path) end)

    for method <- [:get, :head],
        {range, expected} <- [
          {[], bytes},
          {[2], binary_part(bytes, 2, byte_size(bytes) - 2)},
          {[1, 4], binary_part(bytes, 1, 4)},
          {[9, 40], <<2, 3>>}
        ] do
      run = fn module ->
        sent = apply(module, :send_file, [conn(method, "/"), 206, path | range])
        assert sent.state == :file
        assert sent.resp_body == if(method == :head, do: "", else: expected)
        result = sent_resp(sent)
        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
        result
      end

      assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
    end
  end

  test "file callbacks see cleared body and preserve original owner, adapter and range" do
    ref = make_ref()

    callback = fn conn ->
      assert %{state: :set_file, status: 200, resp_body: nil} = conn

      %{
        conn
        | owner: nil,
          adapter: {DeliveryProbe, :fail},
          status: 206,
          resp_headers: [{"x", "changed"}]
      }
      |> Plug.Conn.put_resp_cookie("item", "value")
    end

    base =
      conn(:get, "/") |> Plug.Conn.resp(202, "old") |> Plug.Conn.register_before_send(callback)

    input = %{base | adapter: {DeliveryProbe, ref}}
    path = <<255, "opaque">>

    for {args, offset, length} <- [{[], 0, :all}, {[7], 7, :all}, {[8, 12], 8, 12}] do
      run = fn module ->
        sent = apply(module, :send_file, [input, :ok, path | args])
        assert_received first

        assert {^ref, :file, 206, [{"set-cookie", _}, {"x", "changed"}], ^path, ^offset, ^length} =
                 first

        assert_received {:plug_conn, :sent}
        assert sent.state == :file
        assert sent.resp_body == :delivered
        assert sent.adapter == {DeliveryProbe, {:next, ref}}
        assert_raise Plug.Conn.AlreadySentError, fn -> module.send_file(sent, 200, path) end
        refute_received {:plug_conn, :sent}
        sent
      end

      assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
    end
  end

  test "file errors preserve validation order and never notify the owner" do
    input = %{conn(:get, "/") | adapter: {DeliveryProbe, :fail}}

    for state <- [:unset, :set, :set_file, :set_chunked, :file, :sent, :chunked, :upgraded],
        status <- [:unknown_status, 200, nil],
        path <- [nil, "bad\0file", <<255, 0, 1>>] do
      args = [%{input | state: state}, status, path]
      assert prepare(Temper.Plug.Conn, :send_file, args) === prepare(Plug.Conn, :send_file, args)
    end

    for module <- [Temper.Plug.Conn, Plug.Conn] do
      assert_raise MatchError, fn -> module.send_file(input, 200, "test") end
      changed = Plug.Conn.register_before_send(input, &%{&1 | state: :set})
      assert_raise ArgumentError, fn -> module.send_file(changed, 200, "test") end
    end

    refute_received {:plug_conn, :sent}
  end

  test "chunked delivery keeps the original adapter and owner after callbacks" do
    ref = make_ref()

    change = fn conn ->
      assert %{state: :set_chunked, status: 200, resp_body: nil} = conn

      %{
        conn
        | status: 201,
          resp_headers: [{"x", "changed"}],
          owner: nil,
          adapter: {DeliveryProbe, :fail}
      }
      |> Plug.Conn.put_resp_cookie("item", "value")
    end

    base =
      conn(:get, "/") |> Plug.Conn.resp(202, "discard") |> Plug.Conn.register_before_send(change)

    input = %{base | adapter: {DeliveryProbe, ref}}

    run = fn module ->
      sent = module.send_chunked(input, :ok)
      assert_received first
      assert {^ref, :begin, 201, [{"set-cookie", _}, {"x", "changed"}]} = first
      assert_received {:plug_conn, :sent}
      assert sent.state == :chunked
      assert sent.adapter == {DeliveryProbe, {:next, ref}}
      assert sent.resp_body == :streaming
      assert_raise Plug.Conn.AlreadySentError, fn -> module.send_chunked(sent, 200) end
      refute_received {:plug_conn, :sent}
      sent
    end

    assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
  end

  test "chunked failures never notify and preserve invalid status precedence" do
    base = %{conn(:get, "/") | adapter: {DeliveryProbe, :fail}}

    for module <- [Plug.Conn, Temper.Plug.Conn] do
      assert_raise MatchError, fn -> module.send_chunked(base, 200) end
      changed = Plug.Conn.register_before_send(base, &%{&1 | state: :set})
      assert_raise ArgumentError, fn -> module.send_chunked(changed, 200) end
      refute_received {:plug_conn, :sent}
    end

    for state <- [:sent, :chunked, :upgraded, :file],
        status <- [200, :ok, :unknown_status, nil] do
      args = [%{base | state: state}, status]

      assert prepare(Temper.Plug.Conn, :send_chunked, args) ===
               prepare(Plug.Conn, :send_chunked, args)
    end

    refute_received {:plug_conn, :sent}
  end

  test "chunks skip empty iodata and preserve adapter replies and payloads" do
    ref = make_ref()
    base = conn(:get, "/")

    for reply <- [:ok, {:ok, "body", :next}, {:error, :closed}] do
      input = %{base | state: :chunked, adapter: {DeliveryProbe, {ref, reply}}}

      for empty <- ["", [], [[], [""], []], [[] | ""]], module <- [Plug.Conn, Temper.Plug.Conn] do
        assert {:ok, ^input} = module.chunk(input, empty)
        refute_received {^ref, :chunk, _}
      end

      for data <- ["a", [0], ["", [<<255>>]], [1 | "tail"]] do
        run = fn module ->
          result = module.chunk(input, data)
          assert_received {^ref, :chunk, ^data}
          refute_received {^ref, :chunk, _}
          result
        end

        assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
      end
    end

    for state <- [:unset, :set, :set_chunked, :set_file, :sent, :upgraded, :file],
        data <- [[], "", :invalid] do
      args = [%{base | state: state}, data]
      assert prepare(Temper.Plug.Conn, :chunk, args) === prepare(Plug.Conn, :chunk, args)
    end

    refute_received {:plug_conn, :sent}
  end

  test "chunk traversal handles deep heads, long tails and opaque binary fragments" do
    ref = make_ref()
    base = conn(:get, "/")
    input = %{base | state: :chunked, adapter: {DeliveryProbe, {ref, :ok}}}
    nested = Enum.reduce(1..500, "", fn _, acc -> [acc] end)
    flat = List.duplicate([], 10_000)

    for {data, skip} <- [
          {flat, true},
          {[nested, flat | ""], true},
          {[nested, flat | <<255>>], false},
          {[0 | flat], false},
          {[<<0, 255>> | <<128>>], false}
        ] do
      empty = Temper.Middleware.empty_data(data, &(&1 === [] or &1 === ""), &is_list/1, &hd/1, &tl/1)
      assert empty === skip

      for api <- [Plug.Conn, Temper.Plug.Conn] do
        assert {:ok, ^input} = api.chunk(input, data)
        unless skip, do: assert_received({^ref, :chunk, ^data})
        refute_received {^ref, :chunk, _}
      end
    end
  end

  test "a skipped chunk preserves the updated payload for the next write" do
    ref = make_ref()
    next = {ref, {:error, :closed}}
    base = conn(:get, "/")
    input = %{base | state: :chunked, adapter: {DeliveryProbe, {ref, {:ok, "written", next}}}}

    for api <- [Plug.Conn, Temper.Plug.Conn] do
      assert {:ok, updated} = api.chunk(input, "start")
      assert_received {^ref, :chunk, "start"}
      assert updated.resp_body === "written"
      assert updated.adapter === {DeliveryProbe, next}
      assert {:ok, ^updated} = api.chunk(updated, [[] | ""])
      assert {:error, :closed} = api.chunk(updated, "end")
      assert_received {^ref, :chunk, "end"}
      refute_received {^ref, :chunk, _}
    end
  end

  test "chunk errors keep opaque terms and malformed replies fail after one write" do
    base = conn(:get, "/")
    data = [<<255>>, 0 | "tail"]
    reason = {:blocked, self(), make_ref(), <<255>>}

    for api <- [Plug.Conn, Temper.Plug.Conn],
        reply <- [{:error, reason}, :closed, {:ok, :missing}, {:error, reason, :extra}, nil] do
      ref = make_ref()
      input = %{base | state: :chunked, adapter: {DeliveryProbe, {ref, reply}}}

      if reply == {:error, reason} do
        assert api.chunk(input, data) === reply
      else
        error = assert_raise CaseClauseError, fn -> api.chunk(input, data) end
        assert error.term === reply
      end

      assert_received {^ref, :chunk, ^data}
      refute_received {^ref, :chunk, _}
      refute_received {:plug_conn, :sent}
    end
  end

  test "ordinary delivery keeps original adapter and owner and returns the adapter payload" do
    ref = make_ref()

    change = fn c ->
      %{
        c
        | status: 201,
          resp_headers: [{"x", "changed"}],
          resp_body: ["changed"],
          owner: nil,
          adapter: {DeliveryProbe, :fail}
      }
    end

    input =
      conn(:get, "/") |> Plug.Conn.resp(200, "initial") |> Plug.Conn.register_before_send(change)

    input = %{input | adapter: {DeliveryProbe, ref}}

    run = fn module ->
      sent = module.send_resp(input)
      assert_received first
      assert {^ref, 201, [{"x", "changed"}], ["changed"]} = first
      assert_received {:plug_conn, :sent}
      assert sent.adapter == {DeliveryProbe, {:next, ref}}
      assert sent.resp_body == :delivered
      assert sent.state == :sent
      assert_raise Plug.Conn.AlreadySentError, fn -> module.send_resp(sent) end
      refute_received {:plug_conn, :sent}
      refute_received {^ref, _, _, _}
      sent
    end

    assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
  end

  test "a failed callback prevents adapter dispatch and owner notification in every mode" do
    for module <- [Plug.Conn, Temper.Plug.Conn],
        {operation, args, expected} <- [
          {:send_resp, [200, "body"], :set},
          {:send_chunked, [200], :set_chunked},
          {:send_file, [200, "unused"], :set_file}
        ] do
      ref = make_ref()
      input = %{conn(:get, "/") | adapter: {DeliveryProbe, ref}}

      pending =
        Plug.Conn.register_before_send(input, fn ready ->
          assert ready.state == expected
          raise "stop before delivery"
        end)

      assert_raise RuntimeError, "stop before delivery", fn ->
        apply(module, operation, [pending | args])
      end

      refute_received {^ref, _, _, _}
      refute_received {^ref, :file, _, _, _, _, _}
      refute_received {:plug_conn, :sent}
    end
  end

  test "a thrown hook keeps earlier effects and permits retry on the original connection" do
    for module <- [Plug.Conn, Temper.Plug.Conn], failure <- [:temper_bubble, :host_failure] do
      ref = make_ref()
      input = %{conn(:get, "/") | adapter: {DeliveryProbe, ref}}

      pending =
        input
        |> module.register_before_send(fn ready ->
          send(self(), {ref, :last})
          ready
        end)
        |> module.register_before_send(fn ready ->
          send(self(), {ref, :validate, ready.status})
          if ready.status == 500, do: throw(failure)
          ready
        end)
        |> module.register_before_send(fn ready ->
          send(self(), {ref, :prepare})
          module.put_resp_header(ready, "x-attempt", Integer.to_string(ready.status))
        end)

      # Selective receive would silently accept reordered or repeated effects.
      effects = fn ->
        {:messages, messages} = Process.info(self(), :messages)
        Enum.filter(messages, fn
          {:plug_conn, :sent} -> true
          event when elem(event, 0) == ref -> true
          _ -> false
        end)
      end

      assert catch_throw(module.send_resp(pending, 500, "failed")) == failure
      assert effects.() == [{ref, :prepare}, {ref, :validate, 500}]

      assert %{state: :sent} = module.send_resp(pending, 201, "retry")

      assert [
               {^ref, :prepare},
               {^ref, :validate, 500},
               {^ref, :prepare},
               {^ref, :validate, 201},
               {^ref, :last},
               {^ref, 201, headers, "retry"},
               {:plug_conn, :sent}
             ] = effects.()

      assert Enum.filter(headers, &(elem(&1, 0) == "x-attempt")) == [{"x-attempt", "201"}]
      assert_received {:plug_conn, :sent}
    end
  end

  test "failed delivery and invalid states never notify the owner" do
    base =
      Plug.Conn.register_before_send(conn(:get, "/"), fn conn ->
        send(self(), :delivery_callback)
        conn
      end)

    for module <- [Plug.Conn, Temper.Plug.Conn] do
      assert_raise ArgumentError, "cannot send a response that was not set", fn ->
        module.send_resp(base)
      end

      for state <- [:set_file, :set_chunked, :file, :chunked, :sent, :upgraded, :unknown] do
        assert_raise Plug.Conn.AlreadySentError, fn ->
          module.send_resp(%{base | state: state})
        end
      end

      refute_received :delivery_callback

      assert_raise MatchError, fn ->
        module.send_resp(%{base | state: :set, adapter: {DeliveryProbe, :fail}})
      end

      assert_received :delivery_callback
      refute_received :delivery_callback
      refute_received {:plug_conn, :sent}
    end
  end

  test "session commit deletes before renewal and stops on storage failure" do
    sid = make_ref()
    remove = fn id -> send(self(), {:removed, id}) end
    expire = fn -> send(self(), :expired) end
    save = fn id -> send(self(), {:saved, id}) end

    commit = fn write, drop, renew, delete ->
      Temper.Middleware.commit_session(
        :original, sid, nil, true, write, drop, renew, delete, expire, save
      )
    end

    assert commit.(false, false, false, remove) == :original
    refute_received {:removed, _}
    refute_received {:saved, _}
    assert commit.(true, false, false, remove) == {:saved, sid}
    assert_received {:saved, ^sid}
    assert commit.(false, false, true, remove) == {:saved, nil}
    assert_received first
    assert first == {:removed, sid}
    assert_received {:saved, nil}
    refute_received :expired

    assert_raise RuntimeError, "storage failure", fn ->
      commit.(false, false, true, fn ^sid -> raise "storage failure" end)
    end

    refute_received {:saved, _}
    refute_received :expired
  end

  @dispatchers [Plug.Parsers, Temper.Plug.Parsers]

  test "short parser names and explicit modules preserve order and local options" do
    for api <- @dispatchers do
      {entries, [], 1_000_000, true} =
        api.init(
          parsers: [
            :jSoN, Plug.Parsers.JSON, :mUlTiPaRt, Plug.Parsers.MULTIPART,
            :UrlEncoded, Plug.Parsers.URLENCODED, {:CuStOm, step: :short},
            {ParserProbe, step: :explicit}
          ],
          json_decoder: JSON
        )

      assert [
        {json, json_opts}, {json, json_opts}, {multipart, multi_opts}, {multipart, multi_opts},
        {form, form_opts}, {form, form_opts}, {Plug.Parsers.CUSTOM, :short}, {ParserProbe, :explicit}
      ] = entries
      assert json == Module.concat(api, JSON)
      assert multipart == Module.concat(api, "MULTIPART")
      assert form == Module.concat(api, "URLENCODED")
      assert_received {:init, [json_decoder: JSON, step: :explicit]}
    end
  end

  test "parser configuration and fallthrough preserve options, media parameters and state" do
    base =
      conn(:patch, "/?body=q&existing=q&query=q")
      |> Plug.Conn.put_req_header("content-type", "Text/Plain; charset=UTF-8")

    input = %{base | params: %{"existing" => 1, "body" => 1}, path_params: %{"path" => 3}}

    for api <- @dispatchers do
      opts =
        api.init(
          parsers: [ParserProbe, {ParserProbe, step: :ok}, {ParserProbe, step: :unexpected}],
          pass: [],
          query_string_length: 100,
          step: :next,
          validate_utf8: false
        )

      assert_received {:init, [step: :next, validate_utf8: false]}
      assert_received {:init, [validate_utf8: false, step: :ok]}
      assert_received {:init, [validate_utf8: false, step: :unexpected]}
      output = api.call(input, opts)
      assert output.assigns == %{passed: true, parsed: true}
      assert output.params == %{"existing" => 1, "body" => 2, "path" => 3, "query" => "q"}
      assert output.body_params == %{"body" => 2, "path" => 2}
      assert_received {:parse, :next, "text", "plain", %{"charset" => "UTF-8"}, %{}}
      assert_received {:parse, :ok, "text", "plain", %{"charset" => "UTF-8"}, %{passed: true}}
      refute_received {:parse, _, _, _, _, _}
    end
  end

  test "pass preserves unfetched bodies, even after a parser changes the connection" do
    for api <- @dispatchers,
        {raw, pass} <- [
          {"text/plain", ["text/*"]},
          {"invalid", ["invalid/"]},
          {"invalid", ["*/*"]}
        ] do
      input = conn(:delete, "/?a=b") |> Plug.Conn.put_req_header("content-type", raw)
      output = api.call(input, api.init(parsers: [{ParserProbe, step: :next}], pass: pass))
      assert output.body_params === input.body_params
      assert output.assigns == %{passed: true}
      assert output.params == %{"a" => "b"}

      assert_raise Plug.Parsers.UnsupportedMediaTypeError, fn ->
        api.call(input, api.init(parsers: [], pass: ["*/*", "image/png"]))
      end
    end
  end

  test "query failures, cached bodies and parser errors stop dispatch" do
    input = conn(:post, "/?a=b") |> Plug.Conn.put_req_header("content-type", "text/plain")

    for api <- @dispatchers do
      assert_raise ArgumentError, fn -> api.init([]) end
      opts = api.init(parsers: [{ParserProbe, step: :unexpected}], query_string_length: 2)
      assert_raise Plug.Conn.InvalidQueryError, fn -> api.call(input, opts) end
      cached = Plug.Conn.fetch_query_params(input)
      assert api.call(%{cached | method: "GET"}, opts).body_params == %{}
      assert api.call(%{cached | body_params: %{"a" => 1}}, opts).params == %{"a" => 1}

      for {step, exception} <- [
            large: Plug.Parsers.RequestTooLargeError,
            invalid: CaseClauseError
          ] do
        opts = api.init(parsers: [{ParserProbe, step: step}, {ParserProbe, step: :unexpected}])
        assert_raise exception, fn -> api.call(input, opts) end
      end
    end
  end

  @json_apis [Plug.Parsers.JSON, Temper.Plug.Parsers.JSON]

  test "JSON dispatch handles real objects, nulls, structured suffixes and query precedence" do
    for type <- [
          "application/json",
          "application/vnd.api+json; charset=UTF-8",
          "application/a+json+json"
        ],
        body <- [
          ~s({"k":2,"a":[null,false,1.5,"π"]}),
          "[true,null]",
          "null",
          "false",
          "17",
          "\"\"",
          ""
        ],
        nest <- [true, false] do
      input = conn(:post, "/?k=1&keep=3", body) |> Plug.Conn.put_req_header("content-type", type)
      opts = [parsers: [:urlencoded, :multipart, :json], json_decoder: JSON, nest_all_json: nest]
      reference = Plug.Parsers.call(input, Plug.Parsers.init(opts))
      assert Temper.Plug.Parsers.call(input, Temper.Plug.Parsers.init(opts)) === reference
    end
  end

  def decode_probe(body, ref, value) do
    send(self(), {ref, :decoded, body})
    value
  end

  test "JSON readers and decoders receive options once and preserve arbitrary values" do
    input = conn(:post, "/")
    next = Plug.Conn.assign(input, :updated, true)

    for api <- @json_apis,
        value <- [nil, false, make_ref(), {:opaque, self()}, %{k: [1]}, %URI{}],
        nest <- [true, false, :other] do
      ref = make_ref()
      reader = {FormReader, :read, [ref, fn ^input -> {:ok, "raw", next} end]}
      decoder = {__MODULE__, :decode_probe, [ref, value]}
      opts = [nest_all_json: nest, read_timeout: 14]
      config = api.init([body_reader: reader, json_decoder: decoder] ++ opts)
      expected = if is_map(value) and nest === false, do: value, else: %{"_json" => value}
      assert {:ok, ^expected, ^next} = api.parse(input, "application", "+json", %{}, config)
      assert_received {^ref, ^input, ^opts}
      assert_received {^ref, :decoded, "raw"}
      refute_received {^ref, _, _}
    end
  end

  test "JSON fallthrough, empty bodies and read errors bypass the decoder" do
    input = conn(:post, "/")

    for api <- @json_apis do
      ref = make_ref()
      decoder = {__MODULE__, :decode_probe, [ref, :unexpected]}
      reader = {FormReader, :read, [ref, fn _ -> raise "unexpected read" end]}
      config = api.init(json_decoder: decoder, body_reader: reader)

      for {type, subtype} <- [
            {"text", "json"},
            {"application", "json+xml"},
            {"application", "vnd.json"},
            {"application", "JSON"}
          ] do
        assert {:next, ^input} = api.parse(input, type, subtype, %{}, config)
      end

      refute_received {^ref, _, _}

      for {reply, expected} <- [
            {{:ok, "", input}, {:ok, %{}, input}},
            {{:more, "partial", input}, {:error, :too_large, input}},
            {{:error, :timeout}, Plug.TimeoutError},
            {{:error, :closed}, Plug.BadRequestError}
          ] do
        config =
          api.init(
            json_decoder: decoder,
            body_reader: {FormReader, :read, [ref, fn _ -> reply end]}
          )

        parse = fn -> api.parse(input, "application", "json", %{}, config) end

        if is_atom(expected),
          do: assert_raise(expected, parse),
          else: assert(parse.() === expected)

        assert_received {^ref, ^input, []}
        refute_received {^ref, _, _}
      end
    end
  end

  test "invalid JSON configuration and syntax match Plug errors" do
    for decoder <- [
          nil,
          [],
          "decoder",
          {String, :upcase, 42},
          {JSON, :decode!, [1, 2, 3, 4]},
          MissingDecoder
        ] do
      ref = assert_raise ArgumentError, fn -> Plug.Parsers.JSON.init(json_decoder: decoder) end

      assert_raise ArgumentError, ref.message, fn ->
        Temper.Plug.Parsers.JSON.init(json_decoder: decoder)
      end
    end

    for body <- ["{", "true false", <<255>>] do
      input = conn(:post, "/", body)

      parse = fn api ->
        api.parse(input, "application", "json", %{}, api.init(json_decoder: JSON))
      end

      ref = assert_raise Plug.Parsers.ParseError, fn -> parse.(Plug.Parsers.JSON) end

      assert_raise Plug.Parsers.ParseError, Exception.message(ref), fn ->
        parse.(Temper.Plug.Parsers.JSON)
      end
    end
  end

  @form_parsers [Plug.Parsers.URLENCODED, Temper.Plug.Parsers.URLENCODED]

  test "URL-encoded parser forwards options once and uses the returned connection" do
    input = conn(:post, "/")
    ref = make_ref()
    updated = Plug.Conn.assign(input, :read, ref)

    for api <- @form_parsers,
        {reply, expected} <- [
          {{:ok, "a=hello+world&x[]=1&x[]=2", updated},
           {:ok, %{"a" => "hello world", "x" => ["1", "2"]}, updated}},
          {{:ok, "", updated}, {:ok, %{}, updated}},
          {{:more, <<255>>, updated}, {:error, :too_large, updated}}
        ] do
      reader = {FormReader, :read, [ref, fn ^input -> reply end]}
      opts = [body_reader: reader, read_length: 7, length: 21, length: 8, read_timeout: 18]
      config = api.init(opts)
      assert config == Plug.Parsers.URLENCODED.init(opts)
      assert api.parse(input, "application", "x-www-form-urlencoded", %{}, config) === expected
      assert_received {^ref, ^input, [read_length: 7, length: 21, length: 8, read_timeout: 18]}
      refute_received {^ref, _, _}
    end
  end

  test "URL-encoded parser propagates reader exceptions and maps error tuples" do
    input = conn(:post, "/")

    for api <- @form_parsers do
      parse = fn callback ->
        config = api.init(body_reader: {FormReader, :read, [make_ref(), callback]})
        api.parse(input, "application", "x-www-form-urlencoded", %{}, config)
      end

      assert_raise Plug.TimeoutError, fn -> parse.(fn _ -> {:error, :timeout} end) end
      assert_raise Plug.BadRequestError, fn -> parse.(fn _ -> {:error, :closed} end) end

      assert_raise ArgumentError, "reader error", fn ->
        parse.(fn _ -> raise ArgumentError, "reader error" end)
      end

      error = assert_raise CaseClauseError, fn -> parse.(fn _ -> :unknown end) end
      assert error.term == :unknown
    end
  end

  test "URL-encoded fallthrough preserves the input without touching its body" do
    input = conn(:post, "/", "untouched")

    for api <- @form_parsers,
        {type, subtype} <- [
          {"application", "json"},
          {"text", "x-www-form-urlencoded"},
          {"APPLICATION", "x-www-form-urlencoded"},
          {nil, nil}
        ] do
      reader = {FormReader, :read, [make_ref(), fn _ -> flunk("consumed") end]}
      assert {:next, ^input} = api.parse(input, type, subtype, %{}, api.init(body_reader: reader))
    end
  end

  test "default form reader uses the full adapter payload and validation policy" do
    for {api, connection} <- [
          {Plug.Parsers.URLENCODED, Plug.Conn},
          {Temper.Plug.Parsers.URLENCODED, Temper.Plug.Conn}
        ] do
      assert {{^connection, :read_body, []}, [length: 1_000_000]} = api.init([])
      ref = make_ref()
      input = %{conn(:post, "/") | adapter: {BodyProbe, {ref, {:ok, "a=%FF", :consumed}}}}

      assert {:ok, %{"a" => <<255>>}, updated} =
               api.parse(
                 input,
                 "application",
                 "x-www-form-urlencoded",
                 %{},
                 api.init(validate_utf8: false)
               )

      assert updated.adapter == {BodyProbe, :consumed}
      assert_received {^ref, [length: 1_000_000, validate_utf8: false]}
      refute_received {^ref, _}
    end
  end

  test "query encoding matches form escaping for every byte in keys and values" do
    for byte <- 0..255 do
      pairs = [{<<byte>>, <<byte, 32, ?+, ?%, ?&, ?=>>}]
      assert Temper.Plug.Conn.Query.encode(pairs) === Plug.Conn.Query.encode(pairs)
    end
  end

  test "query encoding keeps first keyword entries, empty nesting and map enumeration order" do
    for values <- [
          [{"", "empty"}, {"a[b]", 1}, {:a, "first"}, {"a", "also"}, {:a, "ignored"}],
          [x: [], x: "ignored", y: nil],
          [x: [a: []], y: [[], [1, 2], []], z: %{skip: %{}}],
          [x: [[[]], [%{a: [nil, false]}]], z: %{"π" => "a b"}],
          %{false => true, 2 => [1, 2], "other" => %{a: "π"}},
          Map.new(1..128, fn n -> {n, [n, n + 1]} end),
          [nil, false, 0, URI.encode("a b")],
          [],
          %{},
          nil,
          URI.parse("https://example.com/a?b=c")
        ] do
      assert Temper.Plug.Conn.Query.encode(values) === Plug.Conn.Query.encode(values)
    end
  end

  test "query map callbacks follow Plug enumeration across the small-map boundary" do
    for size <- [31, 32, 33, 64, 128, 1024] do
      input = Map.new(1..size, fn n -> {n, n} end)

      calls =
        for api <- [Plug.Conn.Query, Temper.Plug.Conn.Query] do
          ref = make_ref()

          api.encode(input, fn value ->
            send(self(), {ref, value})
            "ok"
          end)

          order =
            for _ <- 1..size do
              assert_received {^ref, value}
              value
            end

          refute_received {^ref, _}
          order
        end

      assert [same, same] = calls
    end
  end

  test "query callback visits scalar values once in order and skips nil, keys and duplicates" do
    uri = URI.parse("/π?a=b")
    input = [a: [1, false, nil], b: [x: uri, x: 7], a: 8, c: %{}, d: "last"]

    for api <- [Plug.Conn.Query, Temper.Plug.Conn.Query] do
      ref = make_ref()

      encoder = fn value ->
        send(self(), {ref, value})
        "a b+&"
      end

      assert api.encode(input, encoder) ==
               "a[]=a+b%2B%26&a[]=a+b%2B%26&a[]=&b[x]=a+b%2B%26&d=a+b%2B%26"

      for expected <- [1, false, uri, "last"] do
        assert_received {^ref, actual}
        assert actual === expected
      end

      refute_received {^ref, _}
    end
  end

  test "query encoding stops on invalid map entries and propagates callback failures" do
    for invalid <- [%{}, %{a: 1, b: 2}, URI.parse("/")] do
      errors =
        for api <- [Plug.Conn.Query, Temper.Plug.Conn.Query] do
          ref = make_ref()

          error =
            assert_raise ArgumentError, fn ->
              api.encode([a: [1, invalid, 3]], fn n ->
                send(self(), {ref, n})
                "ok"
              end)
            end

          assert_received {^ref, 1}
          refute_received {^ref, _}
          error.message
        end

      assert [same, same] = errors
    end

    for api <- [Plug.Conn.Query, Temper.Plug.Conn.Query] do
      assert_raise RuntimeError, "stopped", fn ->
        api.encode([x: [1, 2]], fn
          1 -> raise "stopped"
          _ -> flunk("continued encoding")
        end)
      end
    end
  end

  test "generated query encoding round trips through a connection pipeline" do
    params = %{"user" => %{"name" => "π & +", "tags" => ["a=b", "🐙"]}}
    encoded = Temper.Plug.Conn.Query.encode(params)
    assert encoded === Plug.Conn.Query.encode(params)
    input = conn(:get, "/search?" <> encoded)

    output =
      Temper.Plug.run(input, [
        &Temper.Plug.Conn.fetch_query_params/1,
        fn c -> Temper.Plug.Conn.send_resp(c, 200, Temper.Plug.Conn.Query.encode(c.params)) end
      ])

    assert output.query_params === params
    assert {200, _, ^encoded} = sent_resp(output)
  end

  test "legacy decode_pair handles malformed binary paths and arbitrary accumulators" do
    keys =
      for a <- ["", "x", "[", "]", "[]", "π", <<255>>],
          b <- ["", "x", "[", "]", "[]", "][", "[y]", <<128>>],
          c <- ["", "]", "[]", "[z]", "[][]", "[a][][b]"],
          uniq: true,
          do: a <> b <> c

    accumulators = [
      %{}, %{"x" => nil}, %{"x" => []}, %{"x" => %{"y" => false}},
      %{"x" => :none}, %{"x" => [:x]}, :none, [], [:a], nil, false
    ]

    for key <- keys, acc <- accumulators, value <- [nil, 1, :none, <<0, 128>>, false] do
      args = [{key, value}, acc]
      assert apply(Temper.Plug.Conn.Query, :decode_pair, args) ===
               apply(Plug.Conn.Query, :decode_pair, args), inspect(args)
    end
  end

  test "legacy pairs preserve first assignment and prepend nested list entries" do
    keys = ["x", "x[]", "x[a]", "x[a][]", "x[][a]", "x[][]", "x[b]", "x[a][b]"]

    for a <- keys, b <- keys, c <- keys do
      pairs = [{a, 1}, {b, nil}, {c, self()}]

      Enum.reduce(pairs, %{}, fn pair, acc ->
        expected = apply(Plug.Conn.Query, :decode_pair, [pair, acc])
        assert apply(Temper.Plug.Conn.Query, :decode_pair, [pair, acc]) === expected,
               inspect({pairs, pair, acc})
        expected
      end)
    end
  end

  test "the two streaming decoders can alternate and finish each other's pending fields" do
    pairs = [
      {"x[y][]", 1},
      {"x[y][]", false},
      {"x[z]", nil},
      {"π[🐙][a]", self()},
      {"π[🐙][b]", <<255>>},
      {"a[][]", "nested"},
      {"a[][]", "second"},
      {"plain", :override},
      {"", "empty"},
      {"[a]", "literal"}
    ]

    reference = Plug.Conn.Query
    generated = Temper.Plug.Conn.Query
    ref_state = reference.decode_init()
    assert generated.decode_init() === ref_state

    state =
      Enum.reduce(pairs, ref_state, fn pair, current ->
        expected = reference.decode_each(pair, current)
        actual = generated.decode_each(pair, current)
        assert actual === expected
        assert generated.decode_done(expected) === reference.decode_done(actual)
        actual
      end)

    for initial <- [
          %{},
          [{"x", :first}, {"x", :last}],
          %{"plain" => false, "extra" => make_ref()}
        ] do
      assert generated.decode_done(state, initial) === reference.decode_done(state, initial)
    end
  end

  test "decoder handoffs can resume at every boundary without mutating a saved prefix" do
    keys = ["x", "x[]", "x[y]", "x[y][]", "x[][y]", "x[][]", "x[z]", "x[y][π]"]
    plug = Plug.Conn.Query
    generated = Temper.Plug.Conn.Query
    seed = %{"keep" => make_ref()}
    fold = fn mod, entries, state -> Enum.reduce(entries, state, &mod.decode_each/2) end

    for a <- keys, b <- keys, c <- keys do
      entries = [{a, false}, {b, nil}, {c, <<0, 255>>}]
      expected = fold.(plug, entries, plug.decode_init())

      for index <- 0..3, {first, second} <- [{plug, generated}, {generated, plug}] do
        {head, tail} = Enum.split(entries, index)
        saved = fold.(first, head, first.decode_init())
        snapshot = plug.decode_done(saved)
        resumed = fold.(second, tail, saved)
        assert resumed === expected, inspect({entries, index, first})
        assert first.decode_done(resumed, seed) === plug.decode_done(expected, seed)

        # A second consumer can branch from the same prefix independently.
        pair = {"x[y][]", seed}
        branch = second.decode_each(pair, saved)
        assert first.decode_done(branch) === plug.decode_done(plug.decode_each(pair, saved))
        assert second.decode_done(saved) === snapshot
      end
    end
  end

  test "mixed scalar, map and list entries agree across all three-field orders" do
    keys = ["x", "x[]", "x[a]", "x[a][]", "x[][a]", "x[][]", "x[b]", "x[a][b]"]

    for a <- keys, b <- keys, c <- keys do
      query = "#{a}=1&#{b}=2&#{c}=3"
      assert Temper.Plug.Conn.Query.decode(query) === Plug.Conn.Query.decode(query), query
    end
  end

  test "bracket parsing preserves malformed names, encoded delimiters and binary keys" do
    for key <- [
          "",
          "[a]",
          "a[",
          "]",
          "a[b]z",
          "a[[b]",
          "a]b[c]",
          "a[]x[]",
          "a[b]c][d]",
          "a[π][🐙][]",
          <<"a[", 255, "][", 139, "]">>,
          "a" <> String.duplicate("[b]", 128)
        ] do
      raw = URI.encode_www_form(key) <> "=v"

      assert Temper.Plug.Conn.Query.decode(raw, [], ArgumentError, false) ===
               Plug.Conn.Query.decode(raw, [], ArgumentError, false)
    end
  end

  test "query decoding preserves escaped separators, duplicate fields and arbitrary bytes" do
    for input <- [
          "",
          "&",
          "&&=&&",
          "a=1&a=2",
          "a=b=c&bare&=v",
          "a%26b=c%3Dd&+a=π+π",
          "q[]=x&q[]=y&nested[a][b]=3",
          "a=b&a[c]=d&a[]=e",
          "empty=&π=🐙"
        ],
        initial <- [%{}, [{"a", "initial"}, {"x", false}]] do
      assert Temper.Plug.Conn.Query.decode(input, initial) ===
               Plug.Conn.Query.decode(input, initial)
    end

    for byte <- 0..255 do
      raw = <<byte, ?=, byte, ?&, ?x, ?=, byte>>

      assert Temper.Plug.Conn.Query.decode(raw, %{}, ArgumentError, false) ===
               Plug.Conn.Query.decode(raw, %{}, ArgumentError, false)
    end
  end

  test "query validation reports the first malformed byte after an intact multibyte prefix" do
    for invalid <- [
          <<0x80>>,
          <<0xC0, 0xAF>>,
          <<0xE2, 0x82>>,
          <<0xED, 0xA0, 0x80>>,
          <<0xF4, 0x90, 0x80, 0x80>>,
          <<0xF0, 0x9F, 0x41, 0x80>>,
          <<0xFF>>
        ],
        field = URI.encode_www_form("π🐙" <> invalid <> <<0xFE>>),
        raw <- [field <> "=x", "x=" <> field] do
      reference = assert_raise Plug.Conn.InvalidQueryError, fn -> Plug.Conn.Query.decode(raw) end

      assert_raise Plug.Conn.InvalidQueryError, reference.message, fn ->
        Temper.Plug.Conn.Query.decode(raw)
      end
    end
  end

  defp validation_result(api, bytes, exception, context) do
    api.validate_utf8!(bytes, exception, context)
  rescue
    error -> {error.__struct__, Exception.message(error)}
  end

  test "UTF-8 validation agrees for every two-byte input following a valid prefix" do
    for a <- 0..255, b <- 0..255 do
      bytes = <<"π🐙", a, b>>

      assert validation_result(Temper.Plug.Conn.Utils, bytes, ArgumentError, "query") ===
               validation_result(Plug.Conn.Utils, bytes, ArgumentError, "query"),
             inspect(bytes)
    end
  end

  test "UTF-8 failures report the first invalid lead byte and caller context" do
    for suffix <- [
          <<0xE2, 0x82>>,
          <<0xE0, 0x80, 0x80>>,
          <<0xED, 0xA0, 0x80>>,
          <<0xF0, 0x9F, 0x90>>,
          <<0xF4, 0x90, 0x80, 0x80>>,
          <<0xF5, 0x80, 0x80, 0x80>>,
          <<0xC2, 0x20, 0xFF>>
        ],
        exception <- [Plug.Parsers.BadEncodingError, Temper.Plug.Parsers.BadEncodingError, RuntimeError, Plug.Conn.InvalidQueryError, Temper.Plug.Conn.InvalidQueryError],
        context <- ["multipart body", "field π", <<255>>, :query] do
      bytes = "valid🐙" <> suffix

      reference =
        assert_raise exception, fn ->
          Plug.Conn.Utils.validate_utf8!(bytes, exception, context)
        end

      actual =
        assert_raise exception, fn ->
          Temper.Plug.Conn.Utils.validate_utf8!(bytes, exception, context)
        end

      assert actual === reference
    end
  end

  test "valid UTF-8 never evaluates the exception or formats the context" do
    for bytes <- [
          "",
          <<0, 127, 0x80::utf8, 0x7FF::utf8, 0x800::utf8, 0xD7FF::utf8, 0xE000::utf8,
            0x10FFFF::utf8>>,
          String.duplicate("🐙", 100_000)
        ],
        api <- [Temper.Plug.Conn.Utils, Plug.Conn.Utils] do
      assert api.validate_utf8!(bytes, nil, %{}) === :ok

      assert_raise FunctionClauseError, fn ->
        api.validate_utf8!(<<0::1>>, RuntimeError, "input")
      end
    end
  end

  test "query errors preserve validation options and key-before-value order" do
    for raw <- ["%FF=%FE", "good=%FF", <<"key=", 139>>, "ok=1&x=%C0%80"],
        {exception, validation, expected} <- [
          {ArgumentError, true, ArgumentError},
          {Plug.Conn.InvalidQueryError, true, Plug.Conn.InvalidQueryError},
          {Temper.Plug.Conn.InvalidQueryError, true, Temper.Plug.Conn.InvalidQueryError},
          {Plug.Conn.InvalidQueryError, Temper.Plug.Conn.InvalidQueryError, Temper.Plug.Conn.InvalidQueryError},
          {Plug.Conn.InvalidQueryError, RuntimeError, RuntimeError}
        ] do
      reference =
        assert_raise expected, fn -> Plug.Conn.Query.decode(raw, [], exception, validation) end

      actual =
        assert_raise expected, fn ->
          Temper.Plug.Conn.Query.decode(raw, [], exception, validation)
        end

      assert actual == reference
    end
  end

  test "query size counts bytes before decoding and accepts the exact limit" do
    for raw <- ["π=🐙", "x=%FF", "a=1&b=2", ""] do
      base = %{conn(:get, "/") | query_string: raw}
      size = byte_size(raw)

      for api <- [Plug.Conn, Temper.Plug.Conn] do
        error =
          assert_raise Plug.Conn.InvalidQueryError, fn ->
            api.fetch_query_params(base, length: size - 1, length: size)
          end

        assert error.plug_status == 414

        assert error.message ==
                 "maximum query string length is #{size - 1}, got a query with #{size} bytes"

        opts = [length: size, validate_utf8: false]
        assert api.fetch_query_params(base, opts) === Plug.Conn.fetch_query_params(base, opts)
      end
    end
  end

  test "query limits preserve host comparisons and reject before decoding" do
    for {raw, limit} <- [
          {"a=b", 2.5},
          {"a=b", 3.0},
          {"a=b", nil},
          {"a=b", :infinity},
          {"a=b", 10_000_000_000_000_000_000},
          {"", -10_000_000_000_000_000_000},
          {"x=%FF", 4},
          {"x=%FF", 5}
        ] do
      input = %{conn(:get, "/") | query_string: raw}

      fetch = fn api ->
        try do
          api.fetch_query_params(input, length: limit)
        rescue
          error in Plug.Conn.InvalidQueryError -> {error.plug_status, error.message}
        end
      end

      assert fetch.(Temper.Plug.Conn) === fetch.(Plug.Conn)
    end
  end

  test "query params preserve existing values and cached fetch ignores even invalid options" do
    for existing <- [
          %{},
          %{"x" => nil, "q" => false, "extra" => self()},
          %{"x" => %{"path" => 3}}
        ] do
      base = %{conn(:get, "/?x[a]=1&q[]=2") | params: existing}
      actual = Temper.Plug.Conn.fetch_query_params(base)
      assert actual === Plug.Conn.fetch_query_params(base)
      assert actual.params == Map.merge(actual.query_params, existing)
      cached = %{actual | query_string: <<255>>}
      assert Temper.Plug.Conn.fetch_query_params(cached, :invalid) === cached
      assert Plug.Conn.fetch_query_params(cached, :invalid) === cached
    end
  end

  test "a query pipeline keeps route parameters and sends the merged value" do
    for {runner, api} <- [{Plug, Plug.Conn}, {Temper.Plug, Temper.Plug.Conn}] do
      input = %{conn(:get, "/?id=query&suffix=%21") | params: %{"id" => "route"}}

      output =
        runner.run(input, [
          &api.fetch_query_params/1,
          fn c -> api.send_resp(c, 200, c.params["id"] <> c.params["suffix"]) end
        ])

      assert output.query_params["id"] == "query"
      assert {200, _, "route!"} = sent_resp(output)
    end
  end

  test "compatibility calls preserve upstream deprecation messages and arities" do
    for {name, arity} <- [async_assign: 3, await_assign: 2, await_assign: 3,
                           push: 2, push: 3, push!: 2, push!: 3] do
      key = {name, arity}
      expected = Map.fetch!(Map.new(Plug.Conn.__info__(:deprecated)), key)
      assert Map.fetch!(Map.new(Temper.Plug.Conn.__info__(:deprecated)), key) == expected
    end
  end

  test "async assigns keep their owner and replace only the requested value" do
    for api <- [Plug.Conn, Temper.Plug.Conn], timeout <- [[], [:infinity]] do
      input = %{conn(:get, "/") | assigns: %{old: 123, answer: :pending}}
      request = api.async_assign(input, :answer, fn -> {:done, self()} end)
      task = request.assigns.answer
      assert task.owner == self()
      assert request.assigns.old == 123
      assert input.assigns.answer == :pending
      foreign = Task.async(fn ->
        assert_raise ArgumentError, fn -> api.await_assign(request, :answer) end
      end)
      Task.await(foreign)
      result = apply(api, :await_assign, [request, :answer | timeout])
      assert result == %{input | assigns: %{old: 123, answer: {:done, task.pid}}}
      assert_raise KeyError, fn -> api.await_assign(input, :missing) end
      assert_raise FunctionClauseError, fn -> api.async_assign(input, "bad", fn -> :ok end) end
    end
  end

  test "await_assign respects a zero timeout on a blocked task" do
    for api <- [Plug.Conn, Temper.Plug.Conn] do
      request = api.async_assign(conn(:get, "/"), :pending, fn ->
        receive do
          :finish -> :ok
        end
      end)
      task = request.assigns.pending
      ref = Process.monitor(task.pid)
      try do
        assert {:timeout, {Task, :await, [^task, 0]}} = catch_exit(api.await_assign(request, :pending, 0))
      after
        send(task.pid, :finish)
      end
      assert_receive {:DOWN, ^ref, :process, _, :normal}, 1000
    end
  end

  test "push defaults MIME once and preserves explicit accept fields on the generated transport" do
    for api <- [Plug.Conn, Temper.Plug.Conn], name <- [:push, :push!],
        state <- [:unset, :set, :set_chunked, :set_file] do
      input = %{Temper.Plug.Test.conn(:get, "/") | state: state}
      assert apply(api, name, [input, "/style.css"]) === input
      headers = [{"accept", "first"}, {"accept", "second"}, {"x-raw", <<255>>}]
      assert apply(api, name, [input, "/image.png", headers]) === input
      assert apply(api, name, [input, "/app.js", [{"x", "1"}]]) === input
      assert Temper.Plug.Test.sent_pushes(input) == [
        {"/style.css", [{"accept", "text/css"}]},
        {"/image.png", headers},
        {"/app.js", [{"accept", MIME.from_path("/app.js")}, {"x", "1"}]}
      ]
      assert Temper.Plug.Test.sent_pushes(input) == []
    end
  end

  test "push ignores non-ok replies while push! reports the adapter" do
    for reply <- [{:error, :not_supported}, {:ok, :replacement}, :error, nil] do
      ref = make_ref()
      input = %{conn(:get, "/") | adapter: {PushProbe, {ref, fn -> reply end}}}
      errors = for api <- [Plug.Conn, Temper.Plug.Conn] do
        assert api.push(input, "/style.css") === input
        assert_received {^ref, "/style.css", [{"accept", "text/css"}]}
        error = assert_raise RuntimeError, fn -> api.push!(input, "/style.css") end
        assert_received {^ref, "/style.css", [{"accept", "text/css"}]}
        refute_received {^ref, _, _}
        error.message
      end
      assert [message, message] = errors
    end
  end

  test "push checks sent state before MIME lookup and propagates adapter failures" do
    for api <- [Plug.Conn, Temper.Plug.Conn], name <- [:push, :push!] do
      ref = make_ref()
      input = %{conn(:get, "/") | adapter: {PushProbe, {ref, fn -> raise "failed" end}}}
      for state <- [:sent, :chunked, :file, :upgraded] do
        assert_raise Plug.Conn.AlreadySentError, fn ->
          apply(api, name, [%{input | state: state}, nil, :invalid])
        end
      end
      refute_received {^ref, _, _}
      assert_raise RuntimeError, "failed", fn -> apply(api, name, [input, "/style.css"]) end
      assert_received {^ref, "/style.css", [{"accept", "text/css"}]}
      refute_received {^ref, _, _}
    end
  end

  test "inform forwards headers once and replaces only an explicitly returned payload" do
    for state <- [:unset, :set, :set_chunked, :set_file],
        name <- [:inform, :inform!],
        reply <- [:ok, {:ok, nil}, {:ok, false}, {:ok, make_ref()}] do
      ref = make_ref()
      headers = [{"link", <<255>>}, {"link", "second"}]
      input = %{conn(:get, "/") | state: state, adapter: {InformProbe, {ref, fn -> reply end}}}

      expected =
        case reply do
          :ok -> input
          {:ok, next} -> %{input | adapter: {InformProbe, next}}
        end

      for api <- [Plug.Conn, Temper.Plug.Conn] do
        assert apply(api, name, [input, :early_hints, headers]) === expected
        assert_received {^ref, 103, ^headers}
        refute_received {^ref, _, _}
        refute_received {:plug_conn, :sent}
      end
    end
  end

  test "inform and inform! differ only on unsupported adapters" do
    ref = make_ref()
    input = %{conn(:get, "/") | adapter: {InformProbe, {ref, fn -> {:error, :not_supported} end}}}

    errors =
      for api <- [Plug.Conn, Temper.Plug.Conn] do
        assert api.inform(input, 100) === input
        assert_received {^ref, 100, []}
        error = assert_raise RuntimeError, fn -> api.inform!(input, 199) end
        assert_received {^ref, 199, []}
        refute_received {^ref, _, _}
        error.message
      end

    assert [message, message] = errors
  end

  test "inform validates status before rejecting an already sent response" do
    for api <- [Plug.Conn, Temper.Plug.Conn],
        name <- [:inform, :inform!],
        state <- [:sent, :file, :chunked, :upgraded] do
      input = %{
        conn(:get, "/")
        | state: state,
          adapter: {InformProbe, {make_ref(), fn -> flunk("dispatched") end}}
      }

      for {status, code} <- [{:ok, 200}, {999, 999}] do
        assert_raise ArgumentError,
                     "inform expects a status code between 100 and 199, got: #{code}",
                     fn ->
                       apply(api, name, [input, status])
                     end
      end

      assert_raise FunctionClauseError, fn -> apply(api, name, [input, 99]) end
      assert_raise Plug.Conn.AlreadySentError, fn -> apply(api, name, [input, 103]) end
    end
  end

  test "inform preserves unexpected replies and adapter exceptions" do
    for api <- [Plug.Conn, Temper.Plug.Conn], name <- [:inform, :inform!] do
      call = fn reply ->
        input = %{conn(:get, "/") | adapter: {InformProbe, {make_ref(), reply}}}
        apply(api, name, [input, 102, []])
      end

      error = assert_raise CaseClauseError, fn -> call.(fn -> {:error, :closed} end) end
      assert error.term == {:error, :closed}
      assert_raise RuntimeError, "offline", fn -> call.(fn -> raise "offline" end) end
    end
  end

  test "early hints leave a pipeline free to send a final response" do
    for {runner, api} <- [{Plug, Plug.Conn}, {Temper.Plug, Temper.Plug.Conn}] do
      steps = [
        fn input -> api.inform(input, :early_hints) end,
        fn input -> api.inform!(input, 102) end,
        fn input -> api.send_resp(input, 200, "done") end
      ]

      output = runner.run(conn(:get, "/"), steps)
      assert sent_informs(output) == [{103, []}, {102, []}]
      assert {200, _, "done"} = sent_resp(output)
      assert_received {:plug_conn, :sent}
      refute_received {:plug_conn, :sent}
    end
  end

  test "upgrade replaces the payload exactly once from every unsent state" do
    for state <- [:unset, :set, :set_file, :set_chunked],
        next <- [nil, false, make_ref(), <<255>>] do
      ref = make_ref()
      args = [token: ref, token: self()]
      base = conn(:get, "/") |> Plug.Conn.assign(:preserved, ref)
      input = %{base | state: state, adapter: {UpgradeProbe, {ref, fn -> {:ok, next} end}}}

      for api <- [Plug.Conn, Temper.Plug.Conn] do
        output = api.upgrade_adapter(input, :custom, args)
        assert output === %{input | adapter: {UpgradeProbe, next}, state: :upgraded}
        assert_received {^ref, :custom, ^args}
        refute_received {^ref, _, _}
        refute_received {:plug_conn, :sent}
        assert_raise Plug.Conn.AlreadySentError, fn -> api.send_resp(output, 200, "late") end
      end
    end
  end

  test "only the exact unsupported reply becomes an upgrade argument error" do
    for api <- [Plug.Conn, Temper.Plug.Conn],
        reply <- [{:error, {:not_supported, make_ref()}}, {:ok, :extra, nil}, :not_supported] do
      ref = make_ref()
      initial = %{conn(:get, "/") | adapter: {UpgradeProbe, {ref, fn -> reply end}}}

      error = assert_raise CaseClauseError, fn -> api.upgrade_adapter(initial, :custom, []) end
      assert error.term === reply
      assert_received {^ref, :custom, []}
      refute_received {^ref, _, _}
      refute_received {:plug_conn, :sent}
    end
  end

  test "upgrade rejects completed responses before dispatch" do
    for api <- [Plug.Conn, Temper.Plug.Conn],
        state <- [:upgraded, :file, :chunked, :sent, :unknown] do
      input = %{
        conn(:get, "/")
        | state: state,
          adapter: {UpgradeProbe, {make_ref(), fn -> flunk("dispatched") end}}
      }

      assert_raise Plug.Conn.AlreadySentError, fn -> api.upgrade_adapter(input, :custom, []) end
    end
  end

  test "upgrade distinguishes unsupported protocols, unexpected replies and adapter failures" do
    for api <- [Plug.Conn, Temper.Plug.Conn] do
      call = fn reply ->
        input = %{conn(:get, "/") | adapter: {UpgradeProbe, {make_ref(), reply}}}
        api.upgrade_adapter(input, :custom, [])
      end

      assert_raise ArgumentError, "upgrade to custom not supported by UpgradeProbe", fn ->
        call.(fn -> {:error, :not_supported} end)
      end

      error = assert_raise CaseClauseError, fn -> call.(fn -> {:error, :closed} end) end
      assert error.term == {:error, :closed}
      assert_raise RuntimeError, "offline", fn -> call.(fn -> raise "offline" end) end
    end
  end

  test "a pipeline can halt after an upgrade without sending a response" do
    for {runner, api} <- [{Plug, Plug.Conn}, {Temper.Plug, Temper.Plug.Conn}] do
      steps = [
        fn input -> input |> api.upgrade_adapter(:supported, key: 42) |> api.halt() end,
        fn _ -> flunk("ran after halt") end
      ]

      output = runner.run(conn(:get, "/"), steps)
      assert output.state == :upgraded and output.halted
      assert sent_upgrades(output) == [{:supported, [key: 42]}]
      refute_received {:plug_conn, :sent}
    end
  end

  test "metadata calls forward the exact payload once and propagate opaque results" do
    for name <- [:get_peer_data, :get_sock_data, :get_ssl_data, :get_http_protocol],
        value <- [nil, false, :"HTTP/3", %{cert: <<255, 0>>, id: make_ref()}],
        api <- [Plug.Conn, Temper.Plug.Conn] do
      ref = make_ref()
      input = %{conn(:get, "/") | adapter: {MetadataProbe, {ref, fn -> value end}}, state: :sent}
      assert apply(api, name, [input]) === value
      assert_received {^ref, ^name}
      refute_received {^ref, _}
    end
  end

  test "unsupported optional metadata has a different error from a missing required callback" do
    input = %{conn(:get, "/") | adapter: {BodyProbe, :ignored}}

    for api <- [Plug.Conn, Temper.Plug.Conn] do
      for name <- [:get_sock_data, :get_ssl_data] do
        assert_raise RuntimeError, "#{name} not supported by BodyProbe", fn ->
          apply(api, name, [input])
        end
      end

      for name <- [:get_peer_data, :get_http_protocol] do
        error = assert_raise UndefinedFunctionError, fn -> apply(api, name, [input]) end
        assert {error.module, error.function, error.arity} == {BodyProbe, name, 1}
      end
    end
  end

  test "an exported optional callback can fail inside the adapter" do
    for api <- [Plug.Conn, Temper.Plug.Conn] do
      payload = {make_ref(), fn -> raise ArgumentError, "SSL unavailable" end}
      input = %{conn(:get, "/") | adapter: {MetadataProbe, payload}}
      assert_raise ArgumentError, "SSL unavailable", fn -> api.get_ssl_data(input) end
    end
  end

  defp multipart_input(chunks) do
    input =
      conn(:post, "/")
      |> Plug.Conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")

    %{input | adapter: {PartProbe, {chunks, []}}}
  end

  @multipart_apis [Plug.Parsers.MULTIPART, Temper.Plug.Parsers.MULTIPART]

  defp parse_multipart(api, input, opts) do
    api.parse(input, "multipart", "form-data", %{}, api.init(opts))
  end

  defp wire_part(disposition, bytes) do
    "--xyz\r\nContent-Disposition: form-data; " <>
      disposition <>
      "\r\nContent-Type: application/octet-stream\r\n\r\n" <> bytes <> "\r\n"
  end

  test "multipart limits count total body bytes with strict final equality" do
    wire =
      wire_part("name=\"items[]\"", "abc") <> wire_part("name=\"items[]\"", "π") <> "--xyz--\r\n"

    for chunks <- [[wire], for(<<byte <- wire>>, do: <<byte>>)],
        limit <- [-1, 0, 1, 3, 4, 5, 6],
        chunk <- [1, 8] do
      opts = [length: limit, read_length: chunk, headers: [read_timeout: 4]]
      input = multipart_input(chunks)
      expected = parse_multipart(Plug.Parsers.MULTIPART, input, opts)
      actual = parse_multipart(Temper.Plug.Parsers.MULTIPART, input, opts)
      assert actual === expected

      if limit == 6 do
        assert {:ok, %{"items" => ["abc", "π"]}, _} = actual
      else
        assert {:error, :too_large, _} = actual
      end
    end
  end

  test "multipart files keep binary bytes, filename precedence and content type" do
    for {attrs, expected} <- [
          {"filename=\"plain;a\"; filename*=utf-8''ignored", "plain;a"},
          {"filename*=utf-8''%CF%80+test", "π+test"}
        ],
        api <- @multipart_apis do
      bytes = <<0, 255, 13, 128, 1, 2, 3, 4>>
      wire = wire_part("name=f; " <> attrs, bytes) <> "--xyz--\r\n"
      input = multipart_input(for <<byte <- wire>>, do: <<byte>>)

      assert {:ok,
              %{
                "f" =>
                  %Plug.Upload{filename: ^expected, content_type: "application/octet-stream"} =
                    upload
              },
              _} =
               parse_multipart(api, input, read_length: 2)

      assert File.read!(upload.path) === bytes
      assert {:error, :too_large, _} = parse_multipart(api, input, length: byte_size(bytes))
    end
  end

  def collect_parts(parts, conn, marker),
    do: {:ok, parts, Plug.Conn.assign(conn, :marker, marker)}

  test "multipart conversion retains unnamed fields, skips empty uploads and forwards extra arguments" do
    wire =
      wire_part("filename=ignored", "unnamed") <>
        wire_part("name=a; filename=\"\"", "skip") <>
        wire_part("name=b; filename*=UTF-8''ignored", "text") <> "--xyz--\r\n"

    input = multipart_input([wire])
    opts = [multipart_to_params: {__MODULE__, :collect_parts, [:seen]}]
    expected = parse_multipart(Plug.Parsers.MULTIPART, input, opts)
    assert {:ok, [{"b", _, "text"}, {nil, _, "unnamed"}], %{assigns: %{marker: :seen}}} = expected
    assert parse_multipart(Temper.Plug.Parsers.MULTIPART, input, opts) === expected
  end

  test "multipart errors distinguish filename encoding, invalid bodies and early termination" do
    for {wire, opts, type} <- [
          {wire_part("name=f; filename*=utf-8''%FF", "x") <> "--xyz--\r\n",
           [validate_utf8: false], Plug.Parsers.BadEncodingError},
          {wire_part("name=f", <<255>>) <> "--xyz--\r\n", [], Plug.Parsers.BadEncodingError},
          {wire_part("name=f", <<255>>) <> "--xyz--\r\n", [validate_utf8: ArgumentError],
           Plug.Parsers.ParseError},
          {"--xy", [], Plug.Parsers.ParseError},
          {wire_part("name=f; filename=test", "truncated"), [], Plug.Parsers.ParseError}
        ] do
      input = multipart_input([wire])
      ref = assert_raise type, fn -> parse_multipart(Plug.Parsers.MULTIPART, input, opts) end

      assert_raise type, Exception.message(ref), fn ->
        parse_multipart(Temper.Plug.Parsers.MULTIPART, input, opts)
      end
    end
  end

  test "multipart fallthrough leaves the adapter untouched and validates options at init" do
    input = multipart_input([:timeout])

    for api <- @multipart_apis do
      assert_raise RuntimeError,
                   ":length option for Plug.Parsers.MULTIPART must be an integer",
                   fn -> api.init(length: :bad) end

      assert {:next, ^input} = api.parse(input, "multipart", "alternative", %{}, api.init([]))
      assert {:next, ^input} = api.parse(input, "text", "mixed", %{}, api.init([]))
    end
  end

  defp part_read(input, operation, opts) do
    expected = apply(Plug.Conn, operation, [input, opts])
    actual = apply(Temper.Plug.Conn, operation, [input, opts])
    assert actual === expected
    actual
  end

  defp part_body(input, limit, acc \\ "") do
    case part_read(input, :read_part_body, length: limit, read_timeout: 13) do
      {:ok, bytes, next} ->
        {acc <> bytes, next}

      {:more, bytes, next} ->
        assert byte_size(bytes) > limit
        part_body(next, limit, acc <> bytes)
    end
  end

  @part_wire "--xyz\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nabcπ" <>
               <<0, 255>> <> "\r\n--xyz\r\nX-Test: second\r\n\r\ntwo\r\n--xyz--\r\n"

  test "multipart reads preserve the cursor at each possible adapter split" do
    for offset <- 1..(byte_size(@part_wire) - 1), limit <- [0, 3, 8192] do
      <<first::binary-size(offset), rest::binary>> = @part_wire
      input = multipart_input([first, rest])

      {:ok, [{"content-disposition", _}], conn} =
        part_read(input, :read_part_headers, read_length: 9)

      {body, conn} = part_body(conn, limit)
      assert body == <<"abcπ", 0, 255>>
      {:ok, [{"x-test", "second"}], conn} = part_read(conn, :read_part_headers, [])
      {"two", conn} = part_body(conn, limit)
      {:done, done} = part_read(conn, :read_part_headers, [])
      assert done.private.plug_multipart == :done
      assert {:done, ^done} = part_read(done, :read_part_body, [])
      assert {:done, ^done} = part_read(done, :read_part_headers, [])
    end
  end

  test "multipart can skip an unread body and pass buffered data between implementations" do
    input = multipart_input([@part_wire])
    assert Temper.Plug.Conn.read_part_headers(input) === Plug.Conn.read_part_headers(input)
    {:ok, _, first} = Plug.Conn.read_part_headers(input)
    {:ok, [{"x-test", "second"}], second} = part_read(first, :read_part_headers, [])
    {:ok, "two", last} = Temper.Plug.Conn.read_part_body(second, [])
    assert {:done, _} = Plug.Conn.read_part_headers(last)

    assert {PartProbe, {[], [[length: 64_000, read_length: 64_000, read_timeout: 5000]]}} =
             last.adapter

    missing = Plug.Conn.put_req_header(input, "content-type", "multipart/mixed")
    assert {:done, ^missing} = part_read(missing, :read_part_headers, [])
  end

  test "multipart returns partial body chunks without dropping boundary fragments" do
    chunks = for <<byte <- @part_wire>>, do: <<byte>>
    {:ok, _, conn} = part_read(multipart_input(chunks), :read_part_headers, [])
    {:more, "abc", conn} = part_read(conn, :read_part_body, length: 2)
    {rest, conn} = part_body(conn, 2)
    assert rest == <<"π", 0, 255>>
    assert {:ok, [{"x-test", "second"}], _} = part_read(conn, :read_part_headers, [])
  end

  test "fragmented multipart reads preserve lookahead and adapter options at exact limits" do
    for suffix <- ["", "\r"] do
      chunk = :binary.copy(<<255, 0>>, 128)
      first = chunk <> suffix
      second = chunk <> "\r"
      tail = "\n--xyz--\r\n"
      input = multipart_input([first, second, tail])
      input = Plug.Conn.put_private(input, :plug_multipart, {"xyz", ""})
      opts = [length: byte_size(chunk), read_timeout: 9]

      {:more, bytes, next} = part_read(input, :read_part_body, opts)
      assert bytes == first <> chunk
      assert next.private.plug_multipart == {"xyz", "\r" <> tail}
      assert next.adapter == {PartProbe, {[], [opts, opts, opts]}}
      {:ok, "", last} = part_read(next, :read_part_body, length: 0)
      assert last.adapter == next.adapter
      assert last.private.plug_multipart == {"xyz", "--xyz--\r\n"}
    end
  end

  test "multipart errors agree on premature EOF and adapter failures" do
    for op <- [:read_part_headers, :read_part_body],
        {chunks, exception} <- [
          {["--xy"], RuntimeError},
          {[:timeout], MatchError},
          {["--xy", :timeout], MatchError}
        ] do
      input = multipart_input(chunks)
      reference = assert_raise exception, fn -> apply(Plug.Conn, op, [input, []]) end
      actual = assert_raise exception, fn -> apply(Temper.Plug.Conn, op, [input, []]) end
      assert actual == reference
    end
  end

  test "body reads forward options once and accept opaque adapter states" do
    for reply <- [
          {:ok, <<255, 0>>, nil},
          {:more, "", false},
          {:more, "x", make_ref()},
          {:error, :timeout},
          {:error, {:closed, self()}}
        ],
        opts <- [[], [length: 1, length: 2, read_timeout: 10], %{opaque: make_ref()}] do
      ref = make_ref()
      input = %{conn(:post, "/") | adapter: {BodyProbe, {ref, reply}}, state: :sent}
      expected = Plug.Conn.read_body(input, opts)
      assert_received {^ref, ^opts}
      refute_received {^ref, _}
      assert Temper.Plug.Conn.read_body(input, opts) === expected
      assert_received {^ref, ^opts}
      refute_received {^ref, _}
    end
  end

  test "each partial read passes its returned payload to exactly one next call" do
    for api <- [Plug.Conn, Temper.Plug.Conn],
        last <- [{:ok, <<0, 255>>, false}, {:error, {:timeout, make_ref()}}] do
      first = make_ref()
      second = make_ref()
      third = make_ref()
      finish = {third, last}
      middle = {second, {:more, "", finish}}
      initial = {first, {:more, <<128>>, middle}}
      original = %{conn(:post, "/") | adapter: {BodyProbe, initial}}

      assert {:more, <<128>>, a} = api.read_body(original, length: 1)
      assert a === %{original | adapter: {BodyProbe, middle}}
      assert_received {^first, [length: 1]}
      assert {:more, "", b} = api.read_body(a, length: 0)
      assert b === %{original | adapter: {BodyProbe, finish}}
      assert_received {^second, [length: 0]}

      case last do
        {:ok, data, next} ->
          assert api.read_body(b) === {:ok, data, %{original | adapter: {BodyProbe, next}}}

        {:error, _} ->
          assert api.read_body(b) === last
      end

      assert_received {^third, []}
      refute_received {^first, _}
      refute_received {^second, _}
      refute_received {^third, _}
    end
  end

  test "reader exceptions and malformed adapter replies propagate without retries" do
    for api <- [Plug.Conn, Temper.Plug.Conn],
        reply <- [:raise, :ok, {:ok, "missing state"}, {:error, :bad, nil}, {:unknown, "", 2}] do
      ref = make_ref()
      input = %{conn(:post, "/") | adapter: {BodyProbe, {ref, reply}}}

      if reply == :raise do
        assert_raise RuntimeError, "reader failed", fn -> api.read_body(input) end
      else
        error = assert_raise CaseClauseError, fn -> api.read_body(input) end
        assert error.term === reply
      end

      assert_received {^ref, []}
      refute_received {^ref, _}
    end
  end

  test "Plug.Builder consumes partial binary bodies, echoes iodata and reaches exhaustion" do
    for data <- ["", "abc", "東京", <<0, 255, 128>>, :binary.copy(<<0, 1, 255>>, 80)],
        limit <- [1, 2, 3, 7, 240, 241] do
      run = fn api ->
        sent =
          conn(:post, "/", data)
          |> api.assign(:api, api)
          |> api.assign(:limit, limit)
          |> BodyPipeline.call([])

        assert {:ok, "", _} = api.read_body(sent)
        assert {200, _, ^data} = sent_resp(sent)
        sent.assigns.chunks
      end

      actual = run.(Temper.Plug.Conn)
      assert actual === run.(Plug.Conn)
      assert length(actual) == max(1, div(byte_size(data) + limit - 1, limit))
    end
  end

  test "read errors halt the body pipeline before delivery" do
    ref = make_ref()
    input = %{conn(:post, "/") | adapter: {BodyProbe, {ref, {:error, :timeout}}}}

    for api <- [Temper.Plug.Conn, Plug.Conn] do
      prepared = input |> api.assign(:api, api) |> api.assign(:limit, 5)
      assert BodyPipeline.call(prepared, []) === %{prepared | halted: true}
      assert_received {^ref, [length: 5]}
      refute_received {^ref, _}
    end
  end

  test "session fetch prepares cookies once and preserves callback results" do
    for module <- [Plug.Conn, Temper.Plug.Conn] do
      callback = fn conn ->
        send(self(), {:fetch, conn.cookies})
        %{conn | private: %{plug_session_fetch: :done, plug_session: %{"k" => nil}}}
      end

      input = %{
        conn(:get, "/")
        | req_headers: [{"cookie", "x=first;x=second"}],
          private: %{plug_session_fetch: callback}
      }

      fetched = module.fetch_session(input, [])
      assert_received {:fetch, %{"x" => "first"}}
      assert module.fetch_session(fetched) === fetched
      refute_received {:fetch, _}
      assert module.get_session(fetched) === %{"k" => nil}
      assert module.get_session(fetched, :k, :missing) == nil
      assert module.get_session(fetched, "absent", :missing) == :missing
    end
  end

  test "session writes preserve markers, opaque values and atom normalization" do
    base = init_test_session(conn(:get, "/"), %{"existing" => "present"})

    for marker <- [:write, :drop, :ignore, :renew, nil, false],
        key <- [:existing, "existing", nil, false, :東京, <<255>>],
        value <- [nil, false, self(), make_ref(), {:nested, [1, 2]}] do
      input = %{base | private: Map.put(base.private, :plug_session_info, marker)}

      exercise = fn module ->
        updated = module.put_session(input, key, value)
        assert module.get_session(updated, key, :absent) === value
        assert updated.private.plug_session_info === marker
        {updated, module.delete_session(updated, key), module.clear_session(updated)}
      end

      assert exercise.(Temper.Plug.Conn) === exercise.(Plug.Conn)
    end
  end

  test "action selection checks each option at most once and stops on a match" do
    check = fn option ->
      send(self(), {:option, option})
      option == :drop
    end

    assert Temper.Middleware.session_action(:renew, :drop, :ignore, nil, check) == :drop
    assert_received {:option, first}
    assert first == :renew
    assert_received {:option, :drop}
    refute_received {:option, _}
  end

  test "configuration priority and sent-state errors match Plug including clear" do
    base = conn(:get, "/")

    for original <- [base, init_test_session(base, %{"k" => 1})],
        state <- [:unset, :set, :set_chunked, :set_file, :sent, :chunked, :file, :upgraded] do
      input = %{original | state: state}

      for {op, args} <- [
            fetch_session: [input],
            get_session: [input],
            get_session: [input, :k],
            put_session: [input, :k, nil],
            put_session: [input, 1, nil],
            delete_session: [input, "k"],
            delete_session: [input, 1],
            clear_session: [input]
          ] do
        assert prepare(Temper.Plug.Conn, op, args) === prepare(Plug.Conn, op, args)
      end

      for renew <- [true, false, nil], drop <- [:yes, false], ignore <- [1, false] do
        args = [input, [renew: renew, drop: drop, ignore: ignore]]

        assert prepare(Temper.Plug.Conn, :configure_session, args) ===
                 prepare(Plug.Conn, :configure_session, args)
      end
    end
  end

  test "response options and deletion agree across schemes and fetched states" do
    for scheme <- [:http, :https],
        fetched <- [true, false],
        state <- [:unset, :set, :set_chunked, :set_file, :sent, :chunked, :file, :upgraded],
        opts <- [
          [],
          [secure: false],
          [secure: nil],
          [secure: true, secure: false],
          [path: "/old", path: "/new"],
          [max_age: 33, universal_time: :ignored],
          [value: "wire only"],
          [domain: ["a", ".test"], extra: "extra"]
        ] do
      base = %{
        conn(:get, "/")
        | scheme: scheme,
          state: state,
          req_headers: [{"cookie", "x=old;other=keep"}],
          resp_cookies: %{"y" => %{value: "stay"}}
      }

      input = if fetched, do: Plug.Conn.fetch_cookies(base), else: base

      for {op, args} <- [
            put_resp_cookie: [input, "x", "new", opts],
            delete_resp_cookie: [input, "x", opts]
          ] do
        assert prepare(Temper.Plug.Conn, op, args) === prepare(Plug.Conn, op, args),
               inspect({op, scheme, fetched, state, opts})
      end
    end
  end

  test "cookie validation precedes already-sent checks" do
    for state <- [:unset, :sent] do
      input = %{conn(:get, "/") | state: state}

      for {op, args} <- [
            put_resp_cookie: [input, "x", :invalid],
            put_resp_cookie: [input, "x", %{}, [encrypt: true, sign: true]],
            put_resp_cookie: [input, :invalid, "ok", []],
            put_resp_cookie: [input, "x", "ok", %{}],
            delete_resp_cookie: [input, :invalid, []],
            delete_resp_cookie: [input, "x", %{}]
          ] do
        assert prepare(Temper.Plug.Conn, op, args) === prepare(Plug.Conn, op, args)
      end
    end
  end

  test "cookie option flags keep Plug's first value and invalid flag errors" do
    for state <- [:unset, :sent] do
      input = %{conn(:get, "/") | state: state}

      for opts <- [
            [sign: false, sign: true],
            [encrypt: false, encrypt: true],
            [encrypt: true, encrypt: false, sign: true],
            [sign: true, sign: false, encrypt: true]
          ],
          value <- [<<255, 0>>, {:opaque, 1}] do
        args = [input, "x", value, opts]
        assert prepare(Temper.Plug.Conn, :put_resp_cookie, args) ===
                 prepare(Plug.Conn, :put_resp_cookie, args)
      end

      for module <- [Plug.Conn, Temper.Plug.Conn],
          {sign, encrypt} <- [{nil, false}, {true, :yes}, {0, 1}, {false, "false"}] do
        error = assert_raise CaseClauseError, fn ->
          module.put_resp_cookie(input, "x", "value", sign: sign, encrypt: encrypt)
        end

        assert error.term === {sign, encrypt}
      end
    end
  end

  test "deletion differs from storing false or nil in a fetched cookie jar" do
    for module <- [Plug.Conn, Temper.Plug.Conn], mode <- [:sign, :encrypt], value <- [false, nil] do
      original = %{conn(:get, "/") |
        secret_key_base: String.duplicate("test", 16),
        req_headers: [{"cookie", "x=old; y=keep"}]
      }

      fetched = module.fetch_cookies(original)
      written = module.put_resp_cookie(fetched, "x", value, [{mode, true}])
      assert written.cookies === %{"x" => value, "y" => "keep"}
      assert written.req_cookies === %{"x" => "old", "y" => "keep"}
      assert is_binary(written.resp_cookies["x"].value)
      deleted = module.delete_resp_cookie(written, "x")
      assert deleted.cookies === %{"y" => "keep"}
      assert deleted.resp_cookies["x"].max_age == 0
      assert module.fetch_cookies(deleted) === deleted
      assert fetched.cookies === fetched.req_cookies
    end
  end

  test "a pending cookie write stays unfetched through deletion and replacement" do
    for module <- [Plug.Conn, Temper.Plug.Conn] do
      input = %{conn(:get, "/") | req_headers: [{"cookie", "x=old; y=keep"}]}
      pending = module.put_resp_cookie(input, "x", "first")
      deleted = module.delete_resp_cookie(pending, "x")
      replaced = module.put_resp_cookie(deleted, "x", "last")
      for current <- [pending, deleted, replaced] do
        assert current.cookies === input.cookies
        assert current.req_cookies === input.req_cookies
      end
      assert module.fetch_cookies(pending).cookies == %{"x" => "first", "y" => "keep"}
      assert module.fetch_cookies(deleted).cookies == %{"y" => "keep"}
      assert module.fetch_cookies(replaced).cookies == %{"x" => "last", "y" => "keep"}
    end
  end

  test "signed and encrypted writes keep the original term and interoperate in both directions" do
    base = %{conn(:get, "/") | secret_key_base: String.duplicate("test", 16)}
    value = {:term, [nil, false, "test"]}

    for {writer, reader} <- [{Temper.Plug.Conn, Plug.Conn}, {Plug.Conn, Temper.Plug.Conn}],
        {write, read} <- [sign: :signed, encrypt: :encrypted] do
      written =
        base |> writer.fetch_cookies() |> writer.put_resp_cookie("x", value, [{write, true}])

      assert writer.get_cookies(written)["x"] === value
      wire = writer.get_resp_cookies(written)["x"].value
      assert is_binary(wire)

      fetched =
        reader.fetch_cookies(%{base | req_headers: [{"cookie", "x=" <> wire}]}, [{read, "x"}])

      assert fetched.req_cookies["x"] === wire
      assert fetched.cookies["x"] === value
      assert writer.delete_resp_cookie(written, "x").cookies == %{}
    end
  end

  test "encrypted options are read only after all signed lookups finish" do
    for module <- [Plug.Conn, Temper.Plug.Conn], stop <- [false, true] do
      ref = make_ref()
      names = if stop, do: ["a", "stop", "a"], else: ["a", "b", "a"]
      opts = %CookieReadProbe{ref: ref, entries: %{signed: names, encrypted: ["b", "a"]}}
      request = %CookieReadProbe{ref: ref, entries: %{}}
      input = %{conn(:get, "/") | req_cookies: request, cookies: %{"a" => "overlay"}}

      expected =
        if stop do
          assert_raise RuntimeError, "lookup failed", fn -> module.fetch_cookies(input, opts) end
          [:signed, "a", "stop"]
        else
          assert module.fetch_cookies(input, opts) === input
          [:signed, "a", "b", "a", :encrypted, "b", "a"]
        end

      {:messages, messages} = Process.info(self(), :messages)
      assert (for {^ref, key} <- messages, do: key) == expected
    end
  end

  test "verified falsey cookies survive overlays and repeated reads use the request token" do
    base = %{conn(:get, "/") | secret_key_base: String.duplicate("test", 16)}

    for {write, read} <- [sign: :signed, encrypt: :encrypted],
        value <- [nil, false, {:ok, <<0, 255>>}] do
      wire = Plug.Conn.put_resp_cookie(base, "x", value, [{write, true}]).resp_cookies["x"].value
      input = %{
        base
        | req_headers: [{"cookie", "x=" <> wire <> ";bad=invalid"}],
          resp_cookies: %{"x" => %{value: "overlay"}, "missing" => %{value: "keep"},
                          "bad" => %{value: "remove"}}
      }

      opts = [{read, ["missing", "bad", "x", "x"]}]
      actual = Temper.Plug.Conn.fetch_cookies(input, opts)
      assert actual === Plug.Conn.fetch_cookies(input, opts)
      assert actual.cookies === %{"x" => value, "missing" => "keep"}
      assert actual.req_cookies === %{"x" => wire, "bad" => "invalid"}
      assert Temper.Plug.Conn.fetch_cookies(actual, opts) === actual

      both = [signed: "x", encrypted: "x"]
      result = Temper.Plug.Conn.fetch_cookies(input, both)
      assert result === Plug.Conn.fetch_cookies(input, both)
      assert Map.has_key?(result.cookies, "x") == (read == :encrypted)
    end
  end

  test "cookie fetching separates header precedence from response overlays" do
    headers = ["", "a=1;a=2;b=keep", "a=;broken", "b=changed;a=3", <<"a=", 255>>]

    for first <- headers,
        second <- headers,
        attrs <- [%{}, %{value: ""}, %{value: "new"}, %{value: false}] do
      input = %{
        conn(:get, "/")
        | req_headers: [{"cookie", first}, {"Cookie", "ignored=x"}, {"cookie", second}],
          resp_cookies: %{"a" => attrs, "missing" => %{}, "added" => %{value: "yes"}}
      }

      expected = Plug.Conn.fetch_cookies(input)
      actual = Temper.Plug.Conn.fetch_cookies(input)
      assert actual === expected
      assert Temper.Plug.Conn.get_cookies(actual) === Plug.Conn.get_cookies(expected)
      assert Temper.Plug.Conn.get_resp_cookies(actual) === Plug.Conn.get_resp_cookies(expected)
      changed = %{actual | req_headers: [{"cookie", "different=value"}], resp_cookies: %{}}
      assert Temper.Plug.Conn.fetch_cookies(changed) === changed
    end
  end

  test "unfetched cookie errors and failed verification match Plug" do
    input = %{
      conn(:get, "/")
      | req_headers: [{"cookie", "bad=not-a-token;ok=keep"}],
        secret_key_base: String.duplicate("test", 16)
    }

    for module <- [Plug.Conn, Temper.Plug.Conn] do
      assert_raise ArgumentError, "cookies not fetched, call fetch_cookies/2", fn ->
        module.get_cookies(input)
      end
    end

    for opts <- [
          [signed: "bad"],
          [encrypted: ["bad", "missing"]],
          [signed: "missing", encrypted: "bad"]
        ] do
      actual = Temper.Plug.Conn.fetch_cookies(input, opts)
      assert actual === Plug.Conn.fetch_cookies(input, opts)
      assert actual.cookies == %{"ok" => "keep"}
      assert actual.req_cookies["bad"] == "not-a-token"
    end
  end

  test "cookie decoding preserves arbitrary byte pairs in keys and values" do
    for a <- 0..255, b <- 0..255 do
      header = <<" ", a, b, "=first;k=", a, b, "  ;last=ok">>

      assert Temper.Plug.Conn.Cookies.decode(header) === Plug.Conn.Cookies.decode(header),
             inspect({a, b})
    end
  end

  test "cookie decoding skips invalid segments and keeps the first valid duplicate" do
    parts = [
      "",
      " ",
      "x",
      "x=",
      "=v",
      "x=first  ",
      " x=second",
      "\tx= =z",
      " x =wrong",
      "x=a\tb",
      "x=a\rb",
      "x=a\nb",
      "x=a\vb",
      "x=a\fb",
      "x=\0",
      "X=upper",
      "東京=😀",
      <<255, 61, 128>>,
      "other=a,b"
    ]

    for a <- parts, b <- parts, c <- parts do
      header = a <> ";" <> b <> ";" <> c

      assert Temper.Plug.Conn.Cookies.decode(header) === Plug.Conn.Cookies.decode(header),
             inspect(header)
    end

    for module <- [Temper.Plug.Conn.Cookies, Plug.Conn.Cookies] do
      assert_raise FunctionClauseError, fn -> module.decode(["a=b"]) end
      large = :binary.copy(<<128>>, 65_536)
      assert module.decode("k=" <> large <> " ;x=end") == %{"k" => large, "x" => "end"}
    end
  end

  test "generated response cookies round trip through the generated decoder" do
    for method <- [:get, :head] do
      run = fn sender, cookies ->
        sent =
          conn(method, "/")
          |> sender.put_resp_cookie("token", "x=y",
            path: "/page",
            secure: true,
            same_site: "Lax"
          )
          |> sender.send_resp(200, "")

        [header] = sender.get_resp_header(sent, "set-cookie")
        cookies.decode(header)
      end

      result = run.(Temper.Plug.Conn, Temper.Plug.Conn.Cookies)
      assert result === run.(Plug.Conn, Plug.Conn.Cookies)
      assert %{"token" => "x=y", "path" => "/page", "SameSite" => "Lax"} = result
    end
  end

  test "cookie encoding preserves host defaults, opaque bytes, and attribute order" do
    assert Temper.Plug.Conn.Cookies.encode("k") === Plug.Conn.Cookies.encode("k")

    for key <- ["name", :id, <<255>>],
        value <- [nil, false, 12, "東京", <<0, 254>>],
        domain <- [nil, false, "", [<<255>>, [46], "test"], 97],
        flags <- [%{}, %{secure: true, http_only: false}, %{secure: 0, http_only: nil}],
        options <- [
          %{},
          %{path: nil, same_site: "", extra: ""},
          %{path: "/x", same_site: "Lax", extra: ["p", [97] | "rt"]}
        ] do
      opts = Map.merge(flags, options) |> Map.merge(%{value: value, domain: domain})
      assert Temper.Plug.Conn.Cookies.encode(key, opts) === Plug.Conn.Cookies.encode(key, opts)
    end
  end

  test "cookie expiration crosses midnight, leap days and years on a fixed clock" do
    for year <- [1999, 2000, 2023, 2024],
        month <- 1..12,
        age <- [-86401, -1, 0, 1, 86400, 31_536_000, 4_294_967_296] do
      time = {{year, month, :calendar.last_day_of_the_month(year, month)}, {23, 59, 59}}

      opts = %{
        universal_time: time,
        max_age: age,
        domain: "example.org",
        secure: true,
        same_site: "Strict"
      }

      assert Temper.Plug.Conn.Cookies.encode("k", opts) === Plug.Conn.Cookies.encode("k", opts)
    end
  end

  test "malformed cookie attributes fail in the same order" do
    for options <- [
          nil,
          [],
          %{domain: 256},
          %{extra: [:bad]},
          %{same_site: :lax},
          %{max_age: "60"},
          %{max_age: 1, universal_time: :bad},
          %{same_site: 42, domain: :bad},
          %{max_age: :bad, same_site: 42}
        ] do
      failure = fn module ->
        try do
          module.encode("key", options)
          flunk("accepted invalid cookie options")
        rescue
          error in FunctionClauseError ->
            {error.__struct__, error.function, error.arity}

          error in [ArgumentError, ArithmeticError] ->
            {error.__struct__, Exception.message(error)}
        end
      end

      assert failure.(Temper.Plug.Conn.Cookies) === failure.(Plug.Conn.Cookies), inspect(options)
    end
  end

  test "cookie headers merge after callbacks and preserve iodata and HEAD delivery" do
    for method <- [:get, :head],
        size <- [0, 1, 4096 - byte_size(Plug.Conn.Cookies.encode("a", %{value: ""}))] do
      run = fn module ->
        sent =
          conn(method, "/")
          |> Plug.Conn.resp(202, ["a", [98], "c"])
          |> module.put_resp_cookie("a", String.duplicate("v", size))
          |> module.register_before_send(fn c ->
            module.put_resp_cookie(c, "b", "two", secure: true)
          end)
          |> module.send_resp()

        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
        {sent.resp_headers, sent.resp_body, sent_resp(sent)}
      end

      assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
    end
  end

  test "cookie delivery preserves native map traversal across the 32-entry boundary" do
    headers = [{"set-cookie", "saved=1"}, {"x-existing", <<255>>}, {"set-cookie", "saved=2"}]

    for count <- [0, 1, 31, 32, 33, 64, 129] do
      cookies = Map.new(1..count//1, fn i -> {"k#{i}", %{value: <<255>> <> "#{i}"}} end)

      run = fn api ->
        ref = make_ref()
        base = conn(:get, "/") |> Plug.Conn.resp(200, "ok")
        input = %{base | adapter: {DeliveryProbe, ref}, resp_headers: headers, resp_cookies: cookies}
        sent = api.send_resp(input)
        assert_received {^ref, 200, delivered, "ok"}
        assert_received {:plug_conn, :sent}
        assert delivered === sent.resp_headers
        assert Enum.drop(delivered, count) === headers
        delivered
      end

      assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
    end
  end

  test "the first invalid cookie stops the fold before delivery" do
    cookies = Map.new(1..64, fn i -> {"k#{i}", %{value: "bad\n#{i}"}} end)
    ref = make_ref()
    base = conn(:get, "/") |> Plug.Conn.resp(200, "ok")
    input = %{base | adapter: {DeliveryProbe, ref}, resp_cookies: cookies}
    expected = assert_raise Plug.Conn.InvalidHeaderError, fn -> Plug.Conn.send_resp(input) end

    assert_raise Plug.Conn.InvalidHeaderError, Exception.message(expected), fn ->
      Temper.Plug.Conn.send_resp(input)
    end

    refute_received {^ref, _, _, _}
    refute_received {:plug_conn, :sent}
  end

  test "cookie limits count encoded bytes before checking controls or calling the adapter" do
    opts = %{value: "", path: "/é", secure: true, same_site: "Lax"}
    space = 4096 - byte_size(Plug.Conn.Cookies.encode("key", opts))

    for prefix <- ["🍪", <<255, 254>>],
        suffix <- ["", "x", "\n"],
        api <- [Plug.Conn, Temper.Plug.Conn] do
      value = prefix <> :binary.copy("a", space - byte_size(prefix)) <> suffix
      cookie = %{opts | value: value}
      encoded = Plug.Conn.Cookies.encode("key", cookie)
      assert byte_size(encoded) == 4096 + byte_size(suffix)
      ref = make_ref()
      base = conn(:get, "/") |> Plug.Conn.resp(200, "ok")
      input = %{base | adapter: {DeliveryProbe, ref}, resp_cookies: %{"key" => cookie}}

      if suffix == "" do
        assert %{state: :sent} = api.send_resp(input)
        assert_received {^ref, 200, [{"set-cookie", ^encoded} | _], "ok"}
        assert_received {:plug_conn, :sent}
      else
        assert_raise Plug.Conn.CookieOverflowError,
                     ~s(cookie named "key" exceeds maximum size of 4096 bytes),
                     fn -> api.send_resp(input) end
      end

      refute_received {^ref, _, _, _}
      refute_received {:plug_conn, :sent}
    end
  end

  test "invalid cookie bytes and overflow fail before adapter delivery" do
    for {value, error} <- [
          {"a\rb", Plug.Conn.InvalidHeaderError},
          {"a\nb", Plug.Conn.InvalidHeaderError},
          {"a\0b", Plug.Conn.InvalidHeaderError},
          {String.duplicate("v", 4097), Plug.Conn.CookieOverflowError}
        ] do
      input = conn(:get, "/") |> Plug.Conn.resp(200, "body")
      input = %{input | resp_cookies: %{"x" => %{value: value}}}
      expected = assert_raise error, fn -> Plug.Conn.send_resp(input) end
      assert_raise error, Exception.message(expected), fn -> Temper.Plug.Conn.send_resp(input) end
      assert_raise RuntimeError, ~r/no sent response/, fn -> sent_resp(input) end
      refute_received {:plug_conn, :sent}
    end
  end

  test "before-send registration preserves callback identity and checks state first" do
    base = conn(:get, "/") |> Plug.Conn.put_private(:opaque, make_ref())
    callback = fn conn -> conn end

    for state <- [:unset, :set, :set_chunked, :set_file] do
      input = %{base | state: state}

      for existing <- [input, Plug.Conn.register_before_send(input, callback)] do
        assert Temper.Plug.Conn.register_before_send(existing, callback) ===
                 Plug.Conn.register_before_send(existing, callback)
      end

      for invalid <- [nil, fn -> :invalid end, fn a, b -> {a, b} end],
          module <- [Plug.Conn, Temper.Plug.Conn] do
        assert_raise FunctionClauseError, fn -> module.register_before_send(input, invalid) end
      end
    end

    for state <- [:file, :chunked, :sent, :upgraded],
        arg <- [callback, nil],
        module <- [Plug.Conn, Temper.Plug.Conn] do
      assert_raise Plug.Conn.AlreadySentError, fn ->
        module.register_before_send(%{base | state: state}, arg)
      end
    end
  end

  test "normal, file and chunked sends expose the right state to each callback" do
    for state <- [:set, :set_file, :set_chunked] do
      run = fn module ->
        input = conn(:get, "/") |> Plug.Conn.assign(:seen, [])

        observe = fn label ->
          fn c -> Plug.Conn.assign(c, :seen, c.assigns.seen ++ [{label, c.state}]) end
        end

        output =
          input
          |> module.register_before_send(observe.(:first))
          |> module.register_before_send(observe.(:second))
          |> then(fn registered ->
            case state do
              :set ->
                module.send_resp(registered, 200, "normal")

              :set_chunked ->
                module.send_chunked(registered, 200)

              :set_file ->
                module.send_file(registered, 200, __ENV__.file, 0, 6)
            end
          end)

        assert output.assigns.seen == [{:second, state}, {:first, state}]
        {output.state, output.status, output.resp_headers, output.resp_body}
      end

      assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
    end
  end

  for mode <- [:file, :chunked] do
    test "#{mode} callbacks must restore the prepared state before delivery" do
      {state, deliver} =
        case unquote(mode) do
          :file -> {:set_file, fn mod, c -> mod.send_file(c, 200, __ENV__.file, 0, 6) end}
          :chunked -> {:set_chunked, fn mod, c -> mod.send_chunked(c, 200) end}
        end

      for mod <- [Plug.Conn, Temper.Plug.Conn] do
        input = conn(:get, "/") |> Plug.Conn.put_private(:opaque, make_ref())
        change = fn %{state: ^state} = c -> %{c | state: :unset} end
        restore = fn %{state: :unset} = c -> %{c | state: state} end
        invalid = mod.register_before_send(input, change)

        assert_raise ArgumentError,
                     "cannot send/change response from run_before_send callback",
                     fn -> deliver.(mod, invalid) end

        assert_raise RuntimeError, ~r/no sent response/, fn -> sent_resp(input) end

        valid =
          input
          |> mod.register_before_send(restore)
          |> mod.register_before_send(change)

        sent = deliver.(mod, valid)
        assert sent.state == unquote(mode)
        assert sent.private.opaque == input.private.opaque
      end
    end
  end

  test "only the final response state is validated and exceptions stop reduction" do
    for module <- [Plug.Conn, Temper.Plug.Conn] do
      input = conn(:get, "/")
      changed = fn c -> %{c | state: :unset} end
      restore = fn %{state: :unset} = c -> %{c | state: :set} end
      invalid = input |> module.register_before_send(changed) |> Plug.Conn.resp(200, "body")

      assert_raise ArgumentError,
                   "cannot send/change response from run_before_send callback",
                   fn ->
                     module.send_resp(invalid)
                   end

      assert_raise RuntimeError, ~r/no sent response/, fn -> sent_resp(input) end

      failing =
        input
        |> module.register_before_send(fn _ -> flunk("continued after exception") end)
        |> module.register_before_send(fn _ -> raise "callback failed" end)
        |> Plug.Conn.resp(200, "body")

      assert_raise RuntimeError, "callback failed", fn ->
        module.send_resp(failing)
      end

      restored =
        input
        |> module.register_before_send(restore)
        |> module.register_before_send(changed)
        |> Plug.Conn.resp(200, "restored")
        |> module.send_resp()

      assert {200, _, "restored"} = sent_resp(restored)
    end
  end

  test "callbacks are deferred until send and receive the previous callback's result" do
    run = fn module ->
      tag = make_ref()

      append = fn suffix ->
        fn conn ->
          send(self(), {tag, suffix, conn.state})
          %{conn | resp_body: conn.resp_body <> suffix}
        end
      end

      registered =
        conn(:get, "/")
        |> module.register_before_send(append.("A"))
        |> module.register_before_send(append.("B"))

      refute_received {^tag, _, _}
      sent = registered |> Plug.Conn.resp(200, "body") |> module.send_resp()
      assert_received {^tag, "B", :set}
      assert_received {^tag, "A", :set}
      refute_received {^tag, _, _}
      sent_resp(sent)
    end

    actual = run.(Temper.Plug.Conn)
    assert {200, _, "bodyBA"} = actual
    assert actual === run.(Plug.Conn)
  end

  test "both adapters accept exactly the empty options list" do
    for module <- [Plug.Head, Temper.Plug.Head, Plug.MethodOverride, Temper.Plug.MethodOverride] do
      assert module.init([]) == []
      assert_raise FunctionClauseError, fn -> module.init([:unexpected]) end
    end
  end

  test "the entire connection agrees, including unfetched and malformed parameters" do
    original = conn(:get, "/items/42?_method=DELETE") |> Plug.Conn.assign(:kept, make_ref())

    params =
      [original.body_params, %{}, %{_method: "DELETE"}] ++
        for v <- [
              nil,
              false,
              true,
              0,
              [],
              %{},
              "",
              "PUT",
              "put",
              "pAtCh",
              "Delete",
              "PATCH ",
              "GET",
              "HEAD",
              "POST",
              "DÉLETE",
              <<255>>
            ],
            do: %{"_method" => v}

    for m <- ["HEAD", "GET", "POST", "post", "head", "OPTIONS"], p <- params do
      input = %{original | method: m, body_params: p}
      assert Temper.Plug.Head.call(input, []) === Plug.Head.call(input, [])
      assert Temper.Plug.MethodOverride.call(input, []) === Plug.MethodOverride.call(input, [])
    end
  end

  defmodule OverrideParams do
    defstruct []
    def fetch(_, "_method") do
      send(self(), :read_override)
      {:ok, "put"}
    end
  end

  test "method override consults Access exactly once and only for POST" do
    for module <- [Plug.MethodOverride, Temper.Plug.MethodOverride] do
      request = %{conn(:post, "/") | body_params: %OverrideParams{}}
      get = %{request | method: "GET"}
      assert module.call(get, []) === get
      refute_received :read_override
      assert module.call(request, []) === %{request | method: "PUT"}
      assert_received :read_override
      refute_received :read_override
    end
  end

  test "method override preserves malformed input failures and skips unfetched fields" do
    request = conn(:post, "/")
    for module <- [Plug.MethodOverride, Temper.Plug.MethodOverride] do
      assert_raise FunctionClauseError, fn -> module.call(%{}, []) end
      assert_raise ArgumentError, fn -> module.call(%{request | body_params: ["bad"]}, []) end
      assert_raise UndefinedFunctionError, fn -> module.call(%{request | body_params: %URI{}}, []) end
      assert module.call(request, []) === request
    end

    generated = %{request | body_params: %Temper.Plug.Conn.Unfetched{aspect: :body_params}}
    assert Temper.Plug.MethodOverride.call(generated, []) === generated
  end

  test "method overrides agree on every one-byte substitution and mixed ASCII case" do
    request = conn(:post, "/")
    check = fn value ->
      input = %{request | body_params: %{"_method" => value}}
      assert Temper.Plug.MethodOverride.call(input, []) === Plug.MethodOverride.call(input, [])
    end

    for verb <- ["PUT", "PATCH", "DELETE"] do
      for index <- 0..(byte_size(verb) - 1), byte <- 0..255 do
        <<prefix::binary-size(index), _, suffix::binary>> = verb
        check.(<<prefix::binary, byte, suffix::binary>>)
      end

      spellings =
        for <<letter <- verb>>, reduce: [""] do
          prefixes -> for prefix <- prefixes, c <- [letter, letter + 32], do: <<prefix::binary, c>>
        end

      Enum.each(spellings, check)
    end

    Enum.each(["püt", "patçh", "ＰＵＴ", "deℓete", :binary.copy("a", 4096)], check)
  end

  test "real Plug.Builder dispatch and response adapter" do
    for {method, expected, body} <- [
          {:head, "GET", ""},
          {:get, "GET", "GET"},
          {:post, "PATCH", "PATCH"}
        ] do
      run = fn pipeline, implementation ->
        input =
          conn(method, "/", "_method=pAtCh")
          |> implementation.put_req_header("content-type", "application/x-www-form-urlencoded")

        output = pipeline.call(input, pipeline.init([]))
        {output.method, output.state, sent_resp(output)}
      end

      actual = run.(Pipeline, Temper.Plug.Conn)
      assert actual === run.(ReferencePipeline, Plug.Conn)
      assert {^expected, :sent, {200, _, ^body}} = actual
    end
  end

  test "ordered headers retain duplicates, empty values and exact key matching" do
    base = conn(:get, "/") |> Plug.Conn.assign(:opaque, make_ref())
    items = [{"x-tag", "a"}, {"other", "x"}, {"x-tag", ""}, {"x-tag", "東京"}, {"X-Tag", "b"}]

    for a <- items, b <- items, c <- items, key <- ["x-tag", "X-Tag", "missing", "other"] do
      input = %{base | req_headers: [a, b, c], resp_headers: [c, b, a]}
      assert Temper.Plug.Conn.get_req_header(input, key) === Plug.Conn.get_req_header(input, key)

      assert Temper.Plug.Conn.get_resp_header(input, key) ===
               Plug.Conn.get_resp_header(input, key)
    end

    assert Temper.Plug.Conn.get_req_header(%{base | req_headers: []}, "x") == []
    assert Temper.Plug.Conn.get_resp_header(%{base | resp_headers: []}, "x") == []
    assert_raise FunctionClauseError, fn -> Temper.Plug.Conn.get_req_header(base, :host) end
  end

  test "response content types preserve bytes, defaults, explicit nil and validation order" do
    base = conn(:get, "/")
    existing = [{"content-type", "old"}, {"x", "other"}, {"content-type", "second"}]

    for state <- [:unset, :set, :set_file, :set_chunked, :file, :chunked, :sent, :upgraded],
        media <- ["text/html", "x/y; version=1", "", <<255>>, "bad\n", nil, :invalid],
        option <- [[], [nil], [""], ["utf-8"], [<<254>>], ["bad\r"], ["bad\0"], [1]] do
      args = [%{base | state: state, resp_headers: existing}, media | option]

      assert prepare(Temper.Plug.Conn, :put_resp_content_type, args) ===
               prepare(Plug.Conn, :put_resp_content_type, args),
             inspect({state, media, option})
    end
  end

  test "put and merge replace only the first matching header in place" do
    base = conn(:get, "/")
    existing = [{"x", "keeping position"}, {"other", "opaque"}, {"x", "unchanged"}]

    pairs = [
      {"x", "first"},
      {"x", "second"},
      {"missing", ""},
      {<<255>>, <<254>>},
      {"host", "test"},
      {"X", "upper"},
      {"bad:", "value"},
      {"key", "bad\n"}
    ]

    for {put, merge} <- [
          {:put_req_header, :merge_req_headers},
          {:put_resp_header, :merge_resp_headers}
        ],
        adapter <- [base.adapter, {__MODULE__, :opaque}],
        state <- [:unset, :set, :set_chunked, :set_file, :file, :chunked, :sent, :upgraded] do
      input = %{
        base
        | adapter: adapter,
          state: state,
          req_headers: existing,
          resp_headers: existing
      }

      for {key, value} <- [{nil, "bad"}, {"x", 1} | pairs] do
        args = [input, key, value]
        assert prepare(Temper.Plug.Conn, put, args) === prepare(Plug.Conn, put, args)
      end

      for headers <- [
            [],
            %{},
            %{"x" => "new", "missing" => "added"},
            Enum.take(pairs, 4),
            pairs,
            Enum.reverse(pairs),
            [{"bad:", "bad\n"}]
          ] do
        args = [input, headers]
        assert prepare(Temper.Plug.Conn, merge, args) === prepare(Plug.Conn, merge, args)
      end
    end
  end

  test "update invokes the callback only on the first match before validating its result" do
    base = conn(:get, "/")
    entries = [{"x", <<255>>}, {"x", "other"}, {"host", "original"}]
    input = %{base | req_headers: entries, resp_headers: entries}

    for operation <- [:update_req_header, :update_resp_header],
        state <- [:unset, :set, :sent, :chunked],
        key <- ["x", "missing", "host"],
        value <- ["new", "bad\r", nil] do
      run = fn module ->
        marker = make_ref()

        callback = fn previous ->
          send(self(), {marker, previous})
          value
        end

        result = prepare(module, operation, [%{input | state: state}, key, "initial", callback])

        if state in [:unset, :set] and key != "missing" do
          expected = if key == "x", do: <<255>>, else: "original"
          assert_received {^marker, ^expected}
        end

        refute_received {^marker, _}
        result
      end

      assert run.(Temper.Plug.Conn) === run.(Plug.Conn)
    end

    for module <- [Plug.Conn, Temper.Plug.Conn],
        operation <- [:update_req_header, :update_resp_header] do
      assert_raise RuntimeError, "callback failed", fn ->
        apply(module, operation, [input, "x", "unused", fn _ -> raise "callback failed" end])
      end

      assert_raise FunctionClauseError, fn ->
        apply(module, operation, [input, "x", "initial", fn -> "wrong arity" end])
      end

      assert_raise Plug.Conn.AlreadySentError, fn ->
        apply(module, operation, [%{input | state: :sent}, nil, nil, nil])
      end
    end
  end

  test "merge stops pulling entries at the first invalid pair" do
    base = conn(:get, "/")

    for {operation, bad} <- [
          {:merge_req_headers, {"host", "bad"}},
          {:merge_resp_headers, {"x", "bad\r"}}
        ],
        module <- [Plug.Conn, Temper.Plug.Conn] do
      marker = make_ref()

      entries =
        Stream.map([{"x", "ok"}, bad, {"y", "late"}], fn pair ->
          send(self(), {marker, pair})
          pair
        end)

      assert_raise Plug.Conn.AlreadySentError, fn ->
        apply(module, operation, [%{base | state: :sent}, entries])
      end

      refute_received {^marker, _}

      assert_raise Plug.Conn.InvalidHeaderError, fn ->
        apply(module, operation, [base, entries])
      end

      assert_received {^marker, {"x", "ok"}}
      assert_received {^marker, ^bad}
      refute_received {^marker, _}

      for item <- [:malformed, {"x", 2}, {nil, "bad"}] do
        assert_raise FunctionClauseError, fn -> apply(module, operation, [base, [item]]) end
      end
    end
  end

  test "prepend validates pairs in sequence and preserves duplicates and opaque bytes" do
    base = conn(:get, "/")
    existing = [{"tag", "old"}, {"tag", "older"}]

    inputs = [
      [],
      [{"tag", "new"}, {"tag", "newest"}],
      [{<<255>>, <<254>>}],
      [{"host", "other"}],
      [{"x:y", "ok"}],
      [{"key", "a:b"}],
      [{"bad\0", "bad\r"}],
      [{"x", "bad\n"}],
      [{"bad\n", "x"}],
      [{"x", "a\0b"}],
      [{"xA", "x"}, {"host", "y"}],
      [{"host", "x"}, {"A", "y"}],
      [:ignored, {"tag", "value"}],
      [{"x", 1}],
      [{nil, "value"}],
      :invalid
    ]

    for operation <- [:prepend_req_headers, :prepend_resp_headers],
        adapter <- [base.adapter, {__MODULE__, :opaque}],
        state <- [:unset, :set, :set_chunked, :set_file, :file, :chunked, :sent, :upgraded],
        headers <- inputs do
      conn = %{
        base
        | adapter: adapter,
          state: state,
          req_headers: existing,
          resp_headers: existing
      }

      assert prepare(Temper.Plug.Conn, operation, [conn, headers]) ===
               prepare(Plug.Conn, operation, [conn, headers]),
             inspect({operation, adapter, state, headers})
    end
  end

  test "delete the first matching header and preserve the complete connection" do
    base = conn(:get, "/") |> Plug.Conn.assign(:opaque, make_ref())
    items = [{"x", "a"}, {"X", "b"}, {"x", ""}, {"x", "東京"}]
    lists = [[] | for(a <- items, b <- items, c <- items, do: [a, b, c])]

    for state <- [:unset, :set, :set_chunked, :set_file],
        headers <- lists,
        key <- ["x", "X", "missing"],
        operation <- [:delete_req_header, :delete_resp_header] do
      input = %{base | state: state, req_headers: headers, resp_headers: Enum.reverse(headers)}

      assert apply(Temper.Plug.Conn, operation, [input, key]) ===
               apply(Plug.Conn, operation, [input, key])
    end
  end

  test "sent connections reject header deletion before validating the key" do
    base = conn(:get, "/")

    for operation <- [:delete_req_header, :delete_resp_header],
        module <- [Plug.Conn, Temper.Plug.Conn] do
      for state <- [:file, :chunked, :sent, :upgraded], key <- ["x", :invalid] do
        assert_raise Plug.Conn.AlreadySentError, fn ->
          apply(module, operation, [%{base | state: state}, key])
        end
      end

      assert_raise FunctionClauseError, fn -> apply(module, operation, [base, :invalid]) end
    end
  end

  test "raw paths, ports, repeated keys and percent escapes" do
    base = conn(:get, "/")

    for scheme <- [:http, :https],
        port <- [80, 443, 8080],
        path <- ["/", "/a%20b", "/東京"],
        query <- ["", "q=a+b&q=a%20b", "x=%26"] do
      input = %{base | scheme: scheme, port: port, request_path: path, query_string: query}
      assert Temper.Plug.Conn.request_url(input) === Plug.Conn.request_url(input)
    end
  end

  test "token parsing agrees for ASCII, quoted pairs, line endings and Unicode" do
    for a <- 0..127, b <- 0..127 do
      for text <- [<<a, b>>, <<34, a, b, 34>>] do
        assert Temper.Plug.Conn.Utils.token(text) === Plug.Conn.Utils.token(text), inspect(text)
      end
    end

    for text <- ["", " ", "a\r\n\t", "x\r", "東京", "\"x\\\"y\"", "\"\\🐙\" ", "\"x\" y", "\"a\\"] do
      assert Temper.Plug.Conn.Utils.token(text) === Plug.Conn.Utils.token(text), inspect(text)
    end
  end

  test "response header control bytes agree for every byte pair" do
    # Bypass the test adapter's additional uppercase check to isolate wire validation.
    base = %{conn(:get, "/") | adapter: {DeliveryProbe, nil}}

    for a <- 0..255, b <- 0..255 do
      bytes = <<a, b>>

      for args <- [[base, bytes, "ok"], [base, "x", bytes]] do
        assert prepare(Temper.Plug.Conn, :put_resp_header, args) ===
                 prepare(Plug.Conn, :put_resp_header, args),
               inspect(bytes)
      end
    end
  end

  test "parameter keys, quoting and duplicate precedence agree on arbitrary bytes" do
    for byte <- 0..255,
        text <- [
          <<"A", byte, "B=val; a", byte, "b=second">>,
          <<"key=", byte, "; KEY=other">>,
          <<"key=\"a;", byte, "b\"; other=ok">>,
          <<"a=one; b=\\", byte, "; a=two">>
        ] do
      assert Temper.Plug.Conn.Utils.params(text) === Plug.Conn.Utils.params(text), inspect(text)
    end
  end

  test "content types and media ranges agree at every byte position" do
    for byte <- 0..255,
        text <- [
          <<byte, "a/b">>,
          <<"a", byte, "/b">>,
          <<"a/", byte, "b">>,
          <<"a/b", byte, "; foo=Bar">>,
          <<"a/b; foo=", byte>>
        ],
        fun <- [:media_type, :content_type] do
      assert apply(Temper.Plug.Conn.Utils, fun, [text]) === apply(Plug.Conn.Utils, fun, [text]),
             inspect({fun, text})
    end
  end

  test "wildcard, empty subtype and whitespace boundaries match Plug" do
    for head <- ["", "x", "X-1", "*", "a.b", "é"],
        tail <- ["", "*", "Json", "vnd.X_y+z", "**", "*/x"],
        params <- ["", "  ", "\r\n ; q=1", "; foo=\"bar;baz\"; FOO=no", "\r", ";x=;x=y"],
        fun <- [:media_type, :content_type] do
      text = "\t" <> head <> "/" <> tail <> params

      assert apply(Temper.Plug.Conn.Utils, fun, [text]) === apply(Plug.Conn.Utils, fun, [text]),
             inspect({fun, text})
    end
  end

  test "header lists preserve order and discard only empty elements" do
    values = ["", " ", "\t", "\r\n", "a", "a b", "é", "text/plain", "a\r\n", "🐙"]

    for a <- values, b <- values, c <- values do
      text = a <> "," <> b <> ", " <> c
      assert Temper.Plug.Conn.Utils.list(text) === Plug.Conn.Utils.list(text), inspect(text)
    end
  end

  test "HTML binary and exact iodata agree for every byte pair" do
    for a <- 0..255, b <- 0..255 do
      data = <<a, b>>

      assert Temper.Plug.HTML.html_escape_to_iodata(data) ===
               Plug.HTML.html_escape_to_iodata(data)

      assert Temper.Plug.HTML.html_escape(data) === Plug.HTML.html_escape(data)
    end
  end

  test "HTML spans preserve arbitrary bytes, empty input and long runs" do
    for data <- [
          "",
          "abc",
          "🐙<&>é東京",
          <<0xFF, ?&, 0x80, ?<, ?>, 0>>,
          String.duplicate("a", 100_000),
          String.duplicate("a&é", 10_000),
          String.duplicate("<", 10_000)
        ] do
      result = Temper.Plug.HTML.html_escape_to_iodata(data)
      assert result === Plug.HTML.html_escape_to_iodata(data)
      assert IO.iodata_to_binary(result) === Plug.HTML.html_escape(data)
    end

    for name <- [:html_escape, :html_escape_to_iodata] do
      assert_raise FunctionClauseError, fn -> apply(Temper.Plug.HTML, name, [["abc"]]) end
    end
  end

  test "HTML escaping agrees for every ASCII pair and mixed Unicode" do
    for a <- 0..127, b <- 0..127 do
      text = <<a, b>>
      assert Temper.Middleware.html_escape(text) === Plug.HTML.html_escape(text)
    end

    for text <- ["", "🐙<&>é東京", String.duplicate("a&é", 1000)] do
      assert Temper.Middleware.html_escape(text) === Plug.HTML.html_escape(text)
    end
  end
end

defmodule RouteParityTest do
  use ExUnit.Case, async: true
  alias Plug.Router.Utils, as: Reference
  alias Temper.Plug.Router.Utils, as: Generated

  test "route declarations retain caller context, guard order and repeated variables" do
    for context <- [nil, Reference, __MODULE__],
        path <- ["/", "/:a/:b/:a", "/*tail", "/π-:id.é/:a.txt/*tail", "/:_hidden/a-:n1"] do
      assert Generated.build_path_clause(path, true, context) ===
               Reference.build_path_clause(path, true, context)
    end

    for params <- [[], ["_a", "b"], [:_a, :b]] do
      assert Generated.build_path_params_match(params, __MODULE__) ===
               Reference.build_path_params_match(params, __MODULE__)
    end
  end

  test "a generated clause matches, strips suffixes and binds a trailing glob" do
    {names, pattern, guard, trims} = Generated.build_path_clause("/π-:id.é/:a.txt/*tail", true, __MODULE__)
    params = Generated.build_path_params_match(names, __MODULE__)

    matcher = quote do
      fn
        unquote(pattern) when unquote(guard) ->
          unquote_splicing(trims)
          Map.new(unquote(params))

        _ -> :miss
      end
    end

    {run, _} = Code.eval_quoted(matcher)
    assert run.(["π-42.é", "x.txt", "a", "b"]) == %{"id" => "42", "a" => "x", "tail" => ["a", "b"]}
    assert run.(["π-42.é", "x.txt"]) == %{"id" => "42", "a" => "x", "tail" => []}
    assert run.(["π-42.e", "x.txt"]) == :miss
    assert run.(["π-42.é", "x"]) == :miss
  end

  test "invalid route errors agree including guard conflicts and marker precedence" do
    for path <- ["/*a.txt/foo", "/:a:b", "/:9", "/π*💻", "/:id.txt"] do
      failure = fn module ->
        try do
          module.build_path_clause(path, false)
          flunk("accepted #{path}")
        rescue
          e in [Plug.Router.InvalidSpecError, ArgumentError] -> e
        end
      end
      assert failure.(Generated) === failure.(Reference)
    end
  end

  test "host graphemes, decoded segments and method normalization agree" do
    for host <- [nil, "", "foo.", "api.org", "\u0600."] do
      assert Generated.build_host_match(host) === Reference.build_host_match(host)
    end

    for method <- [:get, "post", "ß"] do
      assert Generated.normalize_method(method) === Reference.normalize_method(method)
    end

    conn = %Plug.Conn{path_info: ["a+b", "x%2Fy", "%FF", "%zz"]}
    assert Generated.decode_path_info!(conn) === Reference.decode_path_info!(conn)
  end
end

defmodule RouteInitProbe do
  def init(key), do: Process.get(key, "compile")
  def call(conn, mode), do: %{conn | resp_body: mode}
end

defmodule DynamicRoutes do
  use Temper.Plug.Router, init_mode: :runtime
  plug :match
  plug :dispatch

  get "/mode", to: RouteInitProbe, init_opts: :route_init
  match "/check/:name" when byte_size(name) < 4, via: [:put, :patch] do
    %{conn | resp_body: {name, opts}}
  end
  match _, do: %{conn | resp_body: :miss}
end

defmodule StaticRoutes do
  use Temper.Plug.Router
  plug :match
  plug :dispatch
  get "/mode", to: RouteInitProbe, init_opts: :route_init
end

defmodule RouteDispatchTest do
  use ExUnit.Case, async: true

  test "module targets honor compile and runtime init modes" do
    input = Temper.Plug.Test.conn(:get, "/mode")
    for mode <- ["first", "second"] do
      Process.put(:route_init, mode)
      assert DynamicRoutes.call(input, []).resp_body == mode
      assert StaticRoutes.call(input, []).resp_body == "compile"
    end
  end

  test "method sets and decoded variable guards must both match" do
    for {method, path, result} <- [
          {:put, "/check/a%20b", {"a b", []}},
          {:patch, "/check/yes", {"yes", []}},
          {:post, "/check/yes", :miss},
          {:put, "/check/long", :miss}
        ] do
      assert DynamicRoutes.call(Temper.Plug.Test.conn(method, path), []).resp_body == result
    end
  end
end

defmodule BuilderProbe do
  def init(tag) do
    send(self(), {:initialized, tag})
    tag
  end

  def call(conn, tag) do
    send(self(), {:called, tag})
    %{conn | halted: tag == :stop}
  end
end

defmodule BuilderOptions do
  use Temper.Plug.Builder, copy_opts_to_assign: :outer
  marker = Temper.Plug.Builder.__builder_opts__(__MODULE__)
  plug :save, %{nested: [{:value, marker}, {marker, :value}]}
  defp save(conn, value), do: assign(conn, :inner, value)
end

defmodule BuilderHalt do
  use Temper.Plug.Builder, log_on_halt: :warning
  plug :stop
  plug :unexpected
  defp stop(conn, _), do: halt(conn)
  defp unexpected(_, _), do: raise("continued after halt")
end

defmodule BuilderParityTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.Builder, as: Generated

  test "guarded pipelines initialize only reached runtime steps and stop on halt" do
    for builder <- [Plug.Builder, Generated], mode <- [:compile, :runtime] do
      steps = [
        {BuilderProbe, :unreachable, true},
        {BuilderProbe, :stop, true},
        {BuilderProbe, :skip, quote(do: unquote(Macro.var(:conn, builder)).method == "SKIP")},
        {BuilderProbe, :first, true}
      ]

      {conn, body} = builder.compile(__ENV__, steps, init_mode: mode)
      if mode == :compile do
        for tag <- [:unreachable, :stop, :skip, :first], do: assert_receive({:initialized, ^tag})
      end
      refute_received {:initialized, _}

      {pipeline, _} = Code.eval_quoted(quote do: fn unquote(conn) -> unquote(body) end)
      assert pipeline.(%Plug.Conn{}).halted
      for tag <- [:first, :stop] do
        if mode == :runtime, do: assert_receive({:initialized, ^tag})
        assert_receive {:called, ^tag}
      end
      refute_received {:initialized, _}
      refute_received {:called, _}
    end
  end

  test "nested legacy option placeholders and copied assigns receive each call's options" do
    for opts <- [[], %{one: 1}, {:two, 2}] do
      conn = BuilderOptions.call(%Plug.Conn{}, opts)
      assert conn.assigns.outer == opts
      assert conn.assigns.inner == %{nested: [{:value, opts}, {opts, :value}]}
    end
  end

  test "halt logs identify the local plug and stop the pipeline" do
    log = ExUnit.CaptureLog.capture_log(fn ->
      assert BuilderHalt.call(%Plug.Conn{}, []).halted
    end)
    assert log =~ "BuilderHalt halted in :stop/2"
  end

  test "invalid initialization modes agree even on empty pipelines" do
    error = assert_raise ArgumentError, fn -> Plug.Builder.compile(__ENV__, [], init_mode: :bad) end
    assert_raise ArgumentError, error.message, fn -> Generated.compile(__ENV__, [], init_mode: :bad) end
  end
end

defmodule StaticParityTest do
  use ExUnit.Case, async: true
  @moduletag :tmp_dir

  setup %{tmp_dir: dir} do
    on_exit(fn ->
      File.rm!(Path.join(dir, "item.txt"))
      File.rm!(Path.join(dir, "item.txt.gz"))
    end)
    File.write!(Path.join(dir, "item.txt"), <<0, 255, 1, 2, 3>>)
    File.write!(Path.join(dir, "item.txt.gz"), "compressed")
    {:ok, opts: [at: "/files", from: dir, gzip: true]}
  end

  defp request(module, opts, method, suffix, headers) do
    conn = Plug.Test.conn(method, "/files/item.txt" <> suffix)
    conn = module.call(%{conn | req_headers: headers}, module.init(opts))
    {conn.status, conn.halted, conn.resp_headers, conn.resp_body}
  end

  test "single ranges bypass compression and use byte offsets for GET and HEAD", %{opts: opts} do
    for method <- [:get, :head],
        range <- ["0-", "1-", "0-2", "-1", "-5", "-6", "1-0", "2-999999999999999999999",
                  "0-1,3-4", "a-b", "1-4", "2-3"] do
      headers = [{"accept-encoding", "gzip"}, {"range", "bytes=" <> range}]
      assert request(Temper.Plug.Static, opts, method, "", headers) ===
               request(Plug.Static, opts, method, "", headers)
    end
  end

  test "conditional and versioned requests agree on status, headers and bytes", %{opts: opts} do
    for accepted <- [[], [{"accept-encoding", "gzip"}]] do
      {200, true, headers, _} = request(Plug.Static, opts, :get, "", accepted)
      {"etag", tag} = List.keyfind(headers, "etag", 0)
      for query <- ["", "?vsn=123", "?x=1&vsn=123"], match <- [tag, "other"] do
        fields = [{"if-none-match", match} | accepted]
        assert request(Temper.Plug.Static, opts, :get, query, fields) ===
                 request(Plug.Static, opts, :get, query, fields)
      end
    end
  end
end
