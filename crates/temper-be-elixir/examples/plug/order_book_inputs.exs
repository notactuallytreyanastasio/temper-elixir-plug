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
end
