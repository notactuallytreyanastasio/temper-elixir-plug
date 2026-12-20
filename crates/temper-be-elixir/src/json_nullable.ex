defp temper_json_nullable(_, nil), do: {:json_null, nil}
defp temper_json_nullable({:json_nullable, _, tag}, value), do: {tag, value}
