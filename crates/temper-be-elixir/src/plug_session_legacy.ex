defp commit_session(conn, sid, config) do
  case Temper.Portable.get_entry(conn.private, :plug_session_info, nil) do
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
          data = Temper.Portable.get_entry(conn.private, :plug_session, nil)
          value = config.store.put(conn, id, data, config.store_config)
          Temper.Connection.put_resp_cookie(conn, config.key, value, config.cookie_opts)
        end
      )
  end
end
