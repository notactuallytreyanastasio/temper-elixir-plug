# Compile identical application routes against each router and Conn API.
for {name, router} <- [
      {Consumer.ReferenceRoutes, Plug.Router},
      {Consumer.GeneratedRoutes, Temper.Plug.Router}
    ] do
  routes =
    quote do
      use unquote(router)
      plug(:match)
      plug(:dispatch)

      get "/orders/:id" do
        conn = fetch_query_params(var!(conn))

        send_resp(conn, 200, [
          var!(id),
          "|",
          conn.params["id"],
          "|",
          conn.query_params["id"] || ""
        ])
      end

      match "/orders/:id", via: [:put, :patch] do
        send_resp(var!(conn), 202, [var!(conn).method, ":", var!(id)])
      end

      get "/reports/:id.json", host: "api." do
        send_resp(var!(conn), 200, var!(id))
      end

      get "/assets/*parts" do
        send_resp(var!(conn), 200, Enum.join(var!(parts), "|"))
      end

      post "/locale/:code" do
        var!(conn)
        |> put_resp_cookie("locale", var!(code), same_site: "Lax", path: "/", http_only: true)
        |> put_resp_header("location", "/locale")
        |> send_resp(303, "")
      end

      get "/locale" do
        conn = fetch_cookies(var!(conn))
        send_resp(conn, 200, conn.cookies["locale"] || "default")
      end

      delete "/locale" do
        var!(conn) |> delete_resp_cookie("locale", path: "/") |> send_resp(204, "")
      end

      match _ do
        send_resp(var!(conn), 404, "missing")
      end
    end

  Module.create(name, routes, Macro.Env.location(__ENV__))
end

defmodule Consumer.RoutePipelineTest do
  use ExUnit.Case, async: true
  @reference {Plug.Test, Plug.Conn, Plug, Consumer.ReferenceRoutes}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug, Consumer.GeneratedRoutes}

  defp dispatch({client, _, _, router}, input) do
    sent = router.call(input, router.init([]))
    {client.sent_resp(sent), sent}
  end

  defp request({client, _, _, _} = api, method, url) do
    {response, _} = dispatch(api, client.conn(method, url))
    response
  end

  defp compare(method, url) do
    expected = request(@reference, method, url)
    assert request(@generated, method, url) === expected
    expected
  end

  test "route parameters decode exactly once and take precedence over the query" do
    for {segment, decoded} <- [
          {"42", "42"},
          {"a%2Fb", "a/b"},
          {"%252F", "%2F"},
          {"a+b", "a+b"},
          {"%CF%80", "π"},
          {"%20", " "},
          {"%00", <<0>>},
          {"%FF", <<255>>},
          {"%2", "%2"}
        ],
        suffix <- ["", "/"] do
      path = "/orders/" <> segment <> suffix <> "?id=from+query"
      assert {200, _, bytes} = compare(:get, path)
      assert bytes == decoded <> "|" <> decoded <> "|from query"

      for method <- [:put, :patch] do
        assert {202, _, bytes} = compare(method, path)
        assert bytes == String.upcase(to_string(method)) <> ":" <> decoded
      end

      for method <- [:post, :delete, :options, :head] do
        assert {404, _, bytes} = compare(method, path)
        assert bytes == if(method == :head, do: "", else: "missing")
      end
    end
  end

  test "host and suffix constraints, glob boundaries and unmatched routes" do
    for {path, status, body} <- [
          {"https://api.example.org/reports/a%2Fb.json", 200, "a/b"},
          {"https://api.example.org/reports/a%2Ejson", 200, "a"},
          {"https://www.example.org/reports/a.json", 404, "missing"},
          {"https://api.example.org/reports/a.csv", 404, "missing"},
          {"/assets", 200, ""},
          {"/assets//a/%2F/b%20c/", 200, "a|/|b c"},
          {"/orders", 404, "missing"},
          {"/orders/a/b", 404, "missing"},
          {"/missing", 404, "missing"}
        ] do
      assert {^status, _, ^body} = compare(:get, path)
    end
  end

  defp visit({client, _, _, _} = api, origin, code) do
    {redirect, saved} = dispatch(api, client.conn(:post, origin <> "/locale/" <> code))

    next = fn method, previous ->
      input = client.conn(method, origin <> "/locale") |> client.recycle_cookies(previous)
      dispatch(api, input)
    end

    {read, _} = next.(:get, saved)
    {deleted, expired} = next.(:delete, saved)
    {after_delete, _} = next.(:get, expired)
    {redirect, read, deleted, after_delete}
  end

  test "a client follows a redirect, recycles a cookie and observes deletion" do
    for scheme <- ["http", "https"], code <- ["fr", "pt-BR", "zh_Hant"] do
      origin = scheme <> "://app.example.org"
      result = visit(@generated, origin, code)
      assert result === visit(@reference, origin, code)

      assert {{303, headers, ""}, {200, _, ^code}, {204, deletion, ""}, {200, _, "default"}} =
               result

      assert {"location", "/locale"} in headers
      assert {"set-cookie", cookie} = List.keyfind(headers, "set-cookie", 0)
      assert String.contains?(cookie, "secure") == (scheme == "https")
      assert {"set-cookie", expired} = List.keyfind(deletion, "set-cookie", 0)
      assert expired =~ "max-age=0"
    end
  end

  defp secure({client, conn, plug, router}, method, url, forwarded) do
    input = client.conn(method, url)

    input =
      if forwarded, do: conn.put_req_header(input, "x-forwarded-proto", forwarded), else: input

    opts = [
      rewrite_on: [:x_forwarded_proto],
      host: "api.example.org:8443",
      subdomains: true,
      preload: true,
      expires: 600,
      log: false
    ]

    output = plug.run(input, [{Module.concat(plug, SSL), opts}, {router, []}])
    {output.halted, client.sent_resp(output)}
  end

  test "redirect before routing and preserve raw path and query on the HTTPS hop" do
    for {method, path, status} <- [
          {:get, "/orders/a%2Fb?id=x+y&id=%20", 200},
          {:head, "/assets/test", 404},
          {:patch, "/orders/a%2Fb", 202},
          {:post, "/locale/fr", 303},
          {:delete, "/missing", 404}
        ],
        forwarded <- [nil, "http", "https", "https,http"] do
      url = "http://app.example.org" <> path
      result = secure(@generated, method, url, forwarded)
      assert result === secure(@reference, method, url, forwarded)

      delivered =
        if forwarded == "https" do
          result
        else
          redirect = if method in [:get, :head], do: 301, else: 307
          assert {true, {^redirect, headers, ""}} = result
          refute List.keymember?(headers, "set-cookie", 0)
          assert {"location", location} = List.keyfind(headers, "location", 0)
          assert location == "https://api.example.org:8443" <> path
          follow = secure(@generated, method, location, nil)
          assert follow === secure(@reference, method, location, nil)
          follow
        end

      assert {false, {^status, headers, _}} = delivered
      assert {"strict-transport-security", "max-age=600; preload; includeSubDomains"} in headers
    end
  end
end
