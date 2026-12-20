defmodule Consumer.DebuggerTest do
  use ExUnit.Case, async: true
  alias Temper.Middleware
  alias Temper.Plug.{Conn, Debugger, Test}

  test "MFA resolution matches Plug for existing atoms, large arities and malformed references" do
    captures =
      for module <- [
            "Plug.Conn",
            "Elixir.List",
            "MissingDebuggerModule",
            "",
            "List.",
            "Kernel",
            ".String",
            "String",
            "String..Nested"
          ],
          member <- [
            "send_resp",
            "first",
            "upcase",
            "",
            "is_nil",
            "unknown_member",
            "inspect",
            "=="
          ],
          arity <- ["0", "", "1", "+3", "-8", "99999999999999999999", "2x", "2/", " 1", "１"] do
        "#{module}.#{member}/#{arity}"
      end

    for capture <- [
          "Elixir.Plug.Conn.send_resp/3",
          "send_resp/1",
          "List.first",
          "",
          nil,
          42 | captures
        ] do
      assert Debugger.get_mfa(capture) == Plug.Debugger.get_mfa(capture), inspect(capture)
    end
  end

  test "neither unknown module nor unknown function names create atoms" do
    suffix = Integer.to_string(System.unique_integer([:positive]))
    module = "MissingDebuggerModule" <> suffix
    function = "missing_debugger_member_" <> suffix
    assert :error = Debugger.get_mfa(module <> ".send_resp/3")
    assert :error = Debugger.get_mfa("Plug.Conn." <> function <> "/3")
    assert_raise ArgumentError, fn -> String.to_existing_atom("Elixir." <> module) end
    assert_raise ArgumentError, fn -> String.to_existing_atom(function) end
  end

  test "only documented references are linked and surrounding text stays escaped" do
    conn = Test.conn(:get, "/") |> Conn.put_req_header("accept", "text/html")

    reason =
      RuntimeError.exception(
        "<before> `Plug.Conn.send_resp/3` & `Plug.Conn.send_resp/99` <after>"
      )

    rendered = Debugger.render(conn, 500, :error, reason, [], [])

    assert rendered.resp_body =~
             ~r|&lt;before&gt; <a href="https://hexdocs.pm/plug/[^"]+/Plug.Conn.html#send_resp/3" target="_blank">`Plug.Conn.send_resp/3`</a> &amp; `Plug.Conn.send_resp/99` &lt;after&gt;|

    refute rendered.resp_body =~ "<before>"
    refute rendered.resp_body =~ "#send_resp/99"
  end

  defp render_frames(stack) do
    conn = Test.conn(:get, "/") |> Conn.put_req_header("accept", "text/html")

    Debugger.render(conn, 500, :error, RuntimeError.exception("example"), stack, otp_app: :plug).resp_body
  end

  @tag :tmp_dir
  test "frames highlight the chosen line and escape only the requested source window", %{
    tmp_dir: dir
  } do
    file = Path.join(dir, "sample.ex")
    File.write!(file, Enum.map_join(1..15, "\n", fn i -> "  <row #{i}>" end))
    body = render_frames([{Plug.Conn, :send_resp, [:conn, 200, "ok"], file: file, line: 8}])
    assert body =~ ~s(<span class="info">Plug.Conn.send_resp/3</span>)
    assert body =~ ~s(<span class="app">plug</span>)
    assert body =~ ~s(<span class="line -highlight"><span class="ln">8</span>)
    assert body =~ "Plug.Conn.html#send_resp/3"
    assert length(Regex.scan(~r/<span class="ln">/, body)) == 11
    for i <- 3..13, do: assert(body =~ "  &lt;row #{i}&gt;")
    refute body =~ "<row "
    refute body =~ "&lt;row 14&gt;"
  end

  @tag :tmp_dir
  test "frames handle a short file without a trailing newline", %{tmp_dir: dir} do
    file = Path.join(dir, "short.ex")
    File.write!(file, "first\n  final")
    body = render_frames([{__MODULE__, :sample, 1, file: file, line: 2}])
    assert body =~ ~s(<span class="code">  final</span>)
    assert length(Regex.scan(~r/<span class="ln">/, body)) == 2
  end

  test "missing source still shows frame metadata and supports anonymous frames" do
    body =
      render_frames([
        {MissingFrameSource, :sample, 2, file: "missing<file>.ex", line: 3},
        {fn x -> x end, 1, []}
      ])

    assert body =~ "missing&lt;file&gt;.ex"
    assert body =~ ~s(<span class="line">:3</span>)
    assert body =~ "nofile"
    refute body =~ ~s(<span class="ln">)
  end

  defmodule ReferenceEndpoint do
    use Plug.Debugger
    def call(_, fail), do: fail.()
  end

  defmodule GeneratedEndpoint do
    use Temper.Plug.Debugger
    def call(_, fail), do: fail.()
  end

  defmodule QueueError do
    defexception message: "queue <full>", plug_status: :too_many_requests
  end

  @tag :capture_log
  test "endpoint selects status, delivers once and propagates the normalized failure" do
    stack = [{Map, :fetch!, [%{}, :job], file: ~c"jobs.ex", line: 8}]
    failure = %QueueError{}

    for {kind, reason, status} <- [
          {:error, failure, 429},
          {:error, :badarg, 500},
          {:throw, {:retry, failure}, 500},
          {:exit, {:shutdown, {:failed_to_start_child, :jobs, {failure, stack}}}, 500}
        ],
        accept <- ["text/html", "text/plain"],
        sent <- [false, true] do
      normalized = Exception.normalize(kind, reason, stack)

      run = fn test, conn_api, endpoint ->
        conn = %{test.conn(:post, "/jobs") | req_headers: [{"accept", accept}]}

        fail = fn ->
          if sent, do: conn_api.send_resp(conn, 202, "queued")
          # Give both endpoints identical frames, including the original arguments.
          :erlang.raise(kind, reason, stack)
        end

        try do
          endpoint.call(conn, fail)
          flunk("endpoint swallowed the failure")
        catch
          ^kind, ^normalized -> assert __STACKTRACE__ == stack
        end

        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
        test.sent_resp(conn)
      end

      expected = run.(Plug.Test, Plug.Conn, ReferenceEndpoint)

      if sent do
        assert {202, _, "queued"} = expected
      else
        assert {^status, _, _} = expected
      end

      assert run.(Test, Conn, GeneratedEndpoint) == expected
    end
  end

  @tag :capture_log
  test "wrapped errors render from the updated connection and respect callback failures" do
    stack = [{Map, :fetch!, [%{}, :job], file: ~c"jobs.ex", line: 8}]

    for accept <- ["text/html", "text/plain"], interrupt <- [false, true] do
      run = fn test, api, endpoint ->
        input = test.conn(:get, "/jobs")
        wrapper = Module.concat(api, WrapperError)

        fail = fn ->
          updated =
            input
            |> api.put_req_header("accept", accept)
            |> api.put_resp_header("x-stage", "wrapped")
            |> api.register_before_send(fn conn ->
              send(self(), {:before, :first, conn.status})
              api.put_resp_header(conn, "x-final", "yes")
            end)
            |> api.register_before_send(fn conn ->
              send(self(), {:before, :second, conn.status})
              if interrupt, do: raise("delivery interrupted")
              conn
            end)

          wrapper.reraise(updated, :error, %QueueError{}, stack)
        end

        if interrupt do
          assert_raise RuntimeError, "delivery interrupted", fn -> endpoint.call(input, fail) end
          assert_received {:before, :second, 429}
          refute_received {:before, _, _}
          refute_received {:plug_conn, :sent}
          assert_raise RuntimeError, ~r/no sent response/, fn -> test.sent_resp(input) end
          :interrupted
        else
          assert_raise QueueError, fn -> endpoint.call(input, fail) end

          for expected <- [:second, :first] do
            assert_received {:before, actual, 429}
            assert actual == expected
          end

          refute_received {:before, _, _}
          assert_received {:plug_conn, :sent}
          refute_received {:plug_conn, :sent}
          {429, headers, _} = response = test.sent_resp(input)
          assert {"x-stage", "wrapped"} in headers
          assert {"x-final", "yes"} in headers
          response
        end
      end

      expected = run.(Plug.Test, Plug.Conn, ReferenceEndpoint)
      assert run.(Test, Conn, GeneratedEndpoint) == expected
    end
  end

  defmodule Endpoint do
    use Temper.Plug.Debugger, style: [primary: "#c0ffee"], banner: {__MODULE__, :banner, []}

    def banner(_, status, _, _, _), do: "<strong>#{status}</strong>"

    def call(conn, :sent) do
      Conn.send_resp(conn, 201, "delivered")
      raise "after send"
    end

    def call(conn, :wrapped) do
      raise Temper.Plug.Conn.WrapperError,
        conn: conn,
        kind: :error,
        reason: Consumer.CustomError.exception([]),
        stack: []
    end

    def call(_, :throw), do: throw(:original)
    def call(conn, :ok), do: conn
  end

  @action_path "/__plug__/debugger/action"
  @fixture String.duplicate("debugger-fixture", 5)

  defp action_request(form) do
    Test.conn(:post, @action_path, URI.encode_query(form))
    |> Conn.put_req_header("content-type", "application/x-www-form-urlencoded")
    |> Map.replace!(:secret_key_base, @fixture)
  end

  test "generated HTML submits a signed action through the URL-encoded parser exactly once" do
    conn =
      Test.conn(:get, "/jobs?x=1&y=2")
      |> Conn.put_req_header("accept", "text/html")
      |> Map.replace!(:secret_key_base, @fixture)

    page = Debugger.render(conn, 409, :error, %Consumer.ActionError{}, [], [])
    assert page.resp_body =~ "Retry &lt;job&gt;"
    assert page.resp_body =~ ~s(name="last_path" value="/jobs?x=1&amp;y=2")
    [_, token] = Regex.run(~r/name="encoded_handler" value="([^"]+)"/, page.resp_body)
    refute_received :retried

    request = action_request(%{"encoded_handler" => token, "last_path" => "/jobs?x=1&y=2"})
    sent = Endpoint.call(request, :ok)
    assert sent.halted
    assert_received :retried
    refute_received :retried
    assert {302, headers, ""} = Test.sent_resp(sent)
    assert {"location", "/jobs?x=1&y=2"} in headers
  end

  test "generated action tokens interoperate with Plug and default to the root path" do
    conn = %{Test.conn(:get, "/") | secret_key_base: @fixture}

    [%{encoded_handler: token}] =
      Debugger.encoded_actions_for_exception(%Consumer.LegacyError{}, conn)

    assert {:ok, {IO, :puts, ["retry"]}} =
             Plug.Crypto.verify(@fixture, "plug-debugger-actions", token)

    assert Debugger.encoded_actions_for_exception(%Consumer.CustomError{}, conn) == []

    token =
      Plug.Crypto.sign(
        @fixture,
        "plug-debugger-actions",
        {Process, :send, [self(), :retried, []]}
      )

    sent = Debugger.run_action(action_request(%{"encoded_handler" => token}))
    assert_received :retried
    assert sent.halted
    assert Conn.get_resp_header(sent, "location") == ["/"]
  end

  test "missing or invalid actions are rejected and unrelated routes still reach the endpoint" do
    for fields <- [%{}, %{"encoded_handler" => "invalid"}] do
      assert_raise RuntimeError, "could not run Plug.Debugger action", fn ->
        Debugger.run_action(action_request(fields))
      end
    end

    refute_received :retried

    for conn <- [Test.conn(:get, @action_path), Test.conn(:post, "/elsewhere")] do
      assert Endpoint.call(conn, :ok) == conn
    end
  end

  test "generated dispatch preserves an existing host wrapper and its stack" do
    stack = [{Endpoint, :call, 2, [file: ~c"endpoint.ex", line: 17]}]
    conn = Test.conn(:get, "/wrapped")

    original = %Plug.Conn.WrapperError{
      conn: conn,
      kind: :error,
      reason: RuntimeError.exception("wrapped"),
      stack: stack
    }

    try do
      Conn.WrapperError.reraise(conn, :error, original, [])
      flunk("expected an exception")
    rescue
      error in Plug.Conn.WrapperError ->
        assert error == original
        assert __STACKTRACE__ == stack
    end
  end

  test "an already-sent response keeps its notification and original body" do
    conn = Test.conn(:get, "/sent")
    assert Endpoint.call(conn, :ok) == conn
    assert_raise RuntimeError, "after send", fn -> Endpoint.call(conn, :sent) end
    assert_received {:plug_conn, :sent}
    refute_received {:plug_conn, :sent}
    assert {201, _, "delivered"} = Test.sent_resp(conn)
  end

  test "wrapped errors use the generated protocol, original reason and escaped HTML" do
    conn =
      Test.conn(:get, "/oops?x=<tag>")
      |> Conn.put_req_header("accept", "text/html")
      |> Conn.put_resp_header("content-security-policy", "default-src 'self'")
      |> Test.init_test_session(%{"key" => "<session>"})

    assert_raise Consumer.CustomError, fn -> Endpoint.call(conn, :wrapped) end
    {422, headers, body} = Test.sent_resp(conn)
    refute List.keymember?(headers, "content-security-policy", 0)
    assert body =~ "<strong>422</strong>"
    assert body =~ "color: #c0ffee"
    assert body =~ "&lt;tag&gt;"
    assert body =~ "&lt;session&gt;"
    refute body =~ "<session>"
  end

  test "throws keep their value and Markdown retains the response policy" do
    conn =
      Test.conn(:get, "/throw?q=%{") |> Conn.put_resp_header("content-security-policy", "keep")

    assert catch_throw(Endpoint.call(conn, :throw)) == :original
    {500, headers, body} = Test.sent_resp(conn)
    assert {"content-security-policy", "keep"} in headers
    assert body =~ "# unhandled throw at GET /throw"
    assert body =~ ":original"
  end

  test "Markdown and complete HTML match Plug.Debugger byte for byte" do
    for accept <- [
          [],
          ["text/plain"],
          ["*/*"],
          ["text/*"],
          ["text/html;q=0"],
          ["TEXT/HTML"],
          ["application/json", "text/html"],
          ["text/html", "text/plain"]
        ],
        url <- ["http://example.org/", "https://example.org:444/foo?a=b&c=d"] do
      headers = [{"z", "2"} | Enum.map(accept, &{"accept", &1})] ++ [{"a", "1"}]
      conn = %{Test.conn(:get, url) | req_headers: headers}
      reference = %{Plug.Test.conn(:get, url) | req_headers: headers}
      reason = RuntimeError.exception("one <two> & 'three'\nαβ")
      Plug.Debugger.render(reference, 500, :error, reason, [], [])
      {500, fields, body} = Plug.Test.sent_resp(reference)

      Debugger.render(conn, 500, :error, reason, [], [])
      {500, actual_fields, actual_body} = Test.sent_resp(conn)
      assert actual_fields == fields

      assert actual_body == body
    end
  end

  test "exceptions, structured throws and nested exits match Plug in HTML and Markdown" do
    stack = [{Map, :fetch!, [%{}, :job], file: ~c"jobs.ex", line: 8}]
    failure = KeyError.exception(key: :job, term: %{"<queue>" => []})

    for {kind, reason, status} <- [
          {:error, failure, 500},
          {:error, ArgumentError.exception("bad <input> & α"), 400},
          {:error, MatchError.exception(term: {:error, <<0, 255>>}), 500},
          {:throw, {:retry, %{attempt: 2, queue: "<queue>"}}, 409},
          {:exit, {:shutdown, {:failed_to_start_child, :jobs, {failure, stack}}}, 503},
          {:exit, {:timeout, {GenServer, :call, [:jobs, :next, 5000]}}, 504}
        ],
        accept <- ["text/html", "text/plain"] do
      render = fn test, debugger ->
        conn = %{test.conn(:post, "/jobs?attempt=2") | req_headers: [{"accept", accept}]}
        debugger.render(conn, status, kind, reason, stack, [])
        test.sent_resp(conn)
      end

      {^status, headers, body} = render.(Plug.Test, Plug.Debugger)
      assert render.(Test, Debugger) == {status, headers, body}
    end
  end

  @tag :tmp_dir
  test "full HTML includes styles, session, source and clause diagnostics", %{tmp_dir: dir} do
    source = Path.join(dir, "sample.ex")
    File.write!(source, "  first\n  <second> & third\n")

    stack = [
      {String, :upcase, [42], file: source, line: 2},
      {Consumer.DebuggerClauses, :choose, [3, 0], file: source, line: 1}
    ]

    url = "https://example.org:444/jobs?q=%3Ctest%3E"
    reason = RuntimeError.exception("Expected `Plug.Conn.send_resp/3` and <text>")

    for style <- [[], [primary: "#c0ffee", logo: nil], [dark: [primary: "#ffeedd"]]] do
      opts = [style: style, otp_app: :elixir, banner: {Endpoint, :banner, []}]

      render = fn test, debugger ->
        conn =
          test.conn(:get, url)
          |> Map.put(:req_headers, [{"accept", "text/html"}, {"x-note", "<value>"}])
          |> test.init_test_session(%{"s" => "<session>"})

        debugger.render(conn, 500, :error, reason, stack, opts)
        test.sent_resp(conn)
      end

      {500, fields, body} = render.(Plug.Test, Plug.Debugger)
      {500, actual_fields, actual_body} = render.(Test, Debugger)
      assert actual_fields == fields
      assert actual_body == body
      assert actual_body =~ "Attempted function clauses (showing 10 out of 12)"
      assert actual_body =~ ~s(<i class="green">3</i>)
      assert actual_body =~ ~s(<i class="red">x &gt; 0</i>)
      refute actual_body =~ ~s(<i class="red">11</i>)
      assert actual_body =~ "Called with 1 arguments"
      assert actual_body =~ "&lt;second&gt; &amp; third"
      assert actual_body =~ "&lt;session&gt;"
      assert actual_body =~ "&lt;value&gt;"
    end
  end

  test "style overrides cannot close the style element" do
    conn = Test.conn(:get, "/") |> Conn.put_req_header("accept", "text/html")
    opts = [style: [primary: "</style><tag>", dark: [accent: "</style><dark>"]]]
    page = Debugger.render(conn, 500, :error, RuntimeError.exception("oops"), [], opts)
    refute page.resp_body =~ "</style><tag>"
    refute page.resp_body =~ "</style><dark>"
    assert page.resp_body =~ ~S(\3c /style>\3c tag>)
    assert page.resp_body =~ ~S(\3c /style>\3c dark>)
  end

  test "debugger resolves status before checking sent and logs after rendering" do
    for {error, sent, expected} <- [
          {true, true, [:status, :sent, {:log, 403}]},
          {true, false, [:status, :sent, {:render, 403}, {:log, 403}]},
          {false, false, [:sent, {:render, 500}]},
          {false, true, [:sent]}
        ] do
      record = fn event -> send(self(), {:event, event}) end

      Middleware.debugger_catch(
        error,
        fn ->
          record.(:status)
          403
        end,
        fn ->
          record.(:sent)
          sent
        end,
        &record.({:render, &1}),
        &record.({:log, &1})
      )

      for event <- expected do
        assert_received {:event, actual}
        assert actual == event
      end

      refute_received {:event, _}
    end
  end
