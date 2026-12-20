# Only run after the ordinary decoder rejects the input. Track the
# expected token and remaining UTF-8 suffix without constructing a tree.
defp temper_json_diagnostic(text) do
  case temper_json_spaces(temper_json_value(temper_json_spaces(text))) do
    "" -> "Invalid JSON"
    rest -> "Extraneous JSON `#{rest}`"
  end
catch
  {:json_expected, expected, rest} ->
    got = if rest == "", do: "end-of-file", else: "`#{rest}`"
    "Expected #{expected}, but got #{got}"
end

defp temper_json_spaces(<<c, rest::binary>>) when c in [9, 10, 13, 32],
  do: temper_json_spaces(rest)
defp temper_json_spaces(text), do: text

defp temper_json_value(<<"[", rest::binary>>), do: temper_json_open(temper_json_spaces(rest), 93)
defp temper_json_value(<<"{", rest::binary>>), do: temper_json_open(temper_json_spaces(rest), 125)
defp temper_json_value(<<34, rest::binary>>), do: temper_json_string(rest)
defp temper_json_value(<<"true", rest::binary>>), do: rest
defp temper_json_value(<<"false", rest::binary>>), do: rest
defp temper_json_value(<<"null", rest::binary>>), do: rest
defp temper_json_value(<<c, _::binary>> = text) when c in [?f, ?t],
  do: throw({:json_expected, "`false` or `true`", text})
defp temper_json_value(<<"n", _::binary>> = text), do: throw({:json_expected, "`null`", text})
defp temper_json_value(<<"-", rest::binary>>), do: temper_json_whole(rest)
defp temper_json_value(<<c, _::binary>> = text) when c in ?0..?9 or c == ?.,
  do: temper_json_whole(text)
defp temper_json_value(text), do: throw({:json_expected, "JSON value", text})

defp temper_json_open(<<c, rest::binary>>, c), do: rest
defp temper_json_open("", close), do: temper_json_close("", close)
defp temper_json_open(text, close), do: temper_json_member(text, close)

defp temper_json_member(text, close) do
  value = if close == 125 do
    case text do
      <<34, rest::binary>> ->
        case temper_json_spaces(temper_json_string(rest)) do
          <<":", tail::binary>> -> temper_json_spaces(tail)
          tail -> throw({:json_expected, "':'", tail})
        end
      _ -> throw({:json_expected, <<34>>, text})
    end
  else
    text
  end
  case temper_json_spaces(temper_json_value(value)) do
    <<",", tail::binary>> -> temper_json_member(temper_json_spaces(tail), close)
    tail -> temper_json_close(tail, close)
  end
end

defp temper_json_close(<<c, rest::binary>>, c), do: rest
defp temper_json_close(text, close), do: throw({:json_expected, "'#{<<close>>}'", text})

defp temper_json_string(""), do: throw({:json_expected, <<34>>, ""})
defp temper_json_string(<<34, rest::binary>>), do: rest
defp temper_json_string(<<92, ?u, rest::binary>>) do
  case rest do
    <<a::utf8, b::utf8, c::utf8, d::utf8, tail::binary>> ->
      unless Elixir.Enum.all?([a,b,c,d], &(&1 in ?0..?9 or &1 in ?a..?f or &1 in ?A..?F)),
        do: throw({:json_expected, "four hex digits", tail})
      temper_json_string(tail)
    _ -> throw({:json_expected, "four hex digits", rest})
  end
end
defp temper_json_string(<<92, c::utf8, rest::binary>>) when c in [34, 92, ?/, ?b, ?f, ?n, ?r, ?t],
  do: temper_json_string(rest)
defp temper_json_string(<<92, _::utf8, rest::binary>>), do: throw({:json_expected, "escape sequence", rest})
defp temper_json_string(<<92>>), do: throw({:json_expected, "escape sequence", ""})
defp temper_json_string(<<_::utf8, rest::binary>>), do: temper_json_string(rest)

defp temper_json_whole(<<"0", rest::binary>>), do: temper_json_fraction(rest)
defp temper_json_whole(text), do: temper_json_fraction(temper_json_digits(text, "digit"))
defp temper_json_digits(<<c, rest::binary>>, _) when c in ?0..?9, do: temper_json_more_digits(rest)
defp temper_json_digits(text, expected), do: throw({:json_expected, expected, text})
defp temper_json_more_digits(<<c, rest::binary>>) when c in ?0..?9, do: temper_json_more_digits(rest)
defp temper_json_more_digits(text), do: text
defp temper_json_fraction(<<".", rest::binary>>), do: temper_json_power(temper_json_digits(rest, "digit"))
defp temper_json_fraction(text), do: temper_json_power(text)
defp temper_json_power(<<c, rest::binary>>) when c in [?e, ?E] do
  case rest do
    "" -> throw({:json_expected, "sign or digit", ""})
    <<sign, digits::binary>> when sign in [?+, ?-] -> temper_json_digits(digits, "exponent digit")
    _ -> temper_json_digits(rest, "exponent digit")
  end
end
defp temper_json_power(text), do: text
