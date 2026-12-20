@behaviour Plug

@impl true
def init({_, _, _} = provider), do: provider
def init(rules), do: List.wrap(rules)

@impl true
def call(conn, {module, function, args}), do: call(conn, apply(module, function, args))
def call(conn, rules) when is_list(rules) do
  Temper.Portable.rewrite_on(conn, rules, &apply_rule/2)
end

defp apply_rule(conn, :x_forwarded_for), do: apply_rule(conn, {:remote_ip, "x-forwarded-for"})
defp apply_rule(conn, :x_forwarded_host), do: apply_rule(conn, {:host, "x-forwarded-host"})
defp apply_rule(conn, :x_forwarded_port), do: apply_rule(conn, {:port, "x-forwarded-port"})
defp apply_rule(conn, :x_forwarded_proto), do: apply_rule(conn, {:scheme, "x-forwarded-proto"})

defp apply_rule(conn, {field, header}) when field in [:remote_ip, :host, :port, :scheme] do
  values = Temper.Connection.get_req_header(conn, header)
  Temper.Portable.rewrite_header(values, conn, field == :remote_ip, &rewrite(conn, field, &1))
end

defp apply_rule(_, rule), do: raise("unknown rewrite: #{inspect(rule)}")

defp rewrite(conn, :host, value), do: %{conn | host: value}

defp rewrite(conn, :port, value) do
  case Integer.parse(value) do
    {port, ""} -> %{conn | port: port}
    _ -> conn
  end
end

defp rewrite(conn, :remote_ip, value) do
  case :inet.parse_address(String.to_charlist(value)) do
    {:ok, ip} -> %{conn | remote_ip: ip}
    _ -> conn
  end
end

defp rewrite(conn, :scheme, value) do
  Temper.Portable.rewrite_scheme(
    Atom.to_string(conn.scheme), conn.port, value, conn,
    &%{conn | scheme: :http, port: &1},
    &%{conn | scheme: :https, port: &1}
  )
end
