defp temper_get(text, index) do
  offset = temper_boundary(text, index, -1)
  <<_::binary-size(offset), code::utf8, _::binary>> = text
  code
end
