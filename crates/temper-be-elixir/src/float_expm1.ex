defp temper_expm1(:temper_negative_infinity), do: -1.0
defp temper_expm1(x) when is_atom(x), do: x
defp temper_expm1(x) do
  value = :math.exp(x)

  cond do
    value == 1 -> x
    value < 0.5 or value > 2 -> value - 1
    true -> (value - 1) * (x / :math.log(value))
  end
rescue
  ArithmeticError -> :temper_infinity
end
