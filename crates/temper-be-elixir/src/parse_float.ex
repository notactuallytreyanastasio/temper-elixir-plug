# Float.parse accepts a prefix and a leading plus. Temper requires a complete
# JSON number, with three additional spellings for non-finite values.
defp temper_parse_float(text) do
  case Elixir.String.trim(text) do
    "NaN" ->
      :temper_nan

    "Infinity" ->
      :temper_infinity

    "-Infinity" ->
      :temper_negative_infinity

    number ->
      unless Elixir.Regex.match?(
               ~r/\A-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?\z/,
               number
             ),
             do: throw(:temper_bubble)

      case Elixir.Float.parse(number) do
        {value, ""} ->
          value

        :error ->
          if Elixir.String.starts_with?(number, "-"),
            do: :temper_negative_infinity,
            else: :temper_infinity
      end
  end
end
