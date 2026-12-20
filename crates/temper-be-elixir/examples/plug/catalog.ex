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

  # This route replaces existing binary items without transforming the body.
  def item(api, offers, conn, sku) do
    table = conn.assigns.items

    case :ets.lookup(table, sku) do
      [] ->
        api.send_resp(conn, 404, "missing")

      [{_, current}] when conn.method == "GET" ->
        conn
        |> api.put_resp_content_type("application/octet-stream", nil)
        |> api.put_resp_header("etag", item_tag(current))
        |> api.send_resp(200, current)

      [_] ->
        case read_item(api, offers, conn) do
          {:ok, bytes, next} ->
            conditions = api.get_req_header(next, "if-match")
            ready = Map.get(conn.assigns, :before_commit, fn -> :ok end)
            {status, value} = replace(table, sku, offers, conditions, bytes, ready)

            case status do
              204 ->
                next |> api.put_resp_header("etag", item_tag(value)) |> api.send_resp(204, "")

              412 ->
                api.send_resp(next, 412, "stale")

              428 ->
                api.send_resp(next, 428, "if-match required")
            end

          {:too_large, next} ->
            api.send_resp(next, 413, "too large")

          {:error, next} ->
            api.send_resp(next, 400, "read failed")
        end
    end
  end

  defp read_item(api, offers, conn) do
    read = fn {:more, _, current, chunks} ->
      case api.read_body(current, length: 4095, read_length: 4096) do
        {status, bytes, next} ->
          next =
            if status == :more and chunks == [] and next.query_string == "pause=yes" do
              api.inform!(next, 103, [{"link", "</items>; rel=preconnect"}])
            else
              next
            end

          {status, byte_size(bytes), next, [chunks, bytes]}

        {:error, _} ->
          {:error, 0, current, []}
      end
    end

    result =
      offers.limit_upload(
        {:more, 0, conn, []},
        24_576,
        &match?({:more, _, _, _}, &1),
        read,
        &elem(&1, 1)
      )

    case result do
      %{cursor: {:error, _, current, _}} -> {:error, current}
      %{too_large: true, cursor: {_, _, current, _}} -> {:too_large, current}
      %{cursor: {:ok, _, current, chunks}} -> {:ok, IO.iodata_to_binary(chunks), current}
    end
  end

  defp item_tag(bytes) do
    ~s("item,#{Base.url_encode64(:crypto.hash(:sha256, bytes), padding: false)}")
  end

  # Re-evaluate against the winner if another writer commits after our read.
  defp replace(table, sku, offers, conditions, bytes, ready) do
    current = :ets.lookup_element(table, sku, 2)

    case offers.catalog_replace(conditions, item_tag(current), current, bytes) do
      {204, next} ->
        ready.()

        case :ets.select_replace(table, [{{sku, current}, [], [{{sku, next}}]}]) do
          1 -> {204, next}
          0 -> replace(table, sku, offers, conditions, bytes, fn -> :ok end)
        end

      rejected ->
        rejected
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
