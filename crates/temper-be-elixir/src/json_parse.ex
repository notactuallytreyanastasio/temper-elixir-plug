defp temper_json_parse(text) do
  # OTP passes object members in reverse source order. Prepending each
  # value restores the original order even for repeated property names.
  number = fn bytes -> {:json_number, make_ref(), bytes} end
  decoders = %{
    integer: number,
    float: number,
    array_finish: fn values, parent ->
      {{:json_array, make_ref(), :lists.reverse(values)}, parent}
    end,
    array_push: fn value, values -> [temper_json_node(value) | values] end,
    object_push: fn key, value, pairs -> [{key, temper_json_node(value)} | pairs] end,
    object_finish: fn pairs, parent ->
      properties = :lists.foldl(fn {key, value}, acc ->
        Elixir.Map.update(acc, key, [value], &[value | &1])
      end, %{}, pairs)
      {{:json_object, make_ref(), properties}, parent}
    end
  }
  case :json.decode(text, nil, decoders) do
    {value, nil, ""} -> temper_json_node(value)
    _ -> throw(:temper_bubble)
  end
catch
  :error, :unexpected_end -> throw(:temper_bubble)
  :error, {kind, _} when kind in [:invalid_byte, :unexpected_sequence] -> throw(:temper_bubble)
end

defp temper_json_node(:null), do: {:json_null, make_ref(), nil}
defp temper_json_node(value) when is_boolean(value), do: {:json_boolean, make_ref(), value}
defp temper_json_node(value) when is_binary(value), do: {:json_string, make_ref(), value}
defp temper_json_node(node), do: node
