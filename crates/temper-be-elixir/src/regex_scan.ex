# Search and output positions differ after an empty match. Move the search
# one scalar forward, leaving that character available to the next fragment.
defp temper_re_scan(regex, text, format, offset, last, acc) do
  size = byte_size(text)
  case offset <= size && temper_re_match(regex, text, offset) do
    %{full: %{begin: first, end: stop}} = hit ->
      part = binary_part(text, last, first - last)
      acc = if format, do: [format.(hit), part | acc], else: [part | acc]
      next = cond do
        stop == size and (first == stop or not is_nil(format)) -> size + 1
        first != stop -> stop
        true ->
          <<_::binary-size(stop), _::utf8, tail::binary>> = text
          size - byte_size(tail)
      end
      temper_re_scan(regex, text, format, next, stop, acc)
    _ ->
      parts = :lists.reverse([binary_part(text, last, size - last) | acc])
      if format, do: Elixir.IO.iodata_to_binary(parts), else: parts
  end
end
