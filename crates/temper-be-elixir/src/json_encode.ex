defp temper_json_encode(state, adapter, value, producer) do
  case adapter do
    {:json_nullable, _, _} ->
      {nil, temper_json_event(state, producer, temper_json_nullable(adapter, value))}
    {:json_list, _, item} ->
      state = temper_json_event(state, producer, :array)
      state = Elixir.Enum.reduce(value, state, fn x, acc ->
        {_, next} = temper_json_encode(acc, item, x, producer)
        next
      end)
      {nil, temper_json_event(state, producer, :end_array)}
    %module{} -> module.encode_to_json(state, adapter, value, producer)
  end
end
