@spec parse_body(binary(), binary()) ::
        {:ok, binary()} | {:ok, binary(), binary()} | :done | {:done, binary()} | {:done, binary(), binary()}
def parse_body(stream, boundary) do
  width = byte_size(boundary)
  size = byte_size(stream)
  immediate = match?(<<"--", ^boundary::binary-size(width), _::binary>>, stream)

  Temper.Portable.multipart_body(
    immediate,
    size,
    width,
    fn -> offset(:binary.match(stream, "\r\n--" <> boundary)) end,
    fn start -> offset(:binary.match(stream, "\r", scope: {start, size - start})) end,
    :done,
    {:ok, stream},
    fn
      pos, true ->
        <<body::binary-size(pos), "\r\n", rest::binary>> = stream
        {:done, body, rest}

      pos, false ->
        <<body::binary-size(pos), rest::binary>> = stream
        {:ok, body, rest}
    end
  )
end

defp offset(:nomatch), do: nil
defp offset({pos, _}), do: pos
