# Count Unicode scalars, including a single step per malformed host byte.
# The limit lets hasAtLeast stop as soon as the answer is known.
defp temper_count(_, count, count), do: count
defp temper_count(<<>>, count, _), do: count

defp temper_count(<<_::utf8, rest::binary>>, count, limit),
  do: temper_count(rest, count + 1, limit)

defp temper_count(<<_, rest::binary>>, count, limit), do: temper_count(rest, count + 1, limit)
