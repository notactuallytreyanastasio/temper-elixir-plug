defp temper_map_entries(pairs) do
  # A replacement changes the value but retains the first position.
  values = Elixir.Map.new(pairs)
  for {key, _} <- Elixir.Enum.uniq_by(pairs, &elem(&1, 0)),
    do: {key, Elixir.Map.fetch!(values, key)}
end
