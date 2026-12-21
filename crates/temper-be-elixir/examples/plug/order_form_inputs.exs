defmodule Consumer.OrderFormInputs do
  def cases do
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
