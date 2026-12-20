defp temper_scalar(code) when code in 0..0x10FFFF and code not in 0xD800..0xDFFF,
  do: <<code::utf8>>

defp temper_scalar(_), do: throw(:temper_bubble)
