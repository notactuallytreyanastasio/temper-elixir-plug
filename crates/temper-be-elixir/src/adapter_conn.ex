@doc "Build a connection from a server adapter and a URI with a trusted scheme."
@spec conn(Plug.Conn.adapter(), Plug.Conn.method(), URI.t(), :inet.ip_address(), Plug.Conn.headers()) :: Plug.Conn.t()
def conn(adapter, method, uri, remote_ip, req_headers) do
  %URI{path: path, host: host, port: port, query: query, scheme: scheme} = uri

  Temper.Portable.build_request(path, query, fn parts, query_string ->
    %Plug.Conn{
      adapter: adapter,
      host: host,
      method: method,
      owner: self(),
      path_info: parts,
      port: port,
      remote_ip: remote_ip,
      query_string: query_string,
      req_headers: req_headers,
      request_path: path,
      scheme: String.to_atom(scheme)
    }
  end)
end
