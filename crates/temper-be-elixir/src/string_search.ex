defp temper_search(text, target, start) when start > byte_size(text),
  do: if(target == "", do: start, else: -1)

defp temper_search(text, target, start) do
  first = temper_boundary(text, start)
  offset = if first < start, do: temper_step(text, first, 1), else: start

  if target == "" do
    offset
  else
    case :binary.match(text, target, scope: {offset, byte_size(text) - offset}) do
      {index, _} -> index
      :nomatch -> -1
    end
  end
end
