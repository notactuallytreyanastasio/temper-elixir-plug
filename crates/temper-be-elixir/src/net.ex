defp temper_send(state, key) do
  request = Elixir.Map.fetch!(state, key)
  promise = make_ref()
  state = Elixir.Map.put(state, promise, {:pending, :queue.new()})
  step = fn _, current ->
    case temper_http(request) do
      {:ok, {{_, status, _}, headers, data}} ->
        type = Elixir.List.keyfind(headers, ~c"content-type", 0)
        mime = if type, do: Elixir.List.to_string(elem(type, 1))
        body = make_ref()
        text = if Elixir.String.valid?(data), do: data
        current = Elixir.Map.put(current, body, {:ok, text})
        temper_resolve(current, {:builder, promise}, {:ok, {status, mime, body}})
      _ ->
        temper_resolve(current, {:builder, promise}, :broken)
    end
  end
  {nil, state} = temper_async(state, fn -> {step, %{}} end)
  {promise, state}
end

defp temper_http({url, post}) do
  mime = if post, do: elem(post, 1), else: ""
  with false <- Elixir.String.contains?(url <> mime, ["\r", "\n", <<0>>]),
       {:ok, %Elixir.URI{scheme: scheme, host: host}} when scheme in ["http", "https"] and host not in [nil, ""] <- Elixir.URI.new(url),
       {:ok, _} <- Elixir.Application.ensure_all_started(:inets),
       {:ok, _} <- Elixir.Application.ensure_all_started(:ssl) do
    url = Elixir.String.to_charlist(url)
    {method, args} = case post do
      nil -> {:get, {url, []}}
      {data, type} -> {:post, {url, [], Elixir.String.to_charlist(type), data}}
    end
    options = [timeout: 30000, connect_timeout: 5000, ssl: :httpc.ssl_verify_host_options(true)]
    :httpc.request(method, args, options, body_format: :binary)
  else
    _ -> :broken
  end
end
