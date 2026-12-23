  cache = [:temper_cookie_cache]

  cookies =
    Temper.Portable.read_cookie_values(
      conn.cookies,
      fn -> List.wrap(opts[:signed]) end,
      fn -> List.wrap(opts[:encrypted]) end,
      fn name -> conn.req_cookies[name] || nil end,
      fn name, wire -> Plug.Crypto.verify(conn.secret_key_base, name <> "_cookie", wire, cache) end,
      fn name, wire -> Plug.Crypto.decrypt(conn.secret_key_base, name <> "_cookie", wire, cache) end,
      fn {status, _} -> status == :ok end,
      fn {_, value} -> value end
    )

  %{conn | cookies: cookies}
end
