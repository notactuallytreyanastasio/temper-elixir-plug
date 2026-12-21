defmodule Consumer.OrderSubmissions do
  @form "application/x-www-form-urlencoded"

  def cases do
    posts =
      for {query, body, verb} <- [
            {"", "note=first", "POST"},
            {"_method=DELETE", "note=keep", "POST"},
            {"_method=DELETE&id=query", "_method=pAtCh&id=body", "PATCH"},
            {"", "_method=put", "PUT"},
            {"", "%5Fmethod=de%6Cete", "DELETE"},
            {"", "_method=PUT&_method=PATCH", "PATCH"},
            {"", "_method=DELETE&_method=", "POST"},
            {"", "_method[]=DELETE", "POST"},
            {"", "_method[verb]=PATCH", "POST"},
            {"", "_method=PATCH+", "POST"},
            {"", "_method=GET", "POST"},
            {"", "_method=HEAD", "POST"},
            {"", "_method=OPTIONS", "POST"},
            {"", "_method=TRACE", "POST"},
            {"", "_METHOD=DELETE", "POST"},
            {"", "_method=PUT%00", "POST"},
            {"", "_method=%FF", :bad_form},
            {"", "_method=DELETE", "DELETE"},
            {"bad=%FF", "_method=DELETE", :bad_query},
            {"", "_method=PATCH", "PATCH"}
          ],
          do: {"POST", @form, query, body, verb}

    posts ++
      [
        {"POST", nil, "", "_method=DELETE", "POST"},
        {"POST", "text/plain", "", "_method=PUT", :bad_media},
        {"PUT", @form, "", "_method=DELETE", "PUT"},
        {"PATCH", @form, "", "_method=PUT", "PATCH"},
        {"DELETE", @form, "", "_method=PATCH", "DELETE"},
        {"GET", @form, "_method=DELETE", "_method=DELETE", "GET"},
        {"HEAD", @form, "", "_method=PATCH", "HEAD"},
        {"OPTIONS", @form, "", "_method=PUT", "OPTIONS"}
      ]
  end

  def response("POST"), do: {201, "created 42"}
  def response("PUT"), do: {200, "replaced 42"}
  def response("PATCH"), do: {200, "amended 42"}
  def response("DELETE"), do: {200, "cancelled 42"}
  def response(:bad_form), do: {400, "invalid form"}
  def response(:bad_query), do: {400, "invalid query"}
  def response(:bad_media), do: {415, "unsupported media type"}
  def response(_), do: {405, "unsupported"}

  def headers(verb) do
    {status, _} = response(verb)

    [
      {"x-effective-method", if(is_binary(verb), do: [verb], else: [])},
      {"location", if(status == 201, do: ["/orders/42"], else: [])},
      {"allow", if(status == 405, do: ["POST, PUT, PATCH, DELETE"], else: [])}
    ]
  end
end
