defp temper_resolve(state, {:builder, key}, result) do
  case Elixir.Map.fetch!(state, key) do
    {:pending, waiting} ->
      queue = Elixir.Map.get(state, :temper_ready, :queue.new())
      state = Elixir.Map.put(state, key, result)
      {nil, Elixir.Map.put(state, :temper_ready, :queue.join(queue, waiting))}
    _ -> {nil, state}
  end
end
