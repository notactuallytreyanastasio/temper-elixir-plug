# OTP raises on overflow and cannot store infinities in a float term.
defp temper_float_op(op, a, b) do
  cond do
    op in [:div, :mod] and b == 0.0 -> throw(:temper_bubble)
    a == :temper_nan or b == :temper_nan -> :temper_nan
    is_float(a) and is_float(b) ->
      case op do
        :add -> a + b
        :sub -> a - b
        :mul -> a * b
        :div -> a / b
        :mod -> :math.fmod(a, b)
      end
    op == :add and (is_float(a) or a == b) -> b
    op == :add and is_float(b) -> a
    op == :add -> :temper_nan
    op == :sub -> temper_float_op(:add, a, temper_float_op(:mul, b, -1.0))
    op == :mod -> if is_float(a), do: a, else: :temper_nan
    op == :mul and (a == 0.0 or b == 0.0) -> :temper_nan
    op == :div and is_atom(a) and is_atom(b) -> :temper_nan
    op == :div and is_float(a) ->
      if temper_negative_float(a) != temper_negative_float(b), do: -0.0, else: 0.0
    temper_negative_float(a) != temper_negative_float(b) -> :temper_negative_infinity
    true -> :temper_infinity
  end
rescue
  ArithmeticError ->
    negative = if op in [:add, :sub], do: a < 0, else: temper_negative_float(a) != temper_negative_float(b)
    if negative, do: :temper_negative_infinity, else: :temper_infinity
end
