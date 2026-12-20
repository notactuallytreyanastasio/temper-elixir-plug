defp temper_limit(_, :temper_nan, _), do: :temper_nan
defp temper_limit(_, _, :temper_nan), do: :temper_nan

defp temper_limit(op, x, y) do
  if temper_float_compare(x, y) > 0 == (op == :max), do: x, else: y
end
