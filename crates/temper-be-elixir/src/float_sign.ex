defp temper_float_sign(:temper_nan), do: :temper_nan
defp temper_float_sign(:temper_negative_infinity), do: -1.0
defp temper_float_sign(x) when x < 0, do: -1.0
defp temper_float_sign(x) when x > 0, do: 1.0
defp temper_float_sign(x), do: x
