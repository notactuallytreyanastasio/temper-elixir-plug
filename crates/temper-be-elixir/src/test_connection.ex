@spec conn(Plug.Conn.t(), atom() | binary(), URI.t() | binary(), term()) :: Plug.Conn.t()
def conn(%Plug.Conn{} = base, method, url, input) do
  receive do
    {:plug_conn, :sent} -> :ok
  after
    0 -> :ok
  end

  uri = URI.parse(url)

  if is_binary(uri.path) and not String.starts_with?(uri.path, "/") do
    IO.warn(~s(the URI path used in plug tests must start with "/", got: ) <> inspect(uri.path))
  end

  verb = String.upcase(to_string(method))
  {body, fields} = request_fields(input, verb, uri.query || "", base.req_headers)
  loopback = {127, 0, 0, 1}

  state = %{
    ref: make_ref(),
    owner: self(),
    method: verb,
    params: fields[:params],
    req_body: body,
    chunks: nil,
    http_protocol: metadata(base.adapter, :get_http_protocol, :"HTTP/1.1"),
    peer_data:
      metadata(base.adapter, :get_peer_data, %{address: loopback, port: 111_317, ssl_cert: nil}),
    sock_data: metadata(base.adapter, :get_sock_data, %{address: loopback, port: 111_318}),
    ssl_data: metadata(base.adapter, :get_ssl_data, nil)
  }

  %{
    base
    | adapter: {__MODULE__, state},
      owner: state.owner,
      method: verb,
      host: uri.host || base.host || "www.example.com",
      port: uri.port || if(base.port == 0, do: 80, else: base.port),
      remote_ip: base.remote_ip || loopback,
      scheme: String.to_atom(String.downcase(uri.scheme || "http")),
      request_path: uri.path,
      path_info: Temper.Portable.split_path(uri.path || ""),
      req_headers: fields.headers,
      query_string: fields.query,
      params: fields[:params] || %Plug.Conn.Unfetched{aspect: :params},
      body_params: fields[:body_params] || %Plug.Conn.Unfetched{aspect: :body_params},
      query_params: fields[:query_params] || %Plug.Conn.Unfetched{aspect: :query_params}
  }
end

defp metadata({Plug.MissingAdapter, _}, _, default), do: default
defp metadata({adapter, payload}, callback, _), do: apply(adapter, callback, [payload])

defp request_fields(input, _, query, headers) when is_nil(input) or is_binary(input),
  do: {input || "", %{query: query, headers: headers}}

defp request_fields(input, verb, query, headers) when is_list(input),
  do: request_fields(Map.new(input), verb, query, headers)

defp request_fields(input, verb, query, headers) when is_map(input) do
  original = Temper.Query.decode(query)

  Temper.Portable.test_params(
    verb,
    original,
    &normalize_param(input, &1),
    fn params, encoded ->
      {"",
       %{
         params: params,
         query_params: params,
         query: Temper.Query.encode(encoded),
         headers: headers
       }}
    end,
    fn params, body ->
      default = {"content-type", "multipart/mixed; boundary=plug_conn_test"}
      type = List.keyfind(headers, "content-type", 0, default)

      {"--plug_conn_test--",
       %{
         params: params,
         query_params: original,
         body_params: body,
         query: query,
         headers: List.keystore(headers, "content-type", 0, type)
       }}
    end
  )
end

defp normalize_param(value, _) when is_struct(value) or is_function(value), do: value
defp normalize_param([{_, _} | _] = pairs, strings), do: normalize_pairs(pairs, strings)
defp normalize_param([_ | _] = list, strings), do: Enum.map(list, &normalize_param(&1, strings))
defp normalize_param(map, strings) when is_map(map), do: normalize_pairs(map, strings)
defp normalize_param(value, true), do: to_string(value)
defp normalize_param(value, false), do: value

defp normalize_pairs(pairs, strings) do
  Map.new(pairs, fn {key, value} -> {to_string(key), normalize_param(value, strings)} end)
end
