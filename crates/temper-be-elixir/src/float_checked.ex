defp temper_checked_integer(x, bits) do
  cond do
    not is_float(x) -> throw(:temper_bubble)
    bits == 32 and x > -2147483649 and x < 2147483648 -> trunc(x)
    bits == 64 and abs(x) <= 9007199254740991 -> trunc(x)
    true -> throw(:temper_bubble)
  end
end
