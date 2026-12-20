@type http_protocol :: :"HTTP/1" | :"HTTP/1.1" | :"HTTP/2" | atom()
@type payload :: term()
@type peer_data :: %{address: :inet.ip_address(), port: :inet.port_number(), ssl_cert: binary() | nil}
@type sock_data :: %{address: :inet.ip_address(), port: :inet.port_number()}
@type ssl_data :: :ssl.connection_info() | nil

@callback send_resp(payload(), status :: Plug.Conn.status(), headers :: Plug.Conn.headers(), body :: Plug.Conn.body()) ::
            {:ok, sent_body :: binary() | nil, payload()}
@callback send_file(payload(), status :: Plug.Conn.status(), headers :: Plug.Conn.headers(), file :: binary(), offset :: integer(), length :: integer() | :all) ::
            {:ok, sent_body :: binary() | nil, payload()}
@callback send_chunked(payload(), status :: Plug.Conn.status(), headers :: Plug.Conn.headers()) ::
            {:ok, sent_body :: binary() | nil, payload()}
@callback chunk(payload(), body :: Plug.Conn.body()) ::
            :ok | {:ok, sent_body :: binary() | nil, payload()} | {:error, term()}
@callback read_req_body(payload(), options :: Keyword.t()) ::
            {:ok, data :: binary(), payload()} | {:more, data :: binary(), payload()} | {:error, term()}
@callback push(payload(), path :: String.t(), headers :: Keyword.t()) :: :ok | {:error, term()}
@callback inform(payload(), status :: Plug.Conn.status(), headers :: Keyword.t()) ::
            :ok | {:ok, payload()} | {:error, term()}
@callback upgrade(payload(), protocol :: atom(), opts :: term()) :: {:ok, payload()} | {:error, term()}
@callback get_peer_data(payload()) :: peer_data()
@callback get_sock_data(payload()) :: sock_data()
@callback get_ssl_data(payload()) :: ssl_data()
@callback get_http_protocol(payload()) :: http_protocol()
@optional_callbacks push: 3, get_sock_data: 1, get_ssl_data: 1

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
