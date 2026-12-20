Code.require_file("reference_offers.exs", __DIR__)
Code.require_file("catalog_cases.exs", __DIR__)

for {name, router, head, offers} <- [
      {Consumer.ReferenceCatalog, Plug.Router, Plug.Head, Consumer.ReferenceOffers},
      {Consumer.GeneratedCatalog, Temper.Plug.Router, Temper.Plug.Head, Temper.Middleware}
    ] do
  routes =
    quote do
      use unquote(router)
      plug(unquote(head))
      plug(:match)
      plug(:dispatch)

      get "/catalog/:sku" do
        headers = get_req_header(var!(conn), "accept")
        {status, type, body} = Consumer.Catalog.select(unquote(offers), headers, var!(sku))

        var!(conn)
        |> put_resp_header("vary", "accept")
        |> put_resp_content_type(type)
        |> send_resp(status, body)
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
    input = client.conn(method, "/catalog/%CF%80")
    headers = Enum.map(fields, &{"accept", &1}) ++ input.req_headers
    sent = router.call(%{input | req_headers: headers}, router.init([]))
    client.sent_resp(sent)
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
