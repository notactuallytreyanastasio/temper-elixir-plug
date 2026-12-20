defp temper_slice(text, start, stop) do
  first = temper_boundary(text, start)
  last = temper_boundary(text, stop)
  binary_part(text, first, max(0, last - first))
end
