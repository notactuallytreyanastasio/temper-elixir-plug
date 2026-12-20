defp temper_json_as_float({:json_token, _, bytes}), do: temper_parse_float(bytes)
defp temper_json_as_float({:json_float, _, value}), do: value
defp temper_json_as_float({_, _, value}), do: temper_integer_float(value)
