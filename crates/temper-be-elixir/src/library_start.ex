def temper_main(), do: elem(temper_main(%{}), 0)

@doc false
def temper_main(seen) do
  seen = Elixir.Enum.reduce([DEPENDENCIES], seen, fn dependency, seen ->
    Elixir.Code.ensure_loaded!(dependency)
    cond do
      is_map_key(seen, dependency) ->
        seen

      function_exported?(dependency, :temper_main, 1) ->
        {_, seen} = dependency.temper_main(seen)
        seen

      true ->
        result = dependency.temper_main()
        seen = if is_map(result), do: Elixir.Map.merge(seen, result), else: seen
        Elixir.Map.put(seen, dependency, true)
    end
  end)

  result = temper_body(BODY_INPUT)
  seen = if is_map(result), do: Elixir.Map.merge(seen, result), else: seen
  {result, Elixir.Map.put(seen, __MODULE__, true)}
end
