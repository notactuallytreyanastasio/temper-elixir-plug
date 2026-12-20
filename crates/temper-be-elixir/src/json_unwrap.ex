defp temper_json_unwrap({:json_nullable, _, tag}, tree, _context) do
  case {tag, tree} do
    {_, {:json_null, _, _}} -> nil
    {:json_string, {:json_string, _, text}} -> text
    {:json_int, _} -> temper_json_as_integer(tree, 32)
    {:json_long, _} -> temper_json_as_integer(tree, 64)
    _ -> throw(:temper_bubble)
  end
end
