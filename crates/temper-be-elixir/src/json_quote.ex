defp temper_json_quote(text) do
  bytes = for <<byte <- text>>, into: "" do
    case byte do
      8 -> "\\b"
      9 -> "\\t"
      10 -> "\\n"
      12 -> "\\f"
      13 -> "\\r"
      34 -> "\\\""
      92 -> "\\\\"
      n when n < 32 -> "\\u00" <> Elixir.Base.encode16(<<n>>, case: :lower)
      n -> <<n>>
    end
  end
  [34, bytes, 34]
end
