@spec fetch_session(Plug.Conn.t(), Keyword.t()) :: Plug.Conn.t()
def fetch_session(%Plug.Conn{private: private} = conn, _opts \\ []) do
  entry = Map.fetch(private, :plug_session_fetch)

  Temper.Portable.resolve_session(
    conn, entry != :error, entry == {:ok, :done},
    &fetch_cookies/1,
    fn ready ->
      {:ok, fetch} = entry
      fetch.(ready)
    end,
    fn -> raise ArgumentError, "cannot fetch session without a configured session plug" end
  )
end

@spec get_session(Plug.Conn.t()) :: %{optional(String.t()) => any()}
def get_session(%Plug.Conn{private: private}) do
  Temper.Portable.get_entry(private, :plug_session, nil) || raise ArgumentError, "session not fetched, call fetch_session/2"
end

@spec get_session(Plug.Conn.t(), String.t() | atom(), any()) :: any()
def get_session(conn, key, default \\ nil) when is_atom(key) or is_binary(key) do
  Temper.Portable.get_entry(get_session(conn), session_key(key), default)
end

@spec put_session(Plug.Conn.t(), String.t() | atom(), any()) :: Plug.Conn.t()
def put_session(%Plug.Conn{state: state}, _, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def put_session(conn, key, value) when is_atom(key) or is_binary(key) do
  store_session(conn, Temper.Portable.put_entry(get_session(conn), session_key(key), value))
end

@spec delete_session(Plug.Conn.t(), String.t() | atom()) :: Plug.Conn.t()
def delete_session(%Plug.Conn{state: state}, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def delete_session(conn, key) when is_atom(key) or is_binary(key) do
  store_session(conn, Temper.Portable.delete_entry(get_session(conn), session_key(key)))
end

@spec clear_session(Plug.Conn.t()) :: Plug.Conn.t()
def clear_session(conn) do
  _ = get_session(conn)
  store_session(conn, %{})
end

@spec configure_session(Plug.Conn.t(), Keyword.t()) :: Plug.Conn.t()
def configure_session(%Plug.Conn{state: state}, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def configure_session(conn, opts) do
  _ = get_session(conn)

  case Temper.Portable.session_action(:renew, :drop, :ignore, nil, &(!!opts[&1])) do
    nil -> conn
    action -> %{conn | private: Temper.Portable.put_entry(conn.private, :plug_session_info, action)}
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
