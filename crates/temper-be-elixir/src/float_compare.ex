defp temper_float_compare(a, b) when is_float(a) and is_float(b), do: temper_compare(a, b)
defp temper_float_compare(a, a), do: 0
defp temper_float_compare(:temper_nan, _), do: 1
defp temper_float_compare(_, :temper_nan), do: -1
defp temper_float_compare(:temper_negative_infinity, _), do: -1
defp temper_float_compare(_, :temper_negative_infinity), do: 1
defp temper_float_compare(:temper_infinity, _), do: 1
defp temper_float_compare(_, :temper_infinity), do: -1
