@spec delete_req_cookie(Plug.Conn.t(), binary()) :: Plug.Conn.t()
def delete_req_cookie(%Plug.Conn{req_cookies: %kind{}} = conn, key)
    when kind in :temper_unfetched_types and is_binary(key) do
  %{conn | req_headers: Temper.Portable.delete_request_cookie(conn.req_headers, key)}
end

def delete_req_cookie(_, key) when is_binary(key) do
  raise ArgumentError, "cannot put/delete request cookies after cookies were fetched"
end

@spec put_req_cookie(Plug.Conn.t(), binary(), binary()) :: Plug.Conn.t()
def put_req_cookie(conn, key, value) when is_binary(key) and is_binary(value) do
  conn = delete_req_cookie(conn, key)
  %{conn | req_headers: [{"cookie", key <> "=" <> value} | conn.req_headers]}
end

@spec recycle_cookies(Plug.Conn.t(), Plug.Conn.t()) :: Plug.Conn.t()
def recycle_cookies(next, previous) do
  request = Temper.Connection.fetch_cookies(previous).req_cookies
  changes = for {key, attrs} <- Temper.Connection.get_resp_cookies(previous), do: {key, attrs[:value] || nil}

  request
  |> Temper.Portable.response_cookies(changes)
  |> Enum.reduce(next, fn {key, value}, conn -> put_req_cookie(conn, key, value) end)
end

@spec init_test_session(Plug.Conn.t(), %{optional(String.t() | atom()) => any()}) :: Plug.Conn.t()
def init_test_session(conn, entries) do
  Temper.Portable.init_test_session(
    !!conn.private[:plug_session_fetch],
    fn -> Temper.Connection.fetch_session(conn) end,
    fn ->
      conn
      |> Temper.Connection.put_private(:plug_session, %{})
      |> Temper.Connection.put_private(:plug_session_fetch, :done)
    end,
    fn initial ->
      Enum.reduce(entries, initial, fn {key, value}, current ->
        Temper.Connection.put_session(current, key, value)
      end)
    end
  )
end
