@spec decode_done(decoder(), Enumerable.t()) :: %{optional(String.t()) => term()}
def decode_done(%{root: entries} = decoder, initial \\ []) do
  expand_map(entries, decoder, Map.new(Enum.to_list(initial)))
end

# When the latest entry selects a map, an earlier anonymous nested
# group retains its nil key. Anonymous scalar entries are discarded.
defp expand_map(entries, decoder, initial) do
  Enum.reduce(entries, initial, fn
    {field, [:pointer | _] = link}, acc -> Map.put_new(acc, field, expand_field(link, decoder))
    {nil, _}, acc -> acc
    {field, value}, acc -> Map.put_new(acc, field, value)
  end)
end

defp expand_field([:pointer | group], decoder) do
  case Map.fetch!(decoder, group) do
    [{nil, _} | _] = entries ->
      for {nil, value} <- entries, reduce: [] do
        acc -> [expand_field(value, decoder) | acc]
      end

    entries ->
      expand_map(entries, decoder, %{})
  end
end

defp expand_field(value, _), do: value
