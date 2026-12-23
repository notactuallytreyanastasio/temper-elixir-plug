  response = Map.put(conn.resp_cookies, key, attrs)

  case conn do
    %{state: state} when state not in @unsent ->
      raise Plug.Conn.AlreadySentError

    %{cookies: %kind{}} when kind in :temper_unfetched_types ->
      %{conn | resp_cookies: response}

    %{cookies: cookies} ->
      updated = if deleting, do: Map.delete(cookies, key), else: Map.put(cookies, key, value)
      %{conn | resp_cookies: response, cookies: updated}
  end
