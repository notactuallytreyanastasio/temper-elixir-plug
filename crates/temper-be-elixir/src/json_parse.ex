defp temper_json_parse(text, mode) do
  start = fn {_, source} -> {[], source} end
  decoders = %{
    integer: &temper_json_integer/1,
    float: fn bytes -> {:float, bytes} end,
    array_start: start,
    object_start: start,
    array_finish: fn {values, source}, {parent, _} ->
      {{:json_array, make_ref(), :lists.reverse(values)}, {parent, source}}
    end,
    array_push: fn value, {values, source} ->
      {node, source} = temper_json_node(value, source)
      {[node | values], source}
    end,
    object_push: fn key, value, {pairs, source} ->
      {node, source} = temper_json_node(value, source)
      {[{key, node} | pairs], source}
    end,
    object_finish: fn {pairs, source}, {parent, _} ->
      # Prepending repeated values restores their source order.
      properties = if mode == :text do
        :lists.reverse(pairs)
      else
        :lists.foldl(fn {key, value}, acc ->
          Elixir.Map.update(acc, key, [value], &[value | &1])
        end, %{}, pairs)
      end
      {{:json_object, make_ref(), properties}, {parent, source}}
    end
  }
  case :json.decode(text, {[], text}, decoders) do
    {value, {[], source}, rest} when rest == "" or mode == :text -> elem(temper_json_node(value, source), 0)
    _ -> throw(:temper_bubble)
  end
catch
  :error, :unexpected_end -> throw(:temper_bubble)
  :error, {kind, _} when kind in [:invalid_byte, :unexpected_sequence] -> throw(:temper_bubble)
end

defp temper_json_node(:null, src), do: {{:json_null, make_ref(), nil}, src}
defp temper_json_node(v, src) when is_boolean(v), do: {{:json_boolean, make_ref(), v}, src}
defp temper_json_node(v, src) when is_binary(v), do: {{:json_string, make_ref(), v}, src}
defp temper_json_node({:float, bytes}, src) do
  {token, rest} = case :binary.match(bytes, ["e", "E"]) do
    :nomatch -> {bytes, src}
    _ -> temper_json_exponent(src)
  end
  node = case Elixir.Float.parse(token) do
    {value, ""} -> {:json_float, make_ref(), value}
    :error -> {:json_token, make_ref(), token}
  end
  {node, rest}
end
defp temper_json_node(node, src), do: {node, src}

# The standard parser accumulates the positive magnitude before negation.
# Avoid constructing an unbounded BEAM integer for a long numeric token.
defp temper_json_integer(bytes) when byte_size(bytes) <= 20 do
  case :erlang.binary_to_integer(bytes) do
    n when n in -2147483648..2147483647 -> {:json_int, make_ref(), n}
    n when abs(n) <= 9223372036854775807 -> {:json_long, make_ref(), n}
    _ -> {:json_token, make_ref(), bytes}
  end
end
defp temper_json_integer(bytes), do: {:json_token, make_ref(), bytes}

# OTP inserts ".0" before some exponents and drops the sign in -0e3.
# Advance a shared source cursor only for exponent callbacks. Quoted
# strings cannot contribute numbers, even when they contain escapes.
defp temper_json_exponent(<<34, _::binary>> = text) do
  {_, nil, rest} = :json.decode(text, nil, %{})
  temper_json_exponent(rest)
end
defp temper_json_exponent(<<c, _::binary>> = text) when c == 45 or c in 48..57 do
  [token] = Elixir.Regex.run(~r/\A-?[0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?/, text)
  rest = binary_part(text, byte_size(token), byte_size(text) - byte_size(token))
  case :binary.match(token, ["e", "E"]) do
    :nomatch -> temper_json_exponent(rest)
    _ -> {token, rest}
  end
end
defp temper_json_exponent(<<_, rest::binary>>), do: temper_json_exponent(rest)
