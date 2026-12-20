defp temper_map_entries({keys, values}) do
  for key <- keys, do: {key, Elixir.Map.fetch!(values, key)}
end
