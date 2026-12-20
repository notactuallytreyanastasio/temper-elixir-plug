@spec encode(Enumerable.t(), (term() -> binary())) :: binary()
def encode(values, encoder \\ &to_string/1) do
  IO.iodata_to_binary(query_value("", values, encoder))
end

defp query_value(field, %{__struct__: tag} = value, encoder) when is_atom(tag),
  do: query_scalar(field, value, encoder)

# Enumerate like Plug's Enum.flat_map. Map.to_list can reverse traversal
# order on large maps, changing both the bytes and the callback sequence.
defp query_value(field, values, encoder) when is_map(values),
  do: query_named(field, Enum.map(values, &Function.identity/1), encoder)

defp query_value(field, [first | _] = entries, encoder) when is_tuple(first),
  do: query_named(field, Enum.uniq_by(entries, &elem(&1, 0)), encoder)

defp query_value(field, values, encoder) when is_list(values) do
  Temper.Portable.query_fields(field, values, fn _ -> false end, fn _ -> nil end, fn
    _, item when is_map(item) and map_size(item) != 1 ->
      raise ArgumentError,
            "cannot encode maps inside lists when the map has 0 or more than 1 element, got: #{inspect(item)}"

    path, item ->
      query_value(path, item, encoder)
  end)
  |> Enum.intersperse(?&)
end

defp query_value(field, nil, _), do: [field, ?=]
defp query_value(field, value, encoder), do: query_scalar(field, value, encoder)

defp query_scalar(field, value, encoder),
  do: [field, ?=, URI.encode_www_form(encoder.(value))]

defp query_named(field, entries, encoder) do
  Temper.Portable.query_fields(
    field,
    entries,
    fn
      {_, value} when value in [[], %{}] -> true
      _ -> false
    end,
    fn {key, _} -> URI.encode_www_form(to_string(key)) end,
    fn path, {_, value} -> query_value(path, value, encoder) end
  )
  |> Enum.intersperse(?&)
end
