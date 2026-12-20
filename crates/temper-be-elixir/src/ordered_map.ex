defp temper_ordered_map(pairs) do
  # Preserve first positions and take the last value of each key.
  keys = Elixir.Enum.uniq(Elixir.Enum.map(pairs, &elem(&1, 0)))
  {keys, Elixir.Map.new(pairs)}
end
