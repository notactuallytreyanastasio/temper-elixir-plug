defp temper_re_match(regex, text, offset) do
  offset = temper_re_offset(text, min(offset, byte_size(text)))
  case :re.run(text, regex.pattern, [{:offset, offset}, {:capture, :all, :index}]) do
    :nomatch -> nil
    {:match, [span | captures]} ->
      # Retain only participating names. A repeated name keeps its first
      # position and takes its last participating value.
      pairs = for {name, {first, _} = range} <- Elixir.Enum.zip(regex.names, captures),
                  first >= 0, do: {name, temper_re_group(text, name, range)}
      {keys, groups} = temper_ordered_map(pairs)
      %{full: temper_re_group(text, "full", span), groups: groups, group_keys: keys}
  end
end

# A StringIndex from another string can point into a UTF-8 sequence.
defp temper_re_offset(text, i) when i > 0 and i < byte_size(text) do
  if :binary.at(text, i) in 128..191, do: temper_re_offset(text, i - 1), else: i
end
defp temper_re_offset(_, i), do: i

defp temper_re_group(text, name, {first, size}),
  do: %{name: name, value: binary_part(text, first, size), begin: first, end: first + size}
