defp temper_slice(text, start, stop) do
  first = temper_boundary(text, start, 1)
  last = temper_boundary(text, stop, -1)
  binary_part(text, first, max(0, last - first))
end
