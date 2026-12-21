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
