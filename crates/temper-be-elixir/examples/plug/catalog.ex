defmodule Consumer.Catalog do
  def respond(api, offers, conn, sku) do
    {status, type, body} = select(offers, api.get_req_header(conn, "accept"), sku)
    conn = api.put_resp_header(conn, "vary", "accept")

    if status == 200 do
      # Both the media type and bytes identify the representation.
      tag = ~s("#{type},#{Base.url_encode64(:crypto.hash(:sha256, body), padding: false)}")
      tagged = api.put_resp_header(conn, "etag", tag)
      conditions = api.get_req_header(conn, "if-none-match")

      if offers.catalog_not_modified(conditions, tag) do
        api.send_resp(tagged, 304, "")
      else
        tagged |> api.put_resp_content_type(type) |> api.send_resp(200, body)
      end
    else
      conn |> api.put_resp_content_type(type) |> api.send_resp(status, body)
    end
  end

  defp select(offers, headers, sku) do
    json = offers.offer_quality(headers, "application", "json")
    text = offers.offer_quality(headers, "text", "plain")

    cond do
      json == 0 and text == 0 -> {406, "text/plain", "not acceptable"}
      text > json -> {200, "text/plain", sku}
      true -> {200, "application/json", JSON.encode!(%{"sku" => sku})}
    end
  end
end
