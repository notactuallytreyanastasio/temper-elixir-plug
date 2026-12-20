defp temper_near(x, y, rel, tolerance) do
  # Rust f64::max ignores a single NaN, unlike Temper's Float64.max.
  distance = temper_magnitude(temper_float_op(:sub, x, y))
  scale = max(temper_magnitude(x), temper_magnitude(y))
  relative = temper_float_op(:mul, scale, rel || 1.0e-9)
  distance != :temper_nan and
    (temper_within(distance, relative) or temper_within(distance, tolerance || 0.0))
end

defp temper_within(distance, bound) do
  bound not in [:temper_nan, :temper_negative_infinity] and distance <= bound
end
