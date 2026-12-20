# Indices borrowed from another string can point inside a UTF-8 scalar.
# Only back up when a complete scalar spans the requested offset. An
# isolated continuation byte from a host binary is a separate unit.
defp temper_boundary(_text, i) when i <= 0, do: 0
defp temper_boundary(text, i) when i >= byte_size(text), do: byte_size(text)

defp temper_boundary(text, i) do
  if :binary.at(text, i) in 128..191 do
    temper_boundary(text, i, max(0, i - 3))
  else
    i
  end
end

defp temper_boundary(_, i, i), do: i

defp temper_boundary(text, i, start) do
  case text do
    <<_::binary-size(start), _::utf8, rest::binary>> when byte_size(text) - byte_size(rest) > i ->
      start

    _ ->
      temper_boundary(text, i, start + 1)
  end
end
