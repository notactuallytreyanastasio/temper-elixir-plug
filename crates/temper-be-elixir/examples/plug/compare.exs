unless Code.ensure_loaded?(Plug.Conn), do: Mix.install([{:plug, "1.18.1"}])
Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
Code.require_file("temper.out/elixir/middleware/lib/bindings.ex", __DIR__)

defmodule Pipeline do
  use Plug.Builder
  plug(Temper.Plug.Head)
  plug(Plug.Parsers, parsers: [:urlencoded])
  plug(Temper.Plug.MethodOverride)
  plug(:finish)

  defp finish(conn, _opts), do: Plug.Conn.send_resp(conn, 200, conn.method)
end

defmodule ReferencePipeline do
  use Plug.Builder
  plug(Plug.Head)
  plug(Plug.Parsers, parsers: [:urlencoded])
  plug(Plug.MethodOverride)
  plug(:finish)

  defp finish(conn, _opts), do: Plug.Conn.send_resp(conn, 200, conn.method)
end

ExUnit.start()

defmodule PlugParityTest do
  use ExUnit.Case, async: true
  import Plug.Test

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

  test "real Plug.Builder dispatch and response adapter" do
    for {method, expected, body} <- [
          {:head, "GET", ""},
          {:get, "GET", "GET"},
          {:post, "PATCH", "PATCH"}
        ] do
      run = fn pipeline ->
        input =
          conn(method, "/", "_method=pAtCh")
          |> Plug.Conn.put_req_header("content-type", "application/x-www-form-urlencoded")

        output = pipeline.call(input, pipeline.init([]))
        {output.method, output.state, sent_resp(output)}
      end

      actual = run.(Pipeline)
      assert actual === run.(ReferencePipeline)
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

  test "header lists preserve order and discard only empty elements" do
    values = ["", " ", "\t", "\r\n", "a", "a b", "é", "text/plain", "a\r\n", "🐙"]

    for a <- values, b <- values, c <- values do
      text = a <> "," <> b <> ", " <> c
      assert Temper.Middleware.list(text) === Plug.Conn.Utils.list(text), inspect(text)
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
