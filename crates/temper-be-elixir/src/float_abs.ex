defp temper_magnitude(:temper_negative_infinity), do: :temper_infinity
defp temper_magnitude(x) when is_float(x), do: abs(x)
defp temper_magnitude(x), do: x
