defp temper_at_least(text, minimum) do
  cond do
    byte_size(text) < minimum -> false
    byte_size(text) >= 4 * minimum -> true
    true -> temper_count(text, 0, minimum) == minimum
  end
end
