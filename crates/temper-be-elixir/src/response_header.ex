defp check_resp_header!(adapter, key, value) do
  check_header_case!(adapter, key)

  if invalid_header_key(key) do
    raise Plug.Conn.InvalidHeaderError,
          "header #{inspect(key)} contains a control feed (\\r), colon (:), newline (\\n) or null (\\x00)"
  end

  if invalid_header_value(value) do
    raise Plug.Conn.InvalidHeaderError,
          "value for header #{inspect(key)} contains control feed (\\r), newline (\\n) or null (\\x00): #{inspect(value)}"
  end
end
