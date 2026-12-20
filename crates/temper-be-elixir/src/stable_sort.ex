# The interpreter merges adjacent runs bottom-up. Ask about the right
# item first and take the left on ties, even for inconsistent comparators.
defp temper_sorted(items, compare) do
  before = fn left, right -> compare.(right, left) >= 0 end
  temper_merge_runs(Elixir.Enum.map(items, &[&1]), before)
end

defp temper_merge_runs([], _), do: []
defp temper_merge_runs([items], _), do: items

defp temper_merge_runs(runs, before) do
  runs
  |> Elixir.Enum.chunk_every(2)
  |> Elixir.Enum.map(fn
    [left, right] -> :lists.merge(before, left, right)
    [last] -> last
  end)
  |> temper_merge_runs(before)
end
