defmodule Consumer.DebuggerTest do
  use ExUnit.Case, async: true
  alias Temper.Middleware
  alias Temper.Plug.{Conn, Test}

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

      html = Middleware.debugger_html(Conn.get_req_header(conn, "accept"))

      markdown =
        Middleware.debugger_markdown(
          "RuntimeError",
          conn.method,
          conn.request_path,
          Exception.format(:error, reason, []),
          inspect(Conn.fetch_query_params(conn).params),
          "#{conn.scheme}://#{conn.host}:#{conn.port}",
          conn.query_string,
          Enum.sort(conn.req_headers),
          "nil",
          not html
        )

      if html do
        assert {"content-type", "text/html; charset=utf-8"} in fields
        [_, copy] = Regex.run(~r/role="copy-contents">(.*?)<\/textarea>/s, body)
        assert copy == Temper.Plug.HTML.html_escape(markdown)
      else
        assert {"content-type", "text/markdown; charset=utf-8"} in fields
        assert body == markdown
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
