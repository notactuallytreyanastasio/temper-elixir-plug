defp temper_map_visit({keys, values}, state, visit) do
  Elixir.Enum.reduce(keys, state, fn key, current ->
    {_, next} = visit.(key, Elixir.Map.fetch!(values, key), current)
    next
  end)
end
