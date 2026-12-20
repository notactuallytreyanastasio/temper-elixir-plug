defp temper_re_match(regex, text, offset) do
  offset = temper_re_offset(text, min(offset, byte_size(text)))
  case :re.run(text, regex.pattern, [{:offset, offset}, {:capture, :all, :index}]) do
    :nomatch -> nil
    {:match, [span | captures]} ->
      groups = Elixir.Enum.zip(regex.names, captures)
        |> Elixir.Enum.reduce(%{}, fn
          {_, {-1, _}}, acc -> acc
          {name, range}, acc -> Elixir.Map.put(acc, name, temper_re_group(text, name, range))
        end)
      %{full: temper_re_group(text, "full", span), groups: groups}
  end
end

# A StringIndex from another string can point into a UTF-8 sequence.
defp temper_re_offset(text, i) when i > 0 and i < byte_size(text) do
  if :binary.at(text, i) in 128..191, do: temper_re_offset(text, i - 1), else: i
end
defp temper_re_offset(_, i), do: i

defp temper_re_group(text, name, {first, size}),
  do: %{name: name, value: binary_part(text, first, size), begin: first, end: first + size}
