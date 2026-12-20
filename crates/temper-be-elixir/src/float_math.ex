defp temper_math(_, :temper_nan), do: :temper_nan

defp temper_math(op, x) when is_atom(x) do
  case op do
    op when op in [:ceil, :floor, :sinh] -> x
    :cosh -> :temper_infinity
    :atan -> if x == :temper_infinity, do: :math.pi() / 2, else: -:math.pi() / 2
    :tanh -> if x == :temper_infinity, do: 1.0, else: -1.0
    :exp -> if x == :temper_infinity, do: x, else: 0.0
    op when op in [:log, :log10, :sqrt] and x == :temper_infinity -> x
    _ -> :temper_nan
  end
end

defp temper_math(op, x) do
  if op in [:log, :log10] and x == 0 do
    :temper_negative_infinity
  else
    :erlang.apply(:math, op, [x])
  end
rescue
  ArithmeticError ->
    cond do
      op == :sinh and x < 0 -> :temper_negative_infinity
      op in [:sinh, :cosh, :exp] -> :temper_infinity
      true -> :temper_nan
    end
end
