defp temper_json_emit(state, key, event) do
  Elixir.Map.update!(state, key, &temper_json_step(&1, event))
end

defp temper_json_step({[top | rest], parts}, :end_object) when top in [:object, :property],
  do: {rest, ["}" | parts]}

defp temper_json_step({[top | rest], parts}, :end_array) when top in [:array, :element],
  do: {rest, ["]" | parts]}

defp temper_json_step({[top | rest], parts}, {:key, name}) when top in [:object, :property] do
  sep = if top == :property, do: ",", else: ""
  {[:key | rest], [[sep, name, ":"] | parts]}
end

defp temper_json_step({[top | rest], parts}, event)
     when event in [:object, :array] or elem(event, 0) == :value do
  {parent, sep} =
    case top do
      :root -> {:done, ""}
      :array -> {:element, ""}
      :element -> {:element, ","}
      :key -> {:property, ""}
      :object -> {:object, ""}
      _ -> {:invalid, ""}
    end
  stack = [parent | rest]
  case event do
    :object -> {[:object | stack], [[sep, "{"] | parts]}
    :array -> {[:array | stack], [[sep, "["] | parts]}
    {:value, bytes} -> {stack, [[sep, bytes] | parts]}
  end
end

defp temper_json_step(_, _), do: :invalid
