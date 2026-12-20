defp temper_map_collect({keys, values}, transform) do
  for key <- keys, do: transform.(key, Elixir.Map.fetch!(values, key))
end
