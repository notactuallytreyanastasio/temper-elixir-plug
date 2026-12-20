defp temper_negative_float(x) when is_atom(x), do: x == :temper_negative_infinity

defp temper_negative_float(x) do
  <<sign::1, _::63>> = <<x::float>>
  sign == 1
end
