defmodule Consumer.CatalogCases do
  @json "application/json"
  @text "text/plain"

  # Capture validators from the actual responses, including the first
  # representation switch. GET and HEAD share the same client cache.
  def conditional do
    for method <- [:get, :head],
        {accept, condition, status} <- [
          {@json, :none, 200},
          {@json, :json, 304},
          {@text, :json, 200},
          {@text, :weak, 304},
          {@json, :text, 200},
          {@json, :list, 304},
          {@text, :repeated, 304},
          {@json, :repeated, 304},
          {@json, :duplicate, 304},
          {@text, :duplicate, 304},
          {@json, :combined, 304},
          {@text, :combined, 304},
          {@text, :repeated_stale, 200},
          {@json, :wildcard, 304},
          {"image/png", :wildcard, 406},
          {@text, :stale, 200},
          {@json, :none, 200}
        ] do
      {type, bytes} =
        case accept do
          @json -> {@json, ~s({"sku":"π"})}
          @text -> {@text, "π"}
          _ -> {@text, "not acceptable"}
        end

      {method, {accept, condition}, status, type, bytes}
    end
  end

  def headers({accept, condition}, tags) do
    values =
      case condition do
        :none -> []
        :json -> [Map.fetch!(tags, @json)]
        :text -> [Map.fetch!(tags, @text)]
        :weak -> ["W/" <> Map.fetch!(tags, accept)]
        :list -> [~s("other,one", W/#{Map.fetch!(tags, accept)})]
        :repeated -> [Map.fetch!(tags, @json), Map.fetch!(tags, @text)]
        :duplicate -> List.duplicate(Map.fetch!(tags, accept), 2)
        :combined -> [Enum.map_join([@json, @text], ", ", &Map.fetch!(tags, &1))]
        :repeated_stale -> [Map.fetch!(tags, @json), ~s("stale")]
        :wildcard -> ["*"]
        :stale -> [~s("stale")]
      end

    [{"accept", accept} | Enum.map(values, &{"if-none-match", &1})]
  end

  import ExUnit.Assertions

  def observe(tags, status, type, fields) do
    assert {"vary", "accept"} in fields
    etags = for {"etag", value} <- fields, do: value

    if status == 406 do
      assert etags == []
      tags
    else
      [tag] = etags
      assert String.starts_with?(tag, ~s("))
      assert String.ends_with?(tag, ~s("))
      if status == 304 or Map.has_key?(tags, type), do: assert(Map.fetch!(tags, type) == tag)
      refute tag in Map.values(Map.delete(tags, type))
      Map.put(tags, type, tag)
    end
  end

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
