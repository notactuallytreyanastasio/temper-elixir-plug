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

defp temper_http(request), do: temper_http(request, 10)

defp temper_http({url, post}, remaining) do
  mime = if post, do: elem(post, 1), else: ""

  with false <- Elixir.String.contains?(url <> mime, ["\r", "\n", <<0>>]),
       {:ok, %Elixir.URI{scheme: scheme, host: host} = uri}
       when scheme in ["http", "https"] and host not in [nil, ""] <- Elixir.URI.new(url),
       {:ok, _} <- Elixir.Application.ensure_all_started(:inets),
       {:ok, _} <- Elixir.Application.ensure_all_started(:ssl) do
    url = Elixir.String.to_charlist(url)

    {method, args} =
      case post do
        nil -> {:get, {url, []}}
        {data, type} -> {:post, {url, [], Elixir.String.to_charlist(type), data}}
      end

    options = [
      autoredirect: false,
      timeout: 30000,
      connect_timeout: 5000,
      ssl: :httpc.ssl_verify_host_options(true)
    ]

    case :httpc.request(method, args, options, body_format: :binary) do
      {:ok, {{_, status, _}, headers, _}} when status in 300..399 and status != 304 ->
        # Temper refuses redirects that would resend a request body.
        with true <- remaining > 0,
             false <- method == :post and status in [307, 308],
             {_, location} <- Elixir.List.keyfind(headers, ~c"location", 0),
             {:ok, target} <- Elixir.URI.new(Elixir.List.to_string(location)) do
          next = Elixir.URI.merge(uri, target) |> Elixir.URI.to_string()
          temper_http({next, nil}, remaining - 1)
        else
          _ -> :broken
        end

      response ->
        response
    end
  else
    _ -> :broken
  end
end
