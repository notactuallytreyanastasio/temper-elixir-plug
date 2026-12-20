defp temper_json_nullable({:json_nullable_integer, _, _}, nil), do: "null"
defp temper_json_nullable({:json_nullable_integer, _, _}, n) when is_integer(n),
  do: :erlang.integer_to_binary(n)
