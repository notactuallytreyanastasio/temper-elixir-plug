@behaviour Plug.Session.Store
require Logger

@impl true
def init(opts) do
  current = profile(opts)

  rotations =
    case opts[:rotating_options] do
      list when is_list(list) -> Enum.map(list, &profile/1)
      _ -> []
    end

  current |> Map.delete(:secret_key_base) |> Map.put(:rotating_options, rotations)
end

@impl true
def get(conn, cookie, opts) do
  primary = Map.put(opts, :secret_key_base, conn.secret_key_base)

  Temper.Portable.read_stored_cookie(
    [primary | opts.rotating_options],
    &authenticate(&1, cookie),
    &match?({:ok, _}, &1),
    &decode(&1, opts.serializer, opts.log),
    fn -> decode(:error, opts.serializer, opts.log) end
  )
end

@impl true
def put(conn, _sid, data, opts) do
  %{serializer: serializer, signing_salt: salt, key_opts: params} = opts
  signing = fn -> derive(conn.secret_key_base, salt, params) end

  Temper.Portable.write_stored_cookie(
    fn -> encode(data, serializer) end,
    fn ->
      case opts do
        %{encryption_salt: nil} -> false
        %{encryption_salt: _} -> true
      end
    end,
    fn binary -> Plug.Crypto.MessageVerifier.sign(binary, signing.()) end,
    fn binary ->
      key = derive(conn.secret_key_base, opts.encryption_salt, params)
      Plug.Crypto.MessageEncryptor.encrypt(binary, key, signing.())
    end
  )
end

@impl true
def delete(_conn, _sid, _opts), do: :ok

defp profile(opts) do
  if is_nil(opts[:signing_salt]) do
    raise ArgumentError, "cookie store expects :signing_salt as option"
  end

  serializer = opts[:serializer] || :external_term_format

  unless is_atom(serializer) do
    raise ArgumentError, "cookie store expects :serializer option to be a module"
  end

  base = opts[:secret_key_base]

  params = [
    iterations: Keyword.get(opts, :key_iterations, 1000),
    length: Keyword.get(opts, :key_length, 32),
    digest: Keyword.get(opts, :key_digest, :sha256),
    :temper_cookie_cache
  ]

  prepare = fn
    salt when is_binary(base) and is_binary(salt) ->
      {:prederived, derive(base, salt, Keyword.delete(params, :cache))}

    salt ->
      salt
  end

  %{
    secret_key_base: base,
    encryption_salt: prepare.(opts[:encryption_salt]),
    signing_salt: prepare.(opts[:signing_salt]),
    key_opts: params,
    serializer: serializer,
    log: Keyword.get(opts, :log, :debug)
  }
end

defp derive(_, {:prederived, key}, _), do: key
defp derive(base, {module, fun, args}, params), do: derive(base, apply(module, fun, args), params)

defp derive(nil, _, _),
  do: raise(ArgumentError, "cookie store expects conn.secret_key_base to be set")

defp derive(base, _, _) when byte_size(base) < 64,
  do: raise(ArgumentError, "cookie store expects conn.secret_key_base to be at least 64 bytes")

defp derive(base, salt, params), do: Plug.Crypto.KeyGenerator.generate(base, salt, params)

defp authenticate(profile, cookie) do
  signing = derive(profile.secret_key_base, profile.signing_salt, profile.key_opts)

  case profile do
    %{encryption_salt: nil} ->
      Plug.Crypto.MessageVerifier.verify(cookie, signing)

    %{encryption_salt: salt} ->
      key = derive(profile.secret_key_base, salt, profile.key_opts)
      Plug.Crypto.MessageEncryptor.decrypt(cookie, key, signing)
  end
end

defp encode(data, :external_term_format), do: :erlang.term_to_binary(data)

defp encode(data, serializer) do
  {:ok, bytes} = serializer.encode(data)
  bytes
end

# Plug suppresses only the authentication diagnostic for log: false.
defp decode(:error, _, false), do: {nil, %{}}

defp decode(:error, _, log) do
  Logger.log(
    log,
    "Plug.Session could not verify incoming session cookie. " <>
      "This may happen when the session settings change or a stale cookie is sent."
  )

  {nil, %{}}
end

defp decode({:ok, bytes}, :external_term_format, log) do
  {:term, Plug.Crypto.non_executable_binary_to_term(bytes)}
rescue
  error ->
    Logger.log(
      log,
      "Plug.Session could not decode incoming session cookie. Reason: " <>
        Exception.message(error)
    )

    {:term, %{}}
end

defp decode({:ok, bytes}, serializer, _) do
  case serializer.decode(bytes) do
    {:ok, data} -> {:custom, data}
    _ -> {:custom, %{}}
  end
end
