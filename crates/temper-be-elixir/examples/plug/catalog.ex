defmodule Consumer.Catalog do
  def select(offers, headers, sku) do
    json = offers.offer_quality(headers, "application", "json")
    text = offers.offer_quality(headers, "text", "plain")

    cond do
      json == 0 and text == 0 -> {406, "text/plain", "not acceptable"}
      text > json -> {200, "text/plain", sku}
      true -> {200, "application/json", JSON.encode!(%{"sku" => sku})}
    end
  end
end
