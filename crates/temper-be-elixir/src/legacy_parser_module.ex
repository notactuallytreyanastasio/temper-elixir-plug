defp parser_module(Plug.Parsers.JSON), do: :temper_json
defp parser_module(Plug.Parsers.MULTIPART), do: :temper_multipart
defp parser_module(Plug.Parsers.URLENCODED), do: :temper_form

defp parser_module(name) do
  case Atom.to_string(name) do
    "Elixir." <> _ ->
      name

    short ->
      case String.upcase(short) do
        "JSON" -> :temper_json
        "MULTIPART" -> :temper_multipart
        "URLENCODED" -> :temper_form
        other -> Module.concat(Plug.Parsers, other)
      end
  end
end
