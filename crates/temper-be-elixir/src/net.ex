defp temper_send(state, request, validator) do
  promise = make_ref()
  state = Elixir.Map.put(state, promise, {:pending, :queue.new()})

  step = fn _, current ->
    case temper_http(request, validator, 10) do
      {:ok, status, headers, data} ->
        mime = headers["content-type"]
        mime = if is_binary(mime) and Elixir.String.valid?(mime), do: mime
        body = make_ref()
        text = if is_binary(data) and Elixir.String.valid?(data), do: data
        current = Elixir.Map.put(current, body, {:ok, text})
        temper_resolve(current, {:builder, promise}, {:ok, {status, mime, body, headers["etag"]}})

      _ ->
        temper_resolve(current, {:builder, promise}, :broken)
    end
  end

  {nil, state} = temper_async(state, fn -> {step, %{}} end)
  {promise, state}
end

defp temper_http({url, post}, validator, remaining) do
  mime = if post, do: elem(post, 1), else: ""

  with true <- is_nil(validator) or Elixir.Regex.match?(~r/\A[ -~]+\z/, validator),
       false <- Elixir.String.contains?(url <> mime, ["\r", "\n", <<0>>]),
       {:ok, %Elixir.URI{scheme: scheme, host: host} = uri}
       when scheme in ["http", "https"] and host not in [nil, ""] <- Elixir.URI.new(url),
       {:ok, _} <- Elixir.Application.ensure_all_started(:inets),
       {:ok, _} <- Elixir.Application.ensure_all_started(:ssl) do
    case temper_exchange(uri, post, validator) do
      {:ok, status, headers, _} when status in 300..399 and status != 304 ->
        # Temper refuses redirects that would resend a request body.
        with true <- remaining > 0,
             true <- is_nil(post) or status not in [307, 308],
             location when is_binary(location) <- headers["location"],
             {:ok, target} <- Elixir.URI.new(location) do
          next = Elixir.URI.merge(uri, target) |> Elixir.URI.to_string()
          temper_http({next, nil}, nil, remaining - 1)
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

# A passive socket preserves the status even when the peer drops the body.
# One response per socket lets us stop reading at the interpreter's limit.
defp temper_exchange(%{host: host, port: port, userinfo: nil} = uri, post, validator)
     when port in 1..65535 do
  transport = if uri.scheme == "https", do: :ssl, else: :gen_tcp
  hostname = Elixir.String.to_charlist(host)
  opts = [:binary, active: false, packet: :http_bin, packet_size: 65536, send_timeout: 30000]
  opts = if Elixir.String.contains?(host, ":"), do: [:inet6 | opts], else: opts
  opts = if transport == :ssl, do: opts ++ :httpc.ssl_verify_host_options(true), else: opts

  with {:ok, socket} <- transport.connect(hostname, port, opts, 5000) do
    try do
      with :ok <- transport.send(socket, temper_http_request(uri, post, validator)) do
        conn = {transport, socket, Elixir.System.monotonic_time(:millisecond) + 30000}
        temper_status(conn, 8)
      end
    after
      transport.close(socket)
    end
  end
end

defp temper_exchange(_, _, _), do: :broken

defp temper_http_request(%{host: host, port: port} = uri, post, validator) do
  path = if uri.path in [nil, ""], do: "/", else: uri.path
  target = if uri.query, do: [path, "?", uri.query], else: path
  method = if post, do: "POST ", else: "GET "

  payload =
    case post do
      nil ->
        "\r\n"

      {data, type} ->
        [
          "Content-Type: ",
          type,
          "\r\nContent-Length: ",
          Elixir.Integer.to_string(byte_size(data)),
          "\r\n\r\n",
          data
        ]
    end

  name = if Elixir.String.contains?(host, ":"), do: ["[", host, "]"], else: host

  authority =
    if port == Elixir.URI.default_port(uri.scheme),
      do: name,
      else: [name, ":", Elixir.Integer.to_string(port)]

  [
    method,
    target,
    " HTTP/1.1\r\nHost: ",
    authority,
    "\r\nConnection: close\r\n",
    if(validator, do: [if(post, do: "If-Match: ", else: "If-None-Match: "), validator, "\r\n"], else: []),
    payload
  ]
end

