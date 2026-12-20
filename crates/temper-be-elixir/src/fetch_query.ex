def fetch_query_params(conn, opts \\ [])

def fetch_query_params(
      %Plug.Conn{query_params: %Plug.Conn.Unfetched{}, query_string: raw} = conn,
      opts
    ) do
  limit = Keyword.get(opts, :length, 1_000_000)
  size = byte_size(raw)

  if size > limit do
    raise Plug.Conn.InvalidQueryError,
      message: "maximum query string length is #{limit}, got a query with #{size} bytes",
      plug_status: 414
  end

  query =
    Temper.Decoder.decode(
      raw,
      %{},
      Plug.Conn.InvalidQueryError,
      Keyword.get(opts, :validate_utf8, true)
    )

  existing =
    case conn.params do
      %Plug.Conn.Unfetched{} -> nil
      %{} = params -> params
    end

  %{conn | query_params: query, params: Temper.Portable.query_params(query, existing)}
end

def fetch_query_params(%Plug.Conn{} = conn, _), do: conn
