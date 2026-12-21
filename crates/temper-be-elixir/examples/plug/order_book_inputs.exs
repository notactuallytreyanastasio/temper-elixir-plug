defmodule Consumer.OrderBookInputs do
  # Two clients take turns writing and observing orders A and B.
  def steps do
    [
      {0, "GET", "A", "", 404, "missing"},
      {1, "POST", "A", "_method=PATCH&note=late", 404, "missing"},
      {0, "POST", "A", "note=first&id=B", 201, "1: first"},
      {1, "GET", "A", "", 200, "1: first"},
      {1, "POST", "A", "note=duplicate", 409, "already exists"},
      {0, "GET", "A", "", 200, "1: first"},
      {0, "GET", "B", "", 404, "missing"},
      {1, "POST", "B", "note=second", 201, "1: second"},
      {1, "POST", "A", "_method=pAtCh&note=%E2%98%95", 200, "2: first\n☕"},
      {0, "GET", "A", "", 200, "2: first\n☕"},
      {0, "POST", "A", "_method=DELETE&note=%FF", 400, "invalid form"},
      {1, "GET", "A", "", 200, "2: first\n☕"},
      {1, "OPTIONS", "A", "_method=DELETE", 405, "unsupported"},
      {0, "GET", "A", "", 200, "2: first\n☕"},
      {0, "PUT", "A", "note[]=bad", 422, "expected note"},
      {1, "GET", "A", "", 200, "2: first\n☕"},
      {1, "POST", "A", "_method=PUT&note=new+text", 200, "3: new text"},
      {0, "GET", "A", "", 200, "3: new text"},
      {0, "PATCH", "A", "note=", 422, "expected note"},
      {1, "GET", "A", "", 200, "3: new text"},
      {0, "POST", "A", "_method=DELETE", 200, "cancelled"},
      {1, "GET", "A", "", 404, "missing"},
      {1, "DELETE", "A", "", 404, "missing"},
      {0, "GET", "B", "", 200, "1: second"},
      {1, "POST", "A", "note=again", 201, "1: again"},
      {0, "GET", "A", "", 200, "1: again"}
    ]
  end

  # Collect actual response validators by name so a client never constructs a tag.
  def conditional do
    [
      {0, "POST", "note=start", :any, 412, "stale", nil},
      {1, "POST", "note=start", nil, 201, "1: start", :original},
      {0, "GET", "", nil, 200, "1: start", :original},
      {1, "PATCH", "note=weak", {:weak, :original}, 412, "stale", nil},
      {0, "POST", "_method=PATCH&note=one", {:list, :original}, 200, "2: start\none", nil},
      {1, "PUT", "note=lost", :original, 412, "stale", nil},
      {0, "GET", "", nil, 200, "2: start\none", :edited},
      {1, "DELETE", "", :original, 412, "stale", nil},
      {0, "GET", "", :edited, 200, "2: start\none", :edited},
      {1, "PUT", "note=two", :edited, 200, "3: two", nil},
      {0, "GET", "", nil, 200, "3: two", :replaced},
      {1, "PATCH", "note=", :replaced, 422, "expected note", nil},
      {0, "GET", "", nil, 200, "3: two", :replaced},
      {1, "POST", "_method=DELETE", :any, 200, "cancelled", nil},
      {0, "GET", "", nil, 404, "missing", nil},
      {0, "POST", "note=start", nil, 201, "1: start", :reborn},
      {1, "PATCH", "note=replay", :original, 412, "stale", nil},
      {0, "GET", "", nil, 200, "1: start", :reborn},
      {1, "PATCH", "note=fresh", :reborn, 200, "2: start\nfresh", nil},
      {0, "GET", "", nil, 200, "2: start\nfresh", :final}
    ]
  end

  def retries do
    [
      {0, "POST", "note=tea", nil, 201, "1: tea", :tea},
      {1, "PUT", "note=hot", :tea, 200, "2: hot", nil},
      {0, "GET", "", nil, 200, "2: hot", :hot},
      {1, "PATCH", "note=milk", {:both, {:list, :hot}, {:weak, :hot}}, 412, "stale", nil},
      {0, "GET", "", nil, 200, "2: hot", :hot},
      {1, "PATCH", "note=milk", {:both, {:list, :hot}, {:weak, :tea}}, 200, "3: hot\nmilk", nil},
      {0, "GET", "", nil, 200, "3: hot\nmilk", :milk},
      {1, "PATCH", "note=milk", {:both, {:list, :hot}, {:weak, :tea}}, 412, "stale", nil},
      {0, "POST", "_method=DELETE", {:both, :milk, :any}, 412, "stale", nil},
      {1, "GET", "", nil, 200, "3: hot\nmilk", :milk},
      {0, "POST", "_method=DELETE", {:both, :milk, :hot}, 200, "cancelled", nil},
      {1, "POST", "note=tea", {:both, :any, :any}, 412, "stale", nil},
      {0, "GET", "", nil, 404, "missing", nil}
    ]
  end

  def cache do
    [
      {0, "GET", "", {:none, :any}, 404, "missing", nil},
      {1, "HEAD", "", {:none, :any}, 404, "missing", nil},
      {0, "POST", "note=tea", {:none, :any}, 201, "1: tea", :tea},
      {1, "GET", "", nil, 200, "1: tea", :tea},
      {0, "HEAD", "", nil, 200, "1: tea", :tea},
      {1, "GET", "", {:none, :tea}, 304, "", :tea},
      {0, "HEAD", "", {:none, {:weak, :tea}}, 304, "", :tea},
      {1, "HEAD", "", {:none, :any}, 304, "", :tea},
      {0, "GET", "", {:none, {:list, :tea}}, 304, "", :tea},
      {1, "GET", "", {:both, {:weak, :tea}, :tea}, 412, "stale", nil},
      {0, "GET", "", {:both, :tea, :tea}, 304, "", :tea},
      {1, "PATCH", "note=blocked", {:none, {:weak, :tea}}, 412, "stale", nil},
      {0, "GET", "", {:none, :tea}, 304, "", :tea},
      {1, "POST", "_method=DELETE", {:none, :any}, 412, "stale", nil},
      {0, "PUT", "note=%E2%98%95", :tea, 200, "2: ☕", nil},
      {1, "HEAD", "", {:none, :tea}, 200, "2: ☕", :coffee},
      {0, "GET", "", {:none, :tea}, 200, "2: ☕", :coffee},
      {1, "HEAD", "", {:both, :tea, :coffee}, 412, "stale", nil},
      {0, "GET", "", {:none, {:weak, :coffee}}, 304, "", :coffee},
      {1, "GET", "", {:both, :coffee, :tea}, 200, "2: ☕", :coffee},
      {0, "DELETE", "", {:none, :tea}, 200, "cancelled", nil},
      {1, "GET", "", {:none, :coffee}, 404, "missing", nil},
      {0, "POST", "note=tea", {:none, :any}, 201, "1: tea", :fresh},
      {1, "GET", "", {:none, :tea}, 200, "1: tea", :fresh},
      {0, "HEAD", "", {:none, :fresh}, 304, "", :fresh},
      {1, "GET", "", nil, 200, "1: tea", :fresh}
    ]
  end

  # Start with a real stale tag. Every rejected write is followed by a
  # read on the other connection, then the current tag must still work.
  def precedence do
    conflict = {:both, :tea, :hot}
    read = {0, "GET", "", nil, 200, "2: hot", :hot}

    [
      {0, "POST", "note=tea", nil, 201, "1: tea", :tea},
      {1, "PUT", "note=hot", :tea, 200, "2: hot", nil},
      read,
      {1, "POST", "_method=DELETE&note=%FF", conflict, 400, "invalid form", nil},
      read,
      {1, "PATCH", "note=%FF", conflict, 400, "invalid form", nil},
      read,
      {1, "OPTIONS", "", conflict, 405, "unsupported", nil},
      read,
      {1, "POST", "note=duplicate", conflict, 409, "already exists", nil},
      read,
      {1, "PATCH", "note=", conflict, 422, "expected note", nil},
      read,
      {1, "PUT", "note[]=nested", conflict, 422, "expected note", nil},
      read,
      {1, "POST", "_method=PATCH", conflict, 422, "expected note", nil},
      read,
      {1, "POST", "_method=PATCH&note=one", conflict, 412, "stale", nil},
      read,
      {1, "POST", "_method=PATCH&note=one", :hot, 200, "3: hot\none", nil},
      {0, "GET", "", nil, 200, "3: hot\none", :final}
    ]
  end

  # Parser errors precede registration of the effective-method callback.
  def effective_methods("POST", "_method=DELETE&note=%FF"), do: []
  def effective_methods("PATCH", "note=%FF"), do: []
  def effective_methods("POST", "_method=DELETE"), do: ["DELETE"]
  def effective_methods("POST", "_method=PATCH"), do: ["PATCH"]
  def effective_methods("POST", "_method=PATCH&note=one"), do: ["PATCH"]
  def effective_methods(method, _), do: [method]

  def condition({:both, required, excluded}, tags),
    do: condition(required, tags) ++ condition({:none, excluded}, tags)

  def condition({:none, value}, tags) do
    for {"if-match", field} <- condition(value, tags), do: {"if-none-match", field}
  end

  def condition(nil, _), do: []
  def condition(:any, _), do: [{"if-match", "*"}]
  def condition({:weak, key}, tags), do: [{"if-match", "W/" <> Map.fetch!(tags, key)}]
  def condition({:list, key}, tags), do: [{"if-match", ~s("other,tag", #{Map.fetch!(tags, key)})}]
  def condition(key, tags), do: [{"if-match", Map.fetch!(tags, key)}]

  def remember(tags, name, fields) do
    values = for {"etag", tag} <- fields, do: tag

    case {name, values} do
      {nil, []} ->
        tags

      {key, [<<"\"", _::binary>> = tag]} when is_atom(key) and not is_nil(key) ->
        true = String.ends_with?(tag, "\"")

        if Map.has_key?(tags, key) do
          ^tag = Map.fetch!(tags, key)
        else
          false = tag in Map.values(tags)
        end

        Map.put(tags, key, tag)
    end
  end
end
