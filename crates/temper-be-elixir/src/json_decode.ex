defp temper_json_decode(adapter, tree, context) do
  case {adapter, tree} do
    {{:json_nullable, _, _}, {:json_null, _, _}} -> nil
    {{:json_nullable, _, inner}, _} -> temper_json_decode(inner, tree, context)
    {{:json_scalar, _, tag}, {tag, _, x}} when tag in [:json_boolean, :json_string] -> x
    {{:json_scalar, _, :json_int}, _} -> temper_json_as_integer(tree, 32)
    {{:json_scalar, _, :json_long}, _} -> temper_json_as_integer(tree, 64)
    {{:json_scalar, _, :json_float}, {tag, _, _}}
        when tag in [:json_int, :json_long, :json_float, :json_token] ->
      temper_json_as_float(tree)
    {{:json_list, _, item}, {:json_array, _, elements}} ->
      Elixir.Enum.map(elements, &temper_json_decode(item, &1, context))
    {%module{}, _} -> module.decode_from_json(adapter, tree, context)
    _ -> throw(:temper_bubble)
  end
end
