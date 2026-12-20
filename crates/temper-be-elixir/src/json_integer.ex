defp temper_json_as_integer({_, _, n}, bits) when is_integer(n) do
  if bits == 64 or n in -2147483648..2147483647, do: n, else: throw(:temper_bubble)
end
defp temper_json_as_integer({:json_token, _, "-9223372036854775808"}, 64), do: -9223372036854775808
defp temper_json_as_integer({_, _, value}, bits), do: temper_checked_integer(value, bits)
