Code.require_file("reference_offers.exs", __DIR__)
Code.require_file("catalog_cases.exs", __DIR__)

for {name, router, api, head, offers} <- [
      {Consumer.ReferenceCatalog, Plug.Router, Plug.Conn, Plug.Head, Consumer.ReferenceOffers},
      {Consumer.GeneratedCatalog, Temper.Plug.Router, Temper.Plug.Conn, Temper.Plug.Head,
       Temper.Middleware}
    ] do
  routes =
    quote do
      use unquote(router)
      plug(unquote(head))
      plug(:match)
      plug(:dispatch)

      get "/catalog/:sku" do
        Consumer.Catalog.respond(unquote(api), unquote(offers), var!(conn), var!(sku))
      end

      match _ do
        send_resp(var!(conn), 404, "missing")
      end
    end

  Module.create(name, routes, Macro.Env.location(__ENV__))
end

defmodule Consumer.NegotiationTest do
  use ExUnit.Case, async: true

  defp request(client, router, method, fields) do
    deliver(client, router, method, Enum.map(fields, &{"accept", &1}))
  end

  defp deliver(client, router, method, headers) do
    input = client.conn(method, "/catalog/%CF%80")
    headers = headers ++ input.req_headers
    sent = router.call(%{input | req_headers: headers}, router.init([]))
    client.sent_resp(sent)
  end

  test "only the selected representation can validate a cached catalog response" do
    Enum.reduce(Consumer.CatalogCases.conditional(), %{}, fn
      {method, spec, status, type, bytes}, tags ->
        headers = Consumer.CatalogCases.headers(spec, tags)
        expected = deliver(Plug.Test, Consumer.ReferenceCatalog, method, headers)
        actual = deliver(Temper.Plug.Test, Consumer.GeneratedCatalog, method, headers)
        assert actual === expected, inspect({method, spec, expected, actual})
        assert {^status, fields, body} = actual
        assert body == if(method == :head or status == 304, do: "", else: bytes)
        Consumer.CatalogCases.observe(tags, status, type, fields)
    end)
  end

  test "catalog varies by Accept and HEAD keeps the selected headers without a body" do
    for {method, fields, status, type, bytes} <- Consumer.CatalogCases.requests() do
      expected = request(Plug.Test, Consumer.ReferenceCatalog, method, fields)
      actual = request(Temper.Plug.Test, Consumer.GeneratedCatalog, method, fields)
      assert actual === expected, inspect({method, fields, expected, actual})
      assert {^status, headers, body} = actual
      assert {"vary", "accept"} in headers
      assert {"content-type", type <> "; charset=utf-8"} in headers
      assert body == if(method == :head, do: "", else: bytes)
    end
  end
end
