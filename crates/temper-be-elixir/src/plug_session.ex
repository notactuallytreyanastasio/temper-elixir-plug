@behaviour Plug
@cookie_options [:domain, :max_age, :path, :secure, :http_only, :extra, :same_site]

@impl true
def init(opts) do
  store = Plug.Session.Store.get(Keyword.fetch!(opts, :store))
  key = Keyword.fetch!(opts, :key)
  {cookies, store_opts} = Keyword.split(opts, @cookie_options)

  %{
    key: key,
    cookie_opts: cookies,
    store: store,
    store_config: store.init(Keyword.drop(store_opts, [:store, :key]))
  }
end

@impl true
def call(conn, config) do
  Temper.Connection.put_private(conn, :plug_session_fetch, &load_session(&1, config))
end

defp load_session(conn, config) do
  {sid, stored} =
    if cookie = Temper.Connection.get_cookies(conn)[config.key] do
      config.store.get(conn, cookie, config.store_config)
    else
      {nil, %{}}
    end

  session = Map.merge(stored, Map.get(conn.private, :plug_session, %{}))

  conn
  |> Temper.Connection.put_private(:plug_session, session)
  |> Temper.Connection.put_private(:plug_session_fetch, :done)
  |> Temper.Connection.register_before_send(&commit_session(&1, sid, config))
end

defp commit_session(conn, sid, config) do
  case conn.private[:plug_session_info] do
    action when action in [nil, :ignore] ->
      conn

    action when action in [:write, :renew, :drop] ->
      Temper.Portable.commit_session(
        conn,
        !!sid,
        action == :drop,
        action == :renew,
        fn -> config.store.delete(conn, sid, config.store_config) end,
        fn -> Temper.Connection.delete_resp_cookie(conn, config.key, config.cookie_opts) end,
        fn fresh ->
          id = if fresh, do: nil, else: sid
          value = config.store.put(conn, id, conn.private.plug_session, config.store_config)
          Temper.Connection.put_resp_cookie(conn, config.key, value, config.cookie_opts)
        end
      )
  end
end
