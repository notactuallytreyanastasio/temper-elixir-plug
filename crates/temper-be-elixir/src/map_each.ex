defp temper_map_each({keys, values}, visit) do
  Elixir.Enum.each(keys, fn key -> visit.(key, Elixir.Map.fetch!(values, key)) end)
  nil
end
