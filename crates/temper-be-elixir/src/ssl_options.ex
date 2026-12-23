@spec configure([:ssl.tls_server_option()]) :: {:ok, [:ssl.tls_server_option()]} | {:error, String.t()}
def configure(options) do
  has = fn key -> List.keymember?(options, key, 0) end

  missing =
    :ssl_portable.ssl_missing_option(
      has.(:sni_fun) or has.(:sni_hosts),
      has.(:certs_keys),
      has.(:key) or has.(:keyfile),
      has.(:cert) or has.(:certfile)
    )

  with nil <- missing,
       :ok <- validate_ciphers(options),
       {:ok, files} <- ssl_files({:ok, options}, [:keyfile, :certfile, :cacertfile, :dhfile], options[:otp_app]),
       {:ok, pairs} <- ssl_pairs(files) do
    pairs |> ssl_password() |> session_options() |> managed_profile()
  else
    message when is_binary(message) -> {:error, message}
    {:error, _} = error -> error
  end
end

defp validate_ciphers(options) do
  {_, ciphers} = List.keyfind(options, :ciphers, 0, {:ciphers, []})

  case Enum.find(ciphers, &is_binary/1) do
    nil -> :ok
    cipher ->
      {:error,
       "invalid cipher #{inspect(cipher)} in cipher list. " <>
         "Strings (double-quoted) are not allowed in ciphers. " <>
         "Ciphers must be either charlists (single-quoted) or tuples. " <>
         "See the ssl application docs for reference"}
  end
end

defp ssl_file({:ok, options} = state, key, app) do
  case options[key] do
    nil -> state
    path ->
      with {:ok, file} <- ssl_path(path, key, app) do
        {:ok, List.keystore(options, key, 0, {key, file})}
      end
  end
end

defp ssl_path(path, key, app) do
  cond do
    Path.type(path) == :absolute -> check_ssl_path(path, key)
    app -> check_ssl_path(Path.expand(path, Application.app_dir(app)), key)
    true -> {:error, "the :otp_app option is required when setting relative SSL certfiles"}
  end
end

defp check_ssl_path(path, key) do
  file = to_charlist(path)

  if File.exists?(file) do
    {:ok, file}
  else
    {:error,
     "the file #{file} required by SSL's #{inspect(key)} either does not exist, " <>
       "or the application does not have permission to access it"}
  end
end

defp ssl_pairs(options) do
  if pairs = options[:certs_keys] do
    with {:ok, reversed} <- ssl_credentials({:ok, []}, pairs, options[:otp_app]) do
      {:ok, List.keystore(options, :certs_keys, 0, {:certs_keys, Enum.reverse(reversed)})}
    end
  else
    {:ok, options}
  end
end

defp ssl_pair({:ok, acc}, pair, app) do
  with {:ok, files} <- ssl_files({:ok, Map.to_list(pair)}, [:keyfile, :certfile], app) do
    {:ok, [Map.new(files) | acc]}
  end
end

# Non-list enumerables must stay lazy so an error stops further reads.
defp ssl_reduce(state, entries, update) do
  Enum.reduce_while(entries, state, fn entry, current ->
    case update.(current, entry) do
      {:ok, _} = next -> {:cont, next}
      error -> {:halt, error}
    end
  end)
end

defp ssl_password(options) do
  if value = options[:password] do
    List.keystore(options, :password, 0, {:password, to_charlist(value)})
  else
    options
  end
end

# Socket flags such as :inet6 can be interleaved with key-value pairs.
defp ssl_default(options, key, value) do
  if List.keymember?(options, key, 0), do: options, else: [{key, value} | options]
end

defp session_options(options) do
  versions = options[:versions] || :ssl.versions()[:supported]
  names = for version <- versions, is_atom(version), do: Atom.to_string(version)

  if :ssl_portable.ssl_session_defaults(names) do
    options |> ssl_default(:secure_renegotiate, true) |> ssl_default(:reuse_sessions, true)
  else
    options |> List.keydelete(:secure_renegotiate, 0) |> List.keydelete(:reuse_sessions, 0)
  end
end

defp managed_profile(options) do
  profile = options[:cipher_suite]
  rest = List.keydelete(options, :cipher_suite, 0)

  case profile do
    nil -> {:ok, rest}
    mode when mode in [:strong, :compatible] ->
      compatible = mode == :compatible
      versions = if compatible, do: [:"tlsv1.2", :"tlsv1.1", :tlsv1], else: [:"tlsv1.2"]
      ciphers = Enum.map(:ssl_portable.ssl_ciphers(compatible), &String.to_charlist/1)

      result =
        rest
        |> ssl_default(:honor_cipher_order, true)
        |> ssl_default(:eccs, [:secp256r1, :secp384r1, :secp521r1])
        |> ssl_default(:ciphers, ciphers)
        |> ssl_default(:versions, versions)

      {:ok, result}
    other -> {:error, "unknown :cipher_suite named #{inspect(other)}"}
  end
end
