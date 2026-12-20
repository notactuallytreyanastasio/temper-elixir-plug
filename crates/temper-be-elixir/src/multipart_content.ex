@spec parse_content_transfer_encoding(binary()) :: binary()
def parse_content_transfer_encoding(raw), do: String.downcase(raw, :ascii)

@spec parse_content_disposition(binary()) :: {binary(), [{binary(), binary()}]}
def parse_content_disposition(raw), do: content(raw, false)

@spec parse_content_type(binary()) :: {binary(), binary(), [{binary(), binary()}]}
def parse_content_type(raw), do: content(raw, true)

defp content(raw, media) do
  byte = &:binary.at(raw, &1)

  accept = fn slash, stop ->
    params = parameters(raw, byte, stop, [])

    if media do
      {lower(raw, 0, slash), lower(raw, slash + 1, stop), params}
    else
      {lower(raw, 0, stop), params}
    end
  end

  Temper.Portable.multipart_content(media, byte_size(raw), byte, &invalid_content/0, accept)
end

defp invalid_content, do: raise(FunctionClauseError)

defp lower(raw, start, stop), do: String.downcase(binary_part(raw, start, stop - start), :ascii)

defp parameters(raw, byte, pos, acc) do
  case Temper.Portable.multipart_parameter(
         pos,
         byte_size(raw),
         byte,
         :done,
         &invalid_content/0,
         &{&1, &2, &3, &4, &5}
       ) do
    :done ->
      Enum.reverse(acc)

    {key, eq, start, stop, quoted} ->
      value = binary_part(raw, start, stop - start)
      value = if quoted, do: unescape(value, ""), else: value
      next = if quoted, do: stop + 1, else: stop
      parameters(raw, byte, next, [{lower(raw, key, eq), value} | acc])
  end
end

defp unescape("", acc), do: acc
defp unescape(<<?\\, c, rest::binary>>, acc), do: unescape(rest, <<acc::binary, c>>)
defp unescape(<<c, rest::binary>>, acc), do: unescape(rest, <<acc::binary, c>>)

@spec form_data([{binary(), binary()}]) ::
        {:data, binary()} | {:file, binary(), binary(), binary(), binary()}
def form_data(headers) do
  {_, raw} = List.keyfind(headers, "content-disposition", 0, false)
  {"form-data", params} = parse_content_disposition(raw)
  {_, name} = List.keyfind(params, "name", 0, false)

  filename =
    case List.keyfind(params, "filename", 0) do
      nil -> nil
      {_, value} -> value
    end

  Temper.Portable.multipart_form(
    name,
    filename,
    fn key, default -> elem(List.keyfind(headers, key, 0, {key, default}), 1) end,
    &{:data, &1},
    &{:file, &1, &2, &3, &4}
  )
end
