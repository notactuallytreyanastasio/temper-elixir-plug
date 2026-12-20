defp temper_compare(a, b) when a < b, do: -1
defp temper_compare(a, b) when a > b, do: 1

# Temper orders negative zero before positive zero.
defp temper_compare(a, b) when is_float(a) and a == 0.0 do
  <<left::1, _::63>> = <<a::float>>
  <<right::1, _::63>> = <<b::float>>
  right - left
end

defp temper_compare(_, _), do: 0
