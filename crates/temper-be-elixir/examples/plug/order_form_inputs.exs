defmodule Consumer.OrderFormInputs do
  @form "application/x-www-form-urlencoded"

  def cases do
    posts =
      for {media, q, body, status, message} <- posts(),
          do: {{"POST", media, q, body}, status, message}

    methods =
      for method <- ~w(PUT PATCH DELETE GET HEAD OPTIONS PROPFIND),
          {media, body, status, message} <- [
            {@form, "note=%FF", 400, "invalid form"},
            {"text/plain", "note=ignored", 415, "unsupported media type"},
            {@form, "note=body", 200, "42: body"}
          ] do
        request = {method, media, "note=query", body}

        if method in ~w(PUT PATCH DELETE),
          do: {request, status, message},
          else: {request, 200, "42: query"}
      end

    posts ++ methods
  end

  def cached_cases do
    long = String.duplicate("x", 60)
    large = "note=" <> long
    limit = String.duplicate("y", 251)

    [
      {"query", @form, large, "other=1", 200, "42: " <> long, :consumed},
      {"query", @form, large, "note=body", 200, "42: body", :consumed},
      {"query", @form, large, "note=%FF", 400, "invalid form", :error},
      {"query", @form, "note=" <> limit, "other=1", 200, "42: " <> limit, :consumed},
      {"query", @form, "note=" <> limit <> "z", "note=body", 414, "query too long", :error},
      {"form", @form, large, large, 200, "42: " <> long, :consumed},
      {"form", @form, "note=q", "note=" <> limit, 200, "42: " <> limit, :consumed},
      {"form", @form, "note=q", "note[]=a&note[]=b", 422, "expected text", :consumed},
      {"form", @form, "note=q", "note=", 400, "empty note", :consumed},
      {"form", nil, "note=q", "note=%FF", 200, "42: q", :unread},
      {"body-map", @form, "note=q", "note=%FF", 200, "42: supplied", :unread},
      {"body-map", "text/plain", "note=q", large, 200, "42: supplied", :unread},
      {"body-map", @form, "note=%FF", "note=body", 400, "invalid query", :error},
      {"body-map", @form, large, "note=body", 414, "query too long", :error},
      {"empty-map", @form, "note=q", "note=ignored", 200, "42: q", :unread},
      {"query-map", @form, "note=%FF", "other=1", 200, "42: cached", :consumed},
      {"query-map", @form, large, "note=body", 200, "42: body", :consumed},
      {"both-maps", @form, "note=%FF", "note=%FF", 200, "42: supplied", :unread}
    ]
  end

  def preview(orders, conn, nil), do: orders.preview_note(conn)
  def preview(orders, conn, "query"), do: orders.preview_after_query(conn)
  def preview(orders, conn, "form"), do: orders.preview_after_form(conn)

  def preview(orders, conn, stage) do
    query = %{"note" => "cached"}
    body = %{"id" => "supplied-id", "note" => "supplied"}

    prepared =
      case stage do
        "body-map" -> %{conn | body_params: body}
        "empty-map" -> %{conn | body_params: %{}}
        "query-map" -> %{conn | query_params: query}
        "both-maps" -> %{conn | query_params: query, body_params: body}
      end

    orders.preview_note(prepared)
  end

  defp posts do
    forms = for {q, body, status, message} <- forms(), do: {@form, q, body, status, message}

    forms ++
      [
        {nil, "note=query", "note=ignored", 200, "42: query"},
        {nil, "", "note=ignored", 422, "expected text"},
        {"text/plain", "note=query", "note=ignored", 415, "unsupported media type"},
        {@form <> "; charset=UTF-8", "", "note=%E2%98%95", 200, "42: ☕"},
        {"application/json", "", "{}", 415, "unsupported media type"},
        {"Application/X-Www-Form-Urlencoded", "", "note=mixed", 200, "42: mixed"},
        {"bad", "", "note=ignored", 415, "unsupported media type"},
        {@form <> "; bad", "", "note=recovered", 200, "42: recovered"}
      ]
  end

  def headers(nil), do: []
  def headers(type), do: [{"content-type", type}]

  defp forms do
    boundary = String.duplicate("n", 59)

    [
      {"id=query&note=query", "id=body&note=body", 200, "42: body"},
      {"note=query", "other=x", 200, "42: query"},
      {"note=query", "", 200, "42: query"},
      {"", "note=old&note=new", 200, "42: new"},
      {"note=query", "note[]=a&note[]=b", 422, "expected text"},
      {"note=query", "note[name]=nested", 422, "expected text"},
      {"note[]=q", "note=ok", 200, "42: ok"},
      {"note=query", "note=", 400, "empty note"},
      {"", "id=ignored", 422, "expected text"},
      {"", "note=a+b%2Bc%26%3D", 200, "42: a b+c&="},
      {"", "note=%GG", 200, "42: %GG"},
      {"", "note=%E2%98%95", 200, "42: ☕"},
      {"", "note=" <> boundary, 200, "42: " <> boundary},
      {"note=good", "note=%FF", 400, "invalid form"},
      {"", "note=after+form", 200, "42: after form"},
      {"note=%FF", "note=good", 400, "invalid query"},
      {"note=" <> boundary, "note=after+query", 200, "42: after query"},
      {"note=" <> boundary <> "x", "note=%FF", 414, "query too long"},
      {"", "note=after+limit", 200, "42: after limit"}
    ]
  end
end
