@spec put_resp_cookie(Plug.Conn.t(), binary(), any(), Keyword.t()) :: Plug.Conn.t()
def put_resp_cookie(%Plug.Conn{} = conn, key, value, opts \\ [])
    when is_binary(key) and is_list(opts) do
  {sign, opts} = Keyword.pop(opts, :sign, false)
  {encrypt, opts} = Keyword.pop(opts, :encrypt, false)

  wire =
    case {sign, encrypt} do
      {false, false} when is_binary(value) ->
        value

      {false, false} ->
        raise ArgumentError, "cookie value must be a binary unless the cookie is signed/encrypted"

      {true, true} ->
        raise ArgumentError,
              ":encrypt automatically implies :sign. Please pass only one or the other"

      {true, false} ->
        Plug.Crypto.sign(conn.secret_key_base, key <> "_cookie", value, cookie_age(opts))

      {false, true} ->
        Plug.Crypto.encrypt(conn.secret_key_base, key <> "_cookie", value, cookie_age(opts))
    end

  write_cookie(conn, key, [{:value, wire} | opts], %{}, &Map.put(&1, key, value))
end

@spec delete_resp_cookie(Plug.Conn.t(), binary(), Keyword.t()) :: Plug.Conn.t()
def delete_resp_cookie(%Plug.Conn{} = conn, key, opts \\ [])
    when is_binary(key) and is_list(opts) do
  expiry = %{universal_time: {{1970, 1, 1}, {0, 0, 0}}, max_age: 0}
  write_cookie(conn, key, opts, expiry, &Map.delete(&1, key))
end

defp cookie_age(opts), do: [:temper_cookie_cache, max_age: Keyword.get(opts, :max_age) || 86_400]

defp write_cookie(conn, key, options, required, update) do
  attrs =
    Temper.Portable.cookie_options(conn.scheme == :https, %{secure: true}, options, required)

  response = Map.put(conn.resp_cookies, key, attrs)

  case conn do
    %{state: state} when state not in @unsent ->
      raise Plug.Conn.AlreadySentError

    %{cookies: %kind{}} when kind in :temper_unfetched_types ->
      %{conn | resp_cookies: response}

    %{cookies: cookies} ->
      %{conn | resp_cookies: response, cookies: update.(cookies)}
  end
end
