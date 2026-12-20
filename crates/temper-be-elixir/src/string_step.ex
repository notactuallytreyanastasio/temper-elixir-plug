defp temper_step(text, index, -1),
  do: temper_boundary(text, Elixir.Kernel.min(index, byte_size(text)) - 1)

defp temper_step(text, index, 1) when index >= byte_size(text), do: byte_size(text)

defp temper_step(text, index, 1) do
  offset = temper_boundary(text, index)

  case text do
    <<_::binary-size(offset), _::utf8, rest::binary>> -> byte_size(text) - byte_size(rest)
    _ -> offset + 1
  end
end
