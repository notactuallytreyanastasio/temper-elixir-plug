defp commit_session(conn, sid, config) do
  case Temper.Portable.get_entry(conn.private, :plug_session_info, nil) do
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
          data = Temper.Portable.get_entry(conn.private, :plug_session, nil)
          value = config.store.put(conn, id, data, config.store_config)
          Temper.Connection.put_resp_cookie(conn, config.key, value, config.cookie_opts)
        end
      )
  end
end
