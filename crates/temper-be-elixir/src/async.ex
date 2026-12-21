defp temper_async(state, factory) do
  queue = Elixir.Map.get(state, :temper_ready, :queue.new())
  {nil, Elixir.Map.put(state, :temper_ready, :queue.in(factory.(), queue))}
end

defp temper_drain(state) do
  case :queue.out(Elixir.Map.get(state, :temper_ready, :queue.new())) do
    {:empty, _} -> state
    {{:value, {step, initial} = generator}, rest} ->
      current = Elixir.Map.put(state, :temper_ready, rest)
      {_, state} = step.(generator, Elixir.Map.merge(initial, current))
      temper_drain(state)
  end
end

@doc "Run ready turns and return the promise status with the updated state."
def temper_poll(state, promise) do
  state = temper_drain(state)
  case Elixir.Map.fetch!(state, promise) do
    {:pending, _} -> {:pending, state}
    result -> {result, state}
  end
end
