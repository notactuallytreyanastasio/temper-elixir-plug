defp temper_map_transform({keys, values}, state, transform) do
  Elixir.Enum.map_reduce(keys, state, fn key, current ->
    transform.(key, Elixir.Map.fetch!(values, key), current)
  end)
end
