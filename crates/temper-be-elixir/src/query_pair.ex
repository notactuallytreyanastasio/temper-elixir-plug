@deprecated "Use decode_init/0, decode_each/2, and decode_done/2 instead"
def decode_pair({key, value}, acc) do
  Temper.Portable.decode_pair(
    key, value, acc, :none, [], is_nil(value),
    &(&1 === :none), &match?([_ | _], &1), &(is_list(&1) or is_map(&1)),
    fn map, field ->
      case map do
        %{^field => current} -> {true, current}
        _ -> {false, nil}
      end
    end,
    fn
      map, field, item when is_map(map) -> Map.put(map, field, item)
      _, field, item -> %{field => item}
    end,
    &[&1 | &2]
  )
end
