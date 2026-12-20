setup_all do
  initial = %{FIELDS}
  keys = Elixir.Map.keys(initial)
  bodies = [
BODIES
  ]

  # ExUnit can shuffle reports and filter tests. Run only selected bodies,
  # in Temper declaration order, with a fresh object heap for each one.
  config = Elixir.ExUnit.configuration()
  tests = __MODULE__.__ex_unit__().tests
  ids = config[:only_test_ids]
  selected =
    for %{name: name, tags: %{temper_slot: index} = tags} <- tests,
        is_nil(ids) or Elixir.MapSet.member?(ids, {__MODULE__, name}),
        tags = Elixir.Map.merge(tags, %{module: __MODULE__, test: name}),
        Elixir.ExUnit.Filters.eval(config[:include], config[:exclude], tags, tests) == :ok,
        into: %{}, do: {index, true}

  {results, _} =
    Elixir.Enum.map_reduce(Elixir.Enum.with_index(bodies), initial, fn {body, index}, state ->
      if selected[index] do
        {failures, next} = CHECKS.evaluate(body, state)
        {failures, Elixir.Map.take(next, keys)}
      else
        {nil, state}
      end
    end)

  {:ok, temper_results: Elixir.List.to_tuple(results)}
end
