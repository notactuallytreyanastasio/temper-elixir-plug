Code.require_file("proxy_inputs.exs", __DIR__)

defmodule Consumer.MountedPipelineTest do
  use ExUnit.Case, async: true

  @reference {Plug, Plug.Test, Plug.Conn, Plug.SSL}
  @generated {Temper.Plug, Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.SSL}
  @rules [:x_forwarded_host, :x_forwarded_proto, :x_forwarded_port, :x_forwarded_for]
  @edge [{"x-forwarded-host", "shop.example.org"}, {"x-forwarded-for", "192.0.2.17, 192.0.2.1"}]
  @secure [{"x-forwarded-proto", "https"} | @edge]

  defp snapshot(c, api), do: {c.script_name, c.path_info, api.request_url(c)}

  # The outer target is a module, and the inner one is a function.
  def call(c, {plug, api}) do
    result =
      c
      |> api.assign(:outer, snapshot(c, api))
      |> plug.forward(tl(c.path_info), {__MODULE__, :report}, api)

    api.assign(result, :restored, snapshot(result, api))
  end

  def report(c, api) do
    c
    |> api.assign(:inner, snapshot(c, api))
    |> api.register_before_send(fn pending ->
      api.assign(pending, :delivery, snapshot(pending, api))
    end)
    |> api.send_resp(200, [c.method, " ", api.request_url(c)])
    |> api.halt()
  end

  defp request({plug, test, api, ssl}, method, url, headers, rules) do
    input = test.conn(method, url)
    input = %{input | req_headers: headers}
    mount = fn c -> plug.forward(c, tl(c.path_info), __MODULE__, {plug, api}) end
    ssl_opts = [rewrite_on: rules, log: false, expires: 600]
    output = plug.run(input, [{ssl, ssl_opts}, mount, fn _ -> flunk("continued past halt") end])
    assert output.halted
    assert output.script_name == []
    assert output.path_info == input.path_info
    {test.sent_resp(output), output.assigns, api.request_url(output), output.remote_ip}
  end

  defp compare(method, url, headers, rules) do
    expected = request(@reference, method, url, headers, rules)
    actual = request(@generated, method, url, headers, rules)
    assert actual === expected
    actual
  end

  defp delivered({{200, fields, body}, assigns, url, ip}, method, expected, parts, hsts) do
    assert url == expected
    assert ip == {192, 0, 2, 17}
    assert assigns.outer == {["shop"], ["v2" | parts], url}
    assert assigns.inner == {["shop", "v2"], parts, url}
    assert assigns.delivery == assigns.inner
    assert assigns.restored == assigns.outer

    assert body ==
             if(method == :head, do: "", else: String.upcase(to_string(method)) <> " " <> url)

    assert {"strict-transport-security", "max-age=600"} in fields == hsts
    refute List.keymember?(fields, "location", 0)
  end

  test "proxy chains and malformed values preserve the expected request origin" do
    for scheme <- [:http, :https],
        {mount, headers, status, origin, client} <- Consumer.ProxyInputs.chains(scheme, :test),
        method <- [:get, :head] do
      path = "/#{mount}/v2/a%2Fb?x=a+b"
      rules = if mount == "edge", do: @rules, else: []

      {{^status, fields, body}, assigns, url, ip} =
        compare(method, "#{scheme}://internal.example" <> path, headers, rules)

      assert List.to_string(:inet.ntoa(ip)) == client

      if status == 301 do
        assert {"location", origin <> path} in fields
        refute List.keymember?(fields, "strict-transport-security", 0)
        assert assigns == %{}
        assert body == ""
      else
        assert url == origin <> path
        assert assigns.delivery == {[mount, "v2"], ["a%2Fb"], url}
        assert {"strict-transport-security", "max-age=600"} in fields
        assert body == if(method == :get, do: "GET " <> url, else: "")
      end
    end
  end

  def exclude_host(host, decision) do
    send(self(), {:ssl_event, {:exclude, host}})
    if decision == :fail, do: raise("exclusion failed"), else: decision
  end

  def resolve_host(value) do
    send(self(), {:ssl_event, :resolve})
    if value == :fail, do: raise("resolution failed"), else: value
  end

  defp events(acc \\ []) do
    receive do
      {:ssl_event, event} -> events([event | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp ssl_run({_, test, api, ssl}, host, scheme, options) do
    input = test.conn(:post, "http://internal.example/upload/a%2Fb?x=a+b&x=%20")
    request = %{input | req_headers: [{"x-forwarded-host", host}, {"x-forwarded-proto", scheme}]}

    pending =
      api.register_before_send(request, fn conn ->
        send(self(), {:ssl_event, {:send, conn.status}})
        conn
      end)

    opts = ssl.init([rewrite_on: @rules, log: false, expires: 60] ++ options)

    result =
      try do
        ssl.call(pending, opts)
      rescue
        e in RuntimeError -> {:error, e.message}
      end

    case result do
      %{halted: true} ->
        assert_received {:plug_conn, :sent}
        assert {307, fields, ""} = test.sent_resp(request)
        refute List.keymember?(fields, "strict-transport-security", 0)
        {"location", url} = List.keyfind(fields, "location", 0)
        {:redirect, url, events()}

      other ->
        refute_received {:plug_conn, :sent}
        assert_raise RuntimeError, ~r/no sent response/, fn -> test.sent_resp(request) end

        case other do
          {:error, message} ->
            {:error, message, events()}

          %{host: ^host, halted: false} ->
            {:continue, api.get_resp_header(other, "strict-transport-security"), events()}
        end
    end
  end

  defp ssl_compare(host, scheme, options) do
    expected = ssl_run(@reference, host, scheme, options)
    assert ssl_run(@generated, host, scheme, options) === expected
    expected
  end

  test "SSL exclusions compare the rewritten host exactly before HSTS or redirection" do
    for {host, options, excluded} <- [
          {"localhost", [], true},
          {"localhost", [exclude: []], false},
          {"localhost", [exclude: [:localhost, nil, 0]], false},
          {"localhost", [exclude: [nil, :other, "localhost", 1]], true},
          {"shop.example", [exclude: ["internal.example", "SHOP.example"]], false},
          {"SHOP.example", [exclude: ["SHOP.example"]], true}
        ] do
      http = ssl_compare(host, "http", options)
      https = ssl_compare(host, "https", options ++ [preload: true, subdomains: true])

      if excluded do
        assert http == {:continue, [], []}
        assert https == {:continue, [], []}
      else
        assert http == {:redirect, "https://#{host}/upload/a%2Fb?x=a+b&x=%20", [{:send, 307}]}
        assert https == {:continue, ["max-age=60; preload; includeSubDomains"], []}
      end
    end
  end

  test "exclusion and redirect callbacks stay lazy and fail before sending" do
    host = "shop.example"
    checked = {:exclude, host}

    for {scheme, decision, resolver, outcome} <- [
          {"http", :skip, :fail, {:continue, [], [checked]}},
          {"https", nil, :fail, {:continue, ["max-age=60"], [checked]}},
          {"http", :fail, :fail, {:error, "exclusion failed", [checked]}},
          {"http", false, :fail, {:error, "resolution failed", [checked, :resolve]}},
          {"http", false, nil,
           {:redirect, "https://shop.example/upload/a%2Fb?x=a+b&x=%20",
            [checked, :resolve, {:send, 307}]}},
          {"http", false, {__MODULE__, :resolve_host, ["cdn.example:8443"]},
           {:redirect, "https://cdn.example:8443/upload/a%2Fb?x=a+b&x=%20",
            [checked, :resolve, :resolve, {:send, 307}]}}
        ] do
      opts = [
        exclude: {__MODULE__, :exclude_host, [decision]},
        host: {__MODULE__, :resolve_host, [resolver]}
      ]

      assert ssl_compare(host, scheme, opts) == outcome
    end

    assert ssl_compare(host, "https", hsts: false) == {:continue, [], []}
  end

  @paths [
    {"/shop/v2/", []},
    {"/shop/v2/orders/a%2Fb?q=a+b&q=a%20b", ["orders", "a%2Fb"]},
    {"/shop/v2//%CF%80/report.json/?tag=%26%3D", ["%CF%80", "report.json"]}
  ]

  test "rewritten request URLs stay absolute through both mounts and their callbacks" do
    for method <- [:get, :head, :post, :patch],
        {path, parts} <- @paths,
        {headers, rules, origin, hsts} <- [
          {@secure, @rules, "https://shop.example.org", true},
          {[{"x-forwarded-port", "8443"} | @secure], @rules, "https://shop.example.org:8443",
           true},
          {[{"x-forwarded-port", "80"} | @secure], @rules, "https://shop.example.org:80", true},
          {[{"x-forwarded-port", "80"} | @secure], Enum.reverse(@rules),
           "https://shop.example.org", true},
          {[{"x-local-host", "localhost"} | @edge], [{:host, "x-local-host"}, :x_forwarded_for],
           "http://localhost", false}
        ] do
      result = compare(method, "http://internal.example" <> path, headers, rules)
      delivered(result, method, origin <> path, parts, hsts)
    end
  end

  test "SSL redirects halt before mounting and clients follow the original encoded path" do
    for method <- [:get, :head, :post, :patch],
        {path, parts} <- @paths,
        headers <- [@edge, [{"x-forwarded-proto", "http"} | @edge]] do
      result = compare(method, "http://internal.example" <> path, headers, @rules)
      assert {{status, fields, ""}, assigns, original, {192, 0, 2, 17}} = result
      assert original == "http://shop.example.org" <> path
      assert status == if(method in [:get, :head], do: 301, else: 307)
      assert assigns == %{}
      assert {"location", location} = List.keyfind(fields, "location", 0)
      assert location == "https://shop.example.org" <> path
      refute List.keymember?(fields, "strict-transport-security", 0)
      follow = compare(method, location, @edge, @rules)
      delivered(follow, method, location, parts, true)
    end
  end
end
