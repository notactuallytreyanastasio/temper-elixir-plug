@spec parse_headers(binary(), binary()) ::
        :more | {:more, binary()} | {:ok, :temper_header_type, binary()} | {:done, binary()}
def parse_headers(stream, boundary) do
  {prefixed, data} =
    case stream do
      "--" <> rest -> {true, rest}
      _ -> {false, stream}
    end

  width = byte_size(boundary)
  size = byte_size(data)
  immediate = prefixed and match?(<<^boundary::binary-size(width), _::binary>>, data)
  suffix = fn pos -> binary_part(data, pos, size - pos) end

  Temper.Portable.multipart_headers(
    prefixed,
    immediate,
    size,
    width,
    fn ->
      case :binary.match(data, "\r\n--" <> boundary) do
        :nomatch -> nil
        {pos, length} -> pos + length
      end
    end,
    fn pos -> match?("--" <> _, suffix.(pos)) end,
    fn pos -> :binary.match(suffix.(pos), "\r\n\r\n") != :nomatch end,
    :more,
    fn pos -> {:more, suffix.(pos)} end,
    fn pos -> {:done, suffix.(pos)} end,
    fn pos -> header_block(suffix.(pos)) end
  )
end

defp header_block("\r\n\r\n" <> rest), do: {:ok, [], rest}
defp header_block("\r\n" <> rest), do: header_name(rest, [], "")

defp header_name(":" <> rest, fields, key), do: header_start(rest, fields, key)

defp header_name(<<byte, rest::binary>>, fields, key) when byte in [9, 32],
  do: header_space(rest, fields, key)

defp header_name(<<byte, rest::binary>>, fields, key) do
  lower = if byte in ?A..?Z, do: byte + 32, else: byte
  header_name(rest, fields, <<key::binary, lower>>)
end

defp header_space(<<byte, rest::binary>>, fields, key) do
  case byte do
    ?: -> header_start(rest, fields, key)
    ws when ws in [9, 32] -> header_space(rest, fields, key)
  end
end

defp header_start(<<byte, rest::binary>>, fields, key) when byte in [9, 32],
  do: header_start(rest, fields, key)

defp header_start(data, fields, key), do: header_value(data, fields, key, "")

defp header_value("\r" <> tail, fields, key, value) do
  case tail do
    "\n\r\n" <> body -> {:ok, [{key, value} | fields], body}
    <<"\n", ws, rest::binary>> when ws in [9, 32] -> header_value(rest, fields, key, value)
    "\n" <> rest -> header_name(rest, [{key, value} | fields], "")
  end
end

defp header_value(<<byte, rest::binary>>, fields, key, value),
  do: header_value(rest, fields, key, <<value::binary, byte>>)
