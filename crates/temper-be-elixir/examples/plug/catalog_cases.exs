defmodule Consumer.CatalogCases do
  def requests do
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
        method <- [:head, :get] do
      {status, type, bytes} =
        case choice do
          :json -> {200, "application/json", ~s({"sku":"π"})}
          :text -> {200, "text/plain", "π"}
          :error -> {406, "text/plain", "not acceptable"}
        end

      {method, fields, status, type, bytes}
    end
  end
end
