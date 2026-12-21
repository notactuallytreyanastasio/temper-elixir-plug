@behaviour Plug
require Logger

@impl true
def init(opts) do
  host = Keyword.get(opts, :host)
  if match?({:system, _}, host) do
    IO.warn("Using {:system, host} as your Plug.SSL host is deprecated. Pass nil or a string instead.")
  end

  rules = :ssl_rewriter.init(Keyword.get(opts, :rewrite_on))
  header =
    if Keyword.get(opts, :hsts, true) do
      :ssl_portable.hsts_header(
        to_string(Keyword.get(opts, :expires, 31_536_000)),
        !!Keyword.get(opts, :preload),
        !!Keyword.get(opts, :subdomains)
      )
    end

  {header, Keyword.get(opts, :exclude, ["localhost"]), host, rules, Keyword.get(opts, :log, :info)}
end

@impl true
def call(conn, {header, exclusions, host, rules, level}) do
  conn = :ssl_rewriter.call(conn, rules)
  :ssl_portable.secure_request(
    !!excluded?(conn.host, exclusions), conn.scheme == :https, conn.method, conn,
    fn -> protect(conn, header) end,
    fn status -> redirect(conn, host, level, status) end
  )
end

defp excluded?(host, hosts) when is_list(hosts), do: :ssl_portable.excluded(hosts, host)
defp excluded?(host, {mod, fun, args}), do: apply(mod, fun, [host | args])

defp protect(conn, nil), do: conn
defp protect(conn, header) when is_binary(header),
  do: :ssl_connection.put_resp_header(conn, "strict-transport-security", header)

defp redirect(conn, host, level, status) do
  origin = "https://" <> resolve_host(host, conn.host)
  location = :ssl_portable.redirect_location(origin, conn.request_path, conn.query_string)
  if level do
    Logger.log(level, fn ->
      ["Plug.SSL is redirecting ", conn.method, " ", conn.request_path, " to ", origin,
       " with status ", Integer.to_string(status)]
    end)
  end

  conn
  |> :ssl_connection.put_resp_header("location", location)
  |> :ssl_connection.send_resp(status, "")
  |> :ssl_connection.halt()
end

defp resolve_host(nil, fallback), do: fallback
defp resolve_host(host, _) when is_binary(host), do: host
defp resolve_host({mod, fun, args}, fallback), do: resolve_host(apply(mod, fun, args), fallback)
defp resolve_host({:system, name}, fallback), do: resolve_host(System.get_env(name), fallback)
