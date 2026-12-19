# Skip UTF-8 continuation bytes. Clamp indices taken from another string.
defp temper_boundary(_text, i, _step) when i <= 0, do: 0
defp temper_boundary(text, i, _step) when i >= byte_size(text), do: byte_size(text)
defp temper_boundary(text, i, step) do
  if :binary.at(text, i) in 128..191, do: temper_boundary(text, i + step, step), else: i
end
