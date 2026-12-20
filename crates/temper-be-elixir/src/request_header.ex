defp check_req_header!(_, "host", _) do
  raise Plug.Conn.InvalidHeaderError, ~s(set the host header with %Plug.Conn{conn | host: "example.com"})
end

defp check_req_header!(adapter, key, _), do: check_header_case!(adapter, key)
