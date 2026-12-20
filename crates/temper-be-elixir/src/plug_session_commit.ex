defp commit_session(conn, sid, config) do
  case conn.private[:plug_session_info] do
    action when action in [nil, :ignore, :write, :renew, :drop] ->
      Temper.Portable.commit_session(
        conn,
        sid,
        nil,
        !!sid,
        action == :write,
        action == :drop,
        action == :renew,
        fn id -> config.store.delete(conn, id, config.store_config) end,
        fn -> Temper.Connection.delete_resp_cookie(conn, config.key, config.cookie_opts) end,
        fn id ->
          value = config.store.put(conn, id, conn.private.plug_session, config.store_config)
          Temper.Connection.put_resp_cookie(conn, config.key, value, config.cookie_opts)
        end
      )
  end
end
