def decode(query, initial \\ [], exception \\ Plug.Conn.InvalidQueryError, validate \\ true)

def decode("", initial, _, _), do: Map.new(initial)

def decode(query, initial, exception, validate) when is_binary(query) do
  decoder =
    Temper.Portable.query_pairs(query, decode_init(), fn acc, key, value ->
      key = decode_field(key, exception, validate)
      value = decode_field(value, exception, validate)
      decode_each({key, value}, acc)
    end)

  decode_done(decoder, initial)
end

defp decode_field(raw, exception, validate) do
  decoded =
    try do
      URI.decode_www_form(raw)
    rescue
      ArgumentError -> raise exception, "invalid urlencoded params, got #{raw}"
    end

  case validate do
    false -> :ok
    true -> validate_field(decoded, exception)
    module -> validate_field(decoded, module)
  end

  decoded
end

# Match Unicode scalars directly so an incomplete sequence reports its lead byte.
defp validate_field(<<_::utf8, rest::binary>>, exception), do: validate_field(rest, exception)
defp validate_field(<<>>, _), do: :ok

defp validate_field(<<byte, _::binary>>, exception),
  do: raise(exception, "invalid UTF-8 on urlencoded params, got byte #{byte}")

# Keep the decoder interchangeable with Plug's streaming API. Each group
# stores newest entries first. Its parent links it only on first creation.
def decode_init, do: %{root: []}

def decode_each({key, value}, decoder) when is_binary(key) do
  [root | segments] = Temper.Portable.query_path(key)

  {decoder, level, field, _} =
    Enum.reduce(segments, {decoder, :root, root, byte_size(root)}, fn segment,
                                                                      {acc, level, field, size} ->
      group = binary_part(key, 0, size)

      acc =
        if Map.has_key?(acc, group) do
          acc
        else
          acc |> record_field(level, field, [:pointer | group]) |> Map.put(group, [])
        end

      field = if segment == "", do: nil, else: segment
      {acc, group, field, size + 2 + byte_size(segment)}
    end)

  record_field(decoder, level, field, value)
end

defp record_field(decoder, level, field, value) do
  Map.update!(decoder, level, &[{field, value} | &1])
end

def decode_done(%{root: entries} = decoder, initial \\ []) do
  expand_map(entries, decoder, Map.new(Enum.to_list(initial)))
end

# When the latest entry selects a map, an earlier anonymous nested
# group retains its nil key. Anonymous scalar entries are discarded.
defp expand_map(entries, decoder, initial) do
  Enum.reduce(entries, initial, fn
    {field, [:pointer | _] = link}, acc -> Map.put_new(acc, field, expand_field(link, decoder))
    {nil, _}, acc -> acc
    {field, value}, acc -> Map.put_new(acc, field, value)
  end)
end

defp expand_field([:pointer | group], decoder) do
  case Map.fetch!(decoder, group) do
    [{nil, _} | _] = entries ->
      for {nil, value} <- entries, reduce: [] do
        acc -> [expand_field(value, decoder) | acc]
      end

    entries ->
      expand_map(entries, decoder, %{})
  end
end

defp expand_field(value, _), do: value
