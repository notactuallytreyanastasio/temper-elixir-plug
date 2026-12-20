@spec get_csrf_token() :: binary()
def get_csrf_token do
  Temper.Portable.csrf_token(
    Process.get(:plug_masked_csrf_token) || nil,
    &dump_state/0,
    &issue_token/2,
    &Process.put(:plug_masked_csrf_token, &1)
  )
end

defp issue_token(state, bytes) do
  mask = Base.url_encode64(:crypto.strong_rand_bytes(bytes))
  Base.url_encode64(Plug.Crypto.mask(state, mask)) <> mask
end

@spec valid_state_and_csrf_token?(term(), term()) :: boolean()
def valid_state_and_csrf_token?(
      <<state::binary-size(24)>>,
      <<encoded::binary-size(32), mask::binary-size(24)>>
    ) do
  case Base.url_decode64(encoded) do
    {:ok, masked} -> Plug.Crypto.masked_compare(state, masked, mask)
    :error -> false
  end
end

def valid_state_and_csrf_token?(_, _), do: false

@spec get_csrf_token_for(binary() | URI.t()) :: binary()
def get_csrf_token_for("/"), do: get_csrf_token()
def get_csrf_token_for(<<"/", next, _::binary>>) when next != ?/, do: get_csrf_token()
def get_csrf_token_for(url) when is_binary(url), do: get_csrf_token_for(URI.parse(url))
def get_csrf_token_for(%URI{host: nil}), do: get_csrf_token()

def get_csrf_token_for(%URI{host: host}) do
  case Process.get(:plug_csrf_token_per_host) do
    %{secret_key_base: secret} = cache ->
      Temper.Portable.csrf_token(
        Map.get(cache, host),
        &dump_state/0,
        fn state, bytes ->
          message = Base.url_encode64(:crypto.strong_rand_bytes(bytes)) <> host
          key = Plug.Crypto.KeyGenerator.generate(secret, state)
          Plug.Crypto.MessageVerifier.sign(message, key)
        end,
        fn token -> Process.put(:plug_csrf_token_per_host, Map.put(cache, host, token)) end
      )

    _ ->
      raise "cannot generate CSRF token for a host because get_csrf_token_for/1 is invoked " <>
              "in a separate process than the one that started the request"
  end
end
