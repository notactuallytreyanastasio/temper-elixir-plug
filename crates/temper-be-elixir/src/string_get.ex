defp temper_get(text, index) do
  offset = temper_boundary(text, index)

  case text do
    <<_::binary-size(offset), code::utf8, _::binary>> -> code
    _ -> :binary.at(text, offset)
  end
end
