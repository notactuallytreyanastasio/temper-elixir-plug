defp temper_json_number_text({:json_token, _, text}), do: text
defp temper_json_number_text({:json_float, _, value}), do: temper_float_string(value)
defp temper_json_number_text({_, _, value}), do: :erlang.integer_to_binary(value)
