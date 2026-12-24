@behaviour Plug
@cookie_options [:domain, :max_age, :path, :secure, :http_only, :extra, :same_site]

@impl true
def init(opts) do
  store = Temper.Store.resolve(opts)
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
  %{store: _, store_config: _, key: _} = config
  Temper.Connection.put_private(conn, :plug_session_fetch, &load_session(&1, config))
end

defp load_session(conn, config) do
  cookie = Temper.Connection.get_cookies(conn)[config.key]
  fetch = fn -> {_, _} = config.store.get(conn, cookie, config.store_config) end
  overrides = Temper.Portable.get_entry(conn.private, :plug_session, %{})
  {sid, session} = Temper.Portable.load_session(!!cookie, fetch, nil, overrides)

  conn
  |> Temper.Connection.put_private(:plug_session, session)
  |> Temper.Connection.put_private(:plug_session_fetch, :done)
  |> Temper.Connection.register_before_send(&commit_session(&1, sid, config))
end
