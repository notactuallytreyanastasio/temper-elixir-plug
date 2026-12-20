# The producer handle selects the representation. Keep numbers typed until
# this point so an Int64 does not become an Int32 on a tree round trip.
defp temper_json_event(state, key, event) do
  case key do
    {:temper_json_tree, _} ->
      Elixir.Map.update!(state, key, fn {stack, error} ->
        {temper_json_push(stack, event), error}
      end)

    {:temper_json, _} ->
      encoded = case event do
        {:key, name} -> {:key, temper_json_quote(name)}
        {:json_string, text} -> {:value, temper_json_quote(text)}
        {:json_null, _} -> {:value, "null"}
        {:json_float, x} -> {:value, temper_float_string(x)}
        {_, x} -> {:value, Elixir.Kernel.to_string(x)}
        delimiter -> delimiter
      end
      temper_json_emit(state, key, encoded)
  end
end

defp temper_json_push(stack, open) when open in [:array, :object], do: [[] | stack]
defp temper_json_push([], _), do: []
defp temper_json_push([items | rest], :end_array),
  do: temper_json_push(rest, {:json_array, :lists.reverse(items)})
defp temper_json_push([items | rest], :end_object) do
  properties = items |> :lists.reverse() |> Elixir.Enum.chunk_every(2, 2, :discard)
    |> Elixir.Enum.take_while(fn [key, _] -> elem(key, 0) == :json_string end)
    |> :lists.reverse()
    |> Elixir.Enum.reduce(%{}, fn [{_, _, key}, value], acc ->
      Elixir.Map.update(acc, key, [value], &[value | &1])
    end)
  temper_json_push(rest, {:json_object, properties})
end
defp temper_json_push(stack, {:key, name}), do: temper_json_push(stack, {:json_string, name})
defp temper_json_push([items | rest], {tag, value}),
  do: [[{tag, make_ref(), value} | items] | rest]
