defp temper_float_compare(a, b) do
  cond do
    is_float(a) and is_float(b) -> temper_compare(a, b)
    a == b -> 0
    a == :temper_nan or b == :temper_negative_infinity -> 1
    b == :temper_nan or a == :temper_negative_infinity -> -1
    a == :temper_infinity -> 1
    true -> -1
  end
end
