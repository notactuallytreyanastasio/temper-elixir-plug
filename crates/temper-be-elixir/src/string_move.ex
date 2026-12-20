defp temper_move(_, index, 0), do: index

defp temper_move(text, index, by) do
  step = if by > 0, do: 1, else: -1

  case temper_step(text, index, step) do
    ^index -> index
    next -> temper_move(text, next, by - step)
  end
end
