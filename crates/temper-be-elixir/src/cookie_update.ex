  fetched = not match?(%kind{} when kind in :temper_unfetched_types, conn.cookies)

  case Temper.Portable.update_cookies(
         conn.resp_cookies, key, attrs, conn.state in @unsent,
         fetched, fn -> conn.cookies end, deleting, value
       ) do
    nil -> raise Plug.Conn.AlreadySentError
    {response, nil} -> %{conn | resp_cookies: response}
    {response, cookies} -> %{conn | resp_cookies: response, cookies: cookies}
  end
