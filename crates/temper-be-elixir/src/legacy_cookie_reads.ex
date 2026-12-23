  read_values = fn cookies, names, read ->
    Temper.Portable.read_cookie_values(
      cookies,
      List.wrap(names),
      fn name -> conn.req_cookies[name] || nil end,
      fn name, wire -> read.(conn.secret_key_base, name <> "_cookie", wire, :temper_cookie_cache) end,
      fn {status, _} -> status == :ok end,
      fn {_, value} -> value end
    )
  end

  verified = read_values.(conn.cookies, opts[:signed], &Plug.Crypto.verify/4)
  cookies = read_values.(verified, opts[:encrypted], &Plug.Crypto.decrypt/4)
  %{conn | cookies: cookies}
end
