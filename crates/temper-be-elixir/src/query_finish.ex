@spec decode_done(decoder(), Enumerable.t()) :: %{optional(String.t()) => term()}
def decode_done(%{root: entries} = decoder, initial \\ []) do
  finish_group(entries, decoder, true, Map.new(Enum.to_list(initial)))
end

defp finish_group(entries, decoder, root, initial) do
  Temper.Portable.query_finish(
    entries, root, initial, [], &match?([:pointer | _], &1),
    fn
      [:pointer | group] -> finish_group(Map.fetch!(decoder, group), decoder, false, %{})
      value -> value
    end,
    &Map.put_new/3, fn acc, item -> [item | acc] end
  )
end