defp temper_recv({transport, socket, deadline}, length) do
  left = deadline - Elixir.System.monotonic_time(:millisecond)
  if left > 0, do: transport.recv(socket, length, left), else: {:error, :timeout}
end

defp temper_packet({transport, socket, _}, mode) do
  module = if transport == :ssl, do: :ssl, else: :inet
  module.setopts(socket, packet: mode)
end

defp temper_status(conn, remaining) do
  with {:ok, {:http_response, _, status, _}} <- temper_recv(conn, 0),
       {:ok, headers} <- temper_headers(conn, %{}, 128) do
    cond do
      status == 101 -> :broken
      status < 200 and remaining > 0 -> temper_status(conn, remaining - 1)
      status < 200 -> :broken
      status in [204, 304] -> {:ok, status, headers, ""}
      status in 300..399 -> {:ok, status, headers, nil}
      true -> {:ok, status, headers, temper_body_data(conn, headers)}
    end
  else
    _ -> :broken
  end
end

defp temper_headers(_, _, 0), do: :broken

defp temper_headers(conn, headers, left) do
  case temper_recv(conn, 0) do
    {:ok, :http_eoh} ->
      {:ok, headers}

    {:ok, {:http_header, _, key, _, value}} ->
      key = Elixir.String.downcase(Elixir.Kernel.to_string(key), :ascii)

      cond do
        key in ["content-length", "transfer-encoding"] and is_map_key(headers, key) ->
          :broken

        key == "etag" ->
          # Only a single ASCII entity-tag can be reused as a validator.
          tag =
            unless is_map_key(headers, key) do
              case Elixir.Regex.run(~r/\A[ \t]*((?:W\/)?"[!#-~]*")[ \t]*\z/, value) do
                [_, tag] -> tag
                _ -> nil
              end
            end

          temper_headers(conn, Elixir.Map.put(headers, key, tag), left - 1)

        key in ["content-length", "transfer-encoding", "content-type", "location"] ->
          temper_headers(conn, Elixir.Map.put_new(headers, key, value), left - 1)

        true ->
          temper_headers(conn, headers, left - 1)
      end

    _ ->
      :broken
  end
end

# ureq's limited reader requires EOF before the 10 MiB boundary.
@temper_body_limit 10 * 1024 * 1024
defp temper_body_data(conn, headers) do
  case headers do
    %{"transfer-encoding" => _, "content-length" => _} ->
      nil

    %{"transfer-encoding" => value} ->
      if Elixir.String.downcase(value, :ascii) == "chunked", do: temper_chunks(conn, "")

    %{"content-length" => value} ->
      with <<first, _::binary>> when first in ?0..?9 and byte_size(value) <= 20 <- value,
           {n, ""} when n < @temper_body_limit <- Elixir.Integer.parse(value),
           :ok <- temper_packet(conn, :raw),
           {:ok, data} <- if(n == 0, do: {:ok, ""}, else: temper_recv(conn, n)) do
        data
      else
        _ -> nil
      end

    _ ->
      if temper_packet(conn, :raw) == :ok, do: temper_until_closed(conn, "")
  end
end

defp temper_until_closed(conn, body) do
  case temper_recv(conn, 0) do
    {:ok, data} when byte_size(data) + byte_size(body) < @temper_body_limit ->
      temper_until_closed(conn, body <> data)

    {:error, :closed} ->
      body

    _ ->
      nil
  end
end

defp temper_chunks(conn, body) do
  with :ok <- temper_packet(conn, :line),
       {:ok, line} <- temper_recv(conn, 0),
       [<<first, _::binary>> = hex | _] when first not in [?+, ?-] <-
         :binary.split(line, [";", "\r"]),
       true <- byte_size(hex) in 1..16 and Elixir.String.ends_with?(line, "\r\n"),
       {n, ""} when n >= 0 and n + byte_size(body) < @temper_body_limit <-
         Elixir.Integer.parse(hex, 16) do
    if n == 0 do
      with :ok <- temper_packet(conn, :httph_bin),
           {:ok, _} <- temper_headers(conn, %{}, 128) do
        body
      else
        _ -> nil
      end
    else
      with :ok <- temper_packet(conn, :raw),
           {:ok, <<data::binary-size(n), "\r\n">>} <- temper_recv(conn, n + 2) do
        temper_chunks(conn, body <> data)
      else
        _ -> nil
      end
    end
  else
    _ -> nil
  end
end
