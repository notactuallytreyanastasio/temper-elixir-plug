# PCRE sees only numbered captures. Keep user names in source order and
# quote literal code points even inside sets and repeated interpolations.
defp temper_re_compile(data) do
  {source, names} = temper_re_pattern(data, [])
  {:ok, pattern} = :re.compile(Elixir.IO.iodata_to_binary(source), [:unicode])
  %{data: data, pattern: pattern, names: :lists.reverse(names)}
end

defp temper_re_pattern(%{kind: :capture, name: name, item: item}, names) do
  {part, names} = temper_re_pattern(item, [name | names])
  {["(", part, ")"], names}
end
defp temper_re_pattern(%{kind: kind, items: items}, names) when kind in [:sequence, :or] do
  {parts, names} = Elixir.Enum.map_reduce(items, names, &temper_re_pattern/2)
  source = if kind == :sequence, do: parts, else: ["(?:", Elixir.Enum.intersperse(parts, "|"), ")"]
  {source, names}
end
defp temper_re_pattern(%{kind: :repeat, item: item, min: min, max: max, reluctant: lazy}, names) do
  {part, names} = temper_re_pattern(item, names)
  suffix = if lazy, do: "?", else: ""
  {["(?:", part, "){", :erlang.integer_to_binary(min), ",", Elixir.Kernel.to_string(max), "}", suffix], names}
end
defp temper_re_pattern(%{kind: :set, items: items, negated: negated}, names) do
  body = Elixir.IO.iodata_to_binary(Elixir.Enum.map(items, &temper_re_class/1))
  source = case {body, negated} do
    {"", true} -> "(?s:.)"
    {"", false} -> "(?!)"
    {_, true} -> ["[^", body, "]"]
    _ -> ["[", body, "]"]
  end
  {source, names}
end
defp temper_re_pattern(%{kind: :points} = chars, names), do: {temper_re_class(chars), names}
defp temper_re_pattern(:begin, names), do: {"\\A", names}
defp temper_re_pattern(:end, names), do: {"\\z", names}
defp temper_re_pattern(:boundary, names), do: {"\\b", names}
defp temper_re_pattern(:dot, names), do: {".", names}
defp temper_re_pattern(node, names), do: {["[", temper_re_class(node), "]"], names}

defp temper_re_class(%{kind: :points, value: text}),
  do: for(<<cp::utf8 <- text>>, do: temper_re_code(cp))
defp temper_re_class(%{kind: :range, min: lo, max: hi}),
  do: [temper_re_code(lo), "-", temper_re_code(hi)]
defp temper_re_class(:digit), do: "0-9"
defp temper_re_class(:word), do: "a-zA-Z0-9_"
defp temper_re_class(:space), do: "\\x09-\\x0d "
defp temper_re_code(cp), do: ["\\x{", :erlang.integer_to_binary(cp, 16), "}"]
