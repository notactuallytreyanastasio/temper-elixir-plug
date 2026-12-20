defmodule Consumer.DebuggerTest do
  use ExUnit.Case, async: true
  alias Temper.Middleware
  alias Temper.Plug.{Conn, Debugger, Test}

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

  test "Markdown body and HTML copy match Plug.Debugger byte for byte" do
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

      if {"content-type", "text/html; charset=utf-8"} in fields do
        [_, copy] = Regex.run(~r/role="copy-contents">(.*?)<\/textarea>/s, body)
        assert [_, ^copy] = Regex.run(~r/role="copy-contents">(.*?)<\/textarea>/s, actual_body)
      else
        assert {"content-type", "text/markdown; charset=utf-8"} in fields
        assert actual_body == body
      end
    end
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
