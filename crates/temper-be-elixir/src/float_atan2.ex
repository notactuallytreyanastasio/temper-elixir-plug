defp temper_atan2(y, x) do
  cond do
    is_float(y) and is_float(x) -> :math.atan2(y, x)
    x == :temper_nan or y == :temper_nan -> :temper_nan
    true ->
      # Scale infinite coordinates to one and finite ones to signed zero.
      scale = fn
        :temper_infinity -> 1.0
        :temper_negative_infinity -> -1.0
        value -> value * 0.0
      end
      :math.atan2(scale.(y), scale.(x))
  end
end
