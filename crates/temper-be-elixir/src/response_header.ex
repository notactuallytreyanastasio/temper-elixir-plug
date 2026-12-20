defp check_resp_header!(adapter, key, value) do
  check_header_case!(adapter, key)

  if :binary.match(key, [":", "\n", "\r", "\0"]) != :nomatch do
    raise Plug.Conn.InvalidHeaderError,
          "header #{inspect(key)} contains a control feed (\\r), colon (:), newline (\\n) or null (\\x00)"
  end

  if :binary.match(value, ["\n", "\r", "\0"]) != :nomatch do
    raise Plug.Conn.InvalidHeaderError,
          "value for header #{inspect(key)} contains control feed (\\r), newline (\\n) or null (\\x00): #{inspect(value)}"
  end
end
