defp temper_float_integer(:temper_nan, _, _), do: 0
defp temper_float_integer(:temper_negative_infinity, low, _), do: low
defp temper_float_integer(:temper_infinity, _, high), do: high
defp temper_float_integer(x, low, high), do: min(max(trunc(x), low), high)
