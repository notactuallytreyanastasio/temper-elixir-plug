defmodule Consumer.ReferenceOffers do
  alias Plug.Conn.Utils

  def offer_quality([], _, _), do: 1000

  def offer_quality(headers, major, minor) do
    ranges =
      for header <- headers,
          item <- Utils.list(header),
          {:ok, type, sub, fields} <- [Utils.media_type(item)],
          type in ["*", major],
          sub in ["*", minor] do
        {type <> "/" <> sub, Map.get(fields, "q", "1")}
      end

    [major <> "/" <> minor, major <> "/*", "*/*"]
    |> Enum.find_value(&List.keyfind(ranges, &1, 0))
    |> case do
      nil ->
        0

      {_, value} ->
        cond do
          Regex.match?(~r/\A1(?:\.0{0,3})?\z/, value) ->
            1000

          Regex.match?(~r/\A0\.[0-9]{0,3}\z/, value) ->
            "0." <> digits = value
            digits |> String.pad_trailing(3, "0") |> String.to_integer()

          true ->
            0
        end
    end
  end
end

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
        json = unquote(offers).offer_quality(headers, "application", "json")
        text = unquote(offers).offer_quality(headers, "text", "plain")

        {status, type, body} =
          cond do
            json == 0 and text == 0 -> {406, "text/plain", "not acceptable"}
            text > json -> {200, "text/plain", var!(sku)}
            true -> {200, "application/json", JSON.encode!(%{"sku" => var!(sku)})}
          end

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
    for {fields, choice} <- [
          {[], :json},
          {[""], :error},
          {["*/*"], :json},
          {["text/*"], :text},
          {["application/*"], :json},
          {["text/plain, application/json"], :json},
          {["TEXT/PLAIN;Q=0.501, application/json;q=0.5"], :text},
          {["text/plain;q=0.001"], :text},
          {["application/json;q=0, */*"], :text},
          {["*/*", "application/*;q=0"], :text},
          {["application/*;q=0", "application/json"], :json},
          {["text/plain;q=0", "text/plain;q=1"], :error},
          {["text/*;q=0, application/*;q=0, */*"], :error},
          {["image/png, application/xml"], :error},
          {["invalid,, text/plain"], :text},
          {["application/json;q=1.001, text/plain;q=0.9"], :text},
          {["text/plain;q=0.0001"], :error},
          {["text/plain;q=bad"], :error},
          {["application/json;q=0.100", "text/plain;q=0.101"], :text},
          {["text/plain;q=1.000, */*;q=0.9"], :text}
        ],
        method <- [:get, :head] do
      {status, type, bytes} =
        case choice do
          :json -> {200, "application/json", ~s({"sku":"π"})}
          :text -> {200, "text/plain", "π"}
          :error -> {406, "text/plain", "not acceptable"}
        end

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
