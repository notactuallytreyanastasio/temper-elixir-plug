defp temper_await(state, key, generator) do
  case Elixir.Map.fetch!(state, key) do
    {:pending, waiting} ->
      {nil, Elixir.Map.put(state, key, {:pending, :queue.in(generator, waiting)})}
    _ ->
      queue = Elixir.Map.get(state, :temper_ready, :queue.new())
      # A settled promise continues this turn before other queued work.
      {nil, Elixir.Map.put(state, :temper_ready, :queue.in_r(generator, queue))}
  end
end

defp temper_result(state, key) do
  case Elixir.Map.fetch!(state, key) do
    {:ok, value} -> {value, state}
    :broken -> throw({:temper_bubble, state})
  end
end
