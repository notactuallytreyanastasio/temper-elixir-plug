# Temper follows Kotlin whitespace, including U+001C..U+001F, excluding U+0085.
defp temper_trim_start(<<c::utf8, tail::binary>>)
     when c in 9..13 or c in 28..32 or c in 8192..8202 or
            c in [160, 5760, 8232, 8233, 8239, 8287, 12288],
     do: temper_trim_start(tail)

defp temper_trim_start(rest), do: rest

defp temper_parse_integer(text, base, limit) when base in 2..36 do
  case temper_trim_start(text) do
    <<?-, rest::binary>> -> -temper_digits(rest, base, limit, nil)
    <<?+, rest::binary>> -> temper_digits(rest, base, limit - 1, nil)
    rest -> temper_digits(rest, base, limit - 1, nil)
  end
end

defp temper_parse_integer(_, _, _), do: throw(:temper_bubble)

# Stop at overflow so a long input cannot allocate an unbounded integer.
defp temper_digits(<<c, tail::binary>> = text, base, limit, acc) do
  digit =
    cond do
      c in ?0..?9 -> c - ?0
      c in ?a..?z -> c - ?a + 10
      c in ?A..?Z -> c - ?A + 10
      true -> nil
    end

  cond do
    is_nil(digit) and not is_nil(acc) and temper_trim_start(text) == "" -> acc
    is_nil(digit) or digit >= base -> throw(:temper_bubble)
    true ->
      value = (acc || 0) * base + digit
      if value > limit, do: throw(:temper_bubble)
      temper_digits(tail, base, limit, value)
  end
end

defp temper_digits("", _, _, nil), do: throw(:temper_bubble)
defp temper_digits("", _, _, acc), do: acc
