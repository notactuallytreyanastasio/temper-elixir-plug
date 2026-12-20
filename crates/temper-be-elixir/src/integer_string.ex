defp temper_integer_string(n, base) when base in 2..36,
  do: Elixir.String.downcase(Elixir.Integer.to_string(n, base), :ascii)

defp temper_integer_string(_, _), do: throw(:temper_bubble)