end

# PLUG_EDITOR is global to this VM.
defmodule Consumer.DebuggerEditorTest do
  use ExUnit.Case, async: false
  @moduletag :tmp_dir

  setup do
    original = System.get_env("PLUG_EDITOR")
    on_exit(fn -> editor(original) end)
  end

  defp editor(nil), do: System.delete_env("PLUG_EDITOR")
  defp editor(value), do: System.put_env("PLUG_EDITOR", value)

  defp render(test, debugger, stack) do
    input = test.conn(:get, "/jobs")
    conn = %{input | req_headers: [{"accept", "text/html"}]}
    debugger.render(conn, 500, :error, RuntimeError.exception("job failed"), stack, [])
    test.sent_resp(conn)
  end

  test "editor links and source excerpts match across missing and available files", %{
    tmp_dir: dir
  } do
    file = Path.relative_to_cwd(Path.join(dir, "π source.ex"))
    File.write!(file, "first\n<second>\nthird\n")
    missing = file <> ".missing"

    for template <- [
          nil,
          "editor://open?path=__FILE__&line=__LINE__",
          "editor://root/__RELATIVEFILE__:__LINE__"
        ],
        {location, excerpt} <- [
          {[file: file, line: 2], true},
          {[file: missing, line: 3], false},
          {[file: file, line: 100], false},
          {[], false}
        ] do
      editor(template)
      stack = [{Consumer.NoSource, :perform, 1, location}]
      expected = render(Plug.Test, Plug.Debugger, stack)
      actual = render(Temper.Plug.Test, Temper.Plug.Debugger, stack)
      assert actual === expected
      assert {500, _, page} = actual
      assert page =~ "&lt;second&gt;" == excerpt
      assert page =~ "No code available." == not excerpt
      assert page =~ "href=\"editor://" == is_binary(template)

      if template && excerpt do
        assert page =~ "%CF%80%20source.ex"
        if template =~ "__FILE__", do: assert(page =~ "&amp;line=2")
      end
    end
  end

  test "line zero highlights the last available line of the first five", %{tmp_dir: dir} do
    editor(nil)
    file = Path.join(dir, "generated.ex")

    for size <- [0, 1, 3, 5, 8] do
      File.write!(file, Enum.map_join(1..size//1, "\n", &"row #{&1}"))
      stack = [{Consumer.NoSource, :perform, 1, file: file, line: 0}]
      expected = render(Plug.Test, Plug.Debugger, stack)
      actual = render(Temper.Plug.Test, Temper.Plug.Debugger, stack)
      assert actual === expected
      assert {500, _, page} = actual

      if size == 0 do
        assert page =~ "No code available."
      else
        assert page =~
                 ~s(<span class="line -highlight"><span class="ln">0</span><span class="code">row #{min(size, 5)}</span>)

        refute page =~ "row 6"
      end
    end
  end
end
