defmodule Consumer.OrderSearchInputs do
  # The query limit is measured before percent decoding.
  def cases do
    boundary = String.duplicate("a", 62)

    [
      {"", 400, "missing query"},
      {"other=x", 400, "missing query"},
      {"q", 400, "empty query"},
      {"q=", 400, "empty query"},
      {"q=+", 200, " "},
      {"q=a+b%2Bc", 200, "a b+c"},
      {"%71=tea%26cake", 200, "tea&cake"},
      {"q=%E2%98%95", 200, "☕"},
      {"q=old&q=new", 200, "new"},
      {"q=old&q=", 400, "empty query"},
      {"q[]=a&q[]=b", 422, "expected text"},
      {"q[name]=a", 422, "expected text"},
      {"q[]=a&q=b", 200, "b"},
      {"q=first&q[]=last", 422, "expected text"},
      {"q=%", 200, "%"},
      {"q=%GG", 200, "%GG"},
      {"q=%00", 200, <<0>>},
      {"q=" <> boundary, 200, boundary},
      {"q=" <> String.duplicate("%41", 21), 414, "query too long"},
      {"q=after-limit", 200, "after-limit"},
      {"q=%FF", 400, "invalid query"},
      {"q=after-value", 200, "after-value"},
      {"%FF=x", 400, "invalid query"},
      {"q=after-key", 200, "after-key"}
    ]
  end
end
