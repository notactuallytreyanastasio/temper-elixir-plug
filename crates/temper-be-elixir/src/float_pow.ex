defp temper_pow(x, y) do
  cond do
    y == 0.0 or x == 1.0 -> 1.0
    x == :temper_nan or y == :temper_nan -> :temper_nan
    is_atom(y) ->
      magnitude = if is_float(x), do: abs(x), else: :temper_infinity
      cond do
        magnitude == 1.0 -> 1.0
        (magnitude > 1.0) == (y == :temper_infinity) -> :temper_infinity
        true -> 0.0
      end
    is_atom(x) or x == 0.0 ->
      negative = temper_negative_float(x) and trunc(y) == y and rem(trunc(y), 2) != 0
      if is_atom(x) == (y > 0) do
        if negative, do: :temper_negative_infinity, else: :temper_infinity
      else
        if negative, do: -0.0, else: 0.0
      end
    true -> :math.pow(x, y)
  end
rescue
  ArithmeticError ->
    cond do
      x < 0 and trunc(y) != y -> :temper_nan
      x < 0 and rem(trunc(y), 2) != 0 -> :temper_negative_infinity
      true -> :temper_infinity
    end
end
