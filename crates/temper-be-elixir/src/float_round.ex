defp temper_round(x) when is_atom(x), do: x
defp temper_round(x) do
  # Round halfway cases to the even integer and retain negative zero.
  n = :erlang.round(x)
  even = if rem(n, 2) != 0 and abs(x - n) == 0.5, do: trunc(x), else: n
  if even == 0, do: x * 0.0, else: :erlang.float(even)
end
