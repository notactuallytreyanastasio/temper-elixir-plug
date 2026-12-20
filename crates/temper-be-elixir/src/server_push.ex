@deprecated "Most browsers and clients have removed push support"
@spec push(Plug.Conn.t(), String.t(), Keyword.t()) :: Plug.Conn.t()
def push(%Plug.Conn{} = conn, path, headers \\ []),
  do: dispatch_push(conn, path, headers, false)

@deprecated "Most browsers and clients have removed push support"
@spec push!(Plug.Conn.t(), String.t(), Keyword.t()) :: Plug.Conn.t()
def push!(%Plug.Conn{adapter: {_, _}} = conn, path, headers \\ []),
  do: dispatch_push(conn, path, headers, true)

defp dispatch_push(%Plug.Conn{state: state} = conn, path, headers, strict) do
  dispatch = fn ->
    {adapter, payload} = conn.adapter

    headers =
      case List.keyfind(headers, "accept", 0) do
        nil -> [{"accept", MIME.from_path(path)} | headers]
        _ -> headers
      end

    adapter.push(payload, path, headers) == :ok
  end

  case Temper.Portable.push_action(state in @unsent, strict, dispatch, :sent, :unsupported, :keep) do
    :keep ->
      conn

    :sent ->
      raise Plug.Conn.AlreadySentError

    :unsupported ->
      {adapter, _} = conn.adapter
      raise "server push not supported by #{inspect(adapter)}." <>
              "You should either delete the call to `push!/3` or switch to an " <>
              "adapter that does support server push such as Plug.Cowboy."
  end
end
