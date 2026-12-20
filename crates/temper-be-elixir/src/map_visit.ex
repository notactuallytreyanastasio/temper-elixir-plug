defp temper_map_visit({keys, values}, state, visit) do
  final = Elixir.Enum.reduce(keys, state, fn key, current ->
    {_, next} = visit.(key, Elixir.Map.fetch!(values, key), current)
    next
  end)
  {nil, final}
end
