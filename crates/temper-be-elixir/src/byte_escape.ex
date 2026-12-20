@spec escape_bytes(String.t()) :: String.t()
def escape_bytes(data) when is_binary(data) do
  IO.iodata_to_binary(escape_bytes_to_iodata(data))
end

@spec escape_bytes_to_iodata(String.t()) :: iodata()
def escape_bytes_to_iodata(<<>>), do: []

def escape_bytes_to_iodata(data) when is_binary(data),
  do: escape_bytes_to_iodata(data, data, 0, [])

for {byte, replacement} <- :byte_replacements do
  defp escape_bytes_to_iodata(<<unquote(byte), rest::binary>>, data, start, acc) do
    next = byte_size(data) - byte_size(rest)
    size = next - start - 1

    chunks =
      if size == 0 do
        [acc | unquote(replacement)]
      else
        [acc, binary_part(data, start, size) | unquote(replacement)]
      end

    escape_bytes_to_iodata(rest, data, next, chunks)
  end
end

defp escape_bytes_to_iodata(<<_, rest::binary>>, data, start, acc),
  do: escape_bytes_to_iodata(rest, data, start, acc)

defp escape_bytes_to_iodata(<<>>, data, 0, []), do: data
defp escape_bytes_to_iodata(<<>>, data, start, acc) when start == byte_size(data), do: acc

defp escape_bytes_to_iodata(<<>>, data, start, acc),
  do: [acc | binary_part(data, start, byte_size(data) - start)]
