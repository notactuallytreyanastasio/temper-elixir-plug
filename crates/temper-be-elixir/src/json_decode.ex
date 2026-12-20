defp temper_json_decode(adapter, tree, context) do
  case {adapter, tree} do
    {{:json_nullable, _, _}, _} -> temper_json_unwrap(adapter, tree, context)
    {{:json_list, _, item}, {:json_array, _, elements}} ->
      Elixir.Enum.map(elements, &temper_json_decode(item, &1, context))
    {%module{}, _} -> module.decode_from_json(adapter, tree, context)
    _ -> throw(:temper_bubble)
  end
end
