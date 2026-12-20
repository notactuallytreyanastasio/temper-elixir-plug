defp temper_log1p(:temper_negative_infinity), do: :temper_nan
defp temper_log1p(x) when is_atom(x), do: x
defp temper_log1p(x) when x == -1, do: :temper_negative_infinity
defp temper_log1p(x) when x < -1, do: :temper_nan

defp temper_log1p(x) do
  sum = 1 + x
  if sum == 1, do: x, else: :math.log(sum) - (sum - 1 - x) / sum
end
