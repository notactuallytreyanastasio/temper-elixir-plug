def fetch_session(%Plug.Conn{private: private} = conn, _opts \\ []) do
  case Map.fetch(private, :plug_session_fetch) do
    {:ok, :done} -> conn
    {:ok, fetch} -> fetch.(fetch_cookies(conn))
    :error -> raise ArgumentError, "cannot fetch session without a configured session plug"
  end
end

def get_session(%Plug.Conn{private: private}) do
  private[:plug_session] || raise ArgumentError, "session not fetched, call fetch_session/2"
end

def get_session(conn, key, default \\ nil) when is_atom(key) or is_binary(key) do
  Map.get(get_session(conn), session_key(key), default)
end

def put_session(%Plug.Conn{state: state}, _, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def put_session(conn, key, value) when is_atom(key) or is_binary(key) do
  store_session(conn, Map.put(get_session(conn), session_key(key), value))
end

def delete_session(%Plug.Conn{state: state}, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def delete_session(conn, key) when is_atom(key) or is_binary(key) do
  store_session(conn, Map.delete(get_session(conn), session_key(key)))
end

def clear_session(conn) do
  _ = get_session(conn)
  store_session(conn, %{})
end

def configure_session(%Plug.Conn{state: state}, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def configure_session(conn, opts) do
  _ = get_session(conn)

  case Temper.Portable.session_action(:renew, :drop, :ignore, nil, &(!!opts[&1])) do
    nil -> conn
    action -> %{conn | private: Map.put(conn.private, :plug_session_info, action)}
  end
end

defp session_key(key) when is_atom(key), do: Atom.to_string(key)
defp session_key(key), do: key

defp store_session(conn, session) do
  private =
    Temper.Portable.store_session(
      conn.private,
      :plug_session,
      session,
      :plug_session_info,
      :write
    )

  %{conn | private: private}
end
