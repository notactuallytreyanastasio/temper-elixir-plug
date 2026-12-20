# Text producers accept a complete value even when trailing input is invalid.
# Keep the ordered pairs until rendering so duplicate names stay interleaved.
defp temper_json_normalize(state, text, key) do
  tree = temper_json_parse(text, :text)
  temper_json_emit(state, key, {:value, temper_json_render(tree)})
catch
  :temper_bubble ->
    # Temper emits the opening event before parsing the first member.
    # Keep the container open so an outer finish cannot silently omit it.
    case Elixir.Regex.run(~r/\A[ \t\r\n]*([\[{])/, text) do
      [_, "["] -> temper_json_emit(state, key, :array)
      [_, "{"] -> temper_json_emit(state, key, :object)
      _ -> state
    end
end

defp temper_json_render({:json_object, _, pairs}) do
  members = Elixir.Enum.map_intersperse(pairs, ",", fn {key, value} ->
    [temper_json_quote(key), ":", temper_json_render(value)]
  end)
  ["{", members, "}"]
end
defp temper_json_render({:json_array, _, values}),
  do: ["[", Elixir.Enum.map_intersperse(values, ",", &temper_json_render/1), "]"]
defp temper_json_render({:json_string, _, value}), do: temper_json_quote(value)
defp temper_json_render({:json_null, _, _}), do: "null"
defp temper_json_render({:json_boolean, _, value}), do: Elixir.Kernel.to_string(value)
defp temper_json_render(number), do: temper_json_number_text(number)
