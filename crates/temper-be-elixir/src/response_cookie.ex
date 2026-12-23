@spec put_resp_cookie(Plug.Conn.t(), binary(), any(), Keyword.t()) :: Plug.Conn.t()
def put_resp_cookie(%Plug.Conn{} = conn, key, value, opts \\ [])
    when is_binary(key) and is_list(opts) do
  {sign, opts} = Keyword.pop(opts, :sign, false)
  {encrypt, opts} = Keyword.pop(opts, :encrypt, false)

  wire =
COOKIE_WIRE

  write_cookie(conn, key, [{:value, wire} | opts], %{}, false, value)
end

@spec delete_resp_cookie(Plug.Conn.t(), binary(), Keyword.t()) :: Plug.Conn.t()
def delete_resp_cookie(%Plug.Conn{} = conn, key, opts \\ [])
    when is_binary(key) and is_list(opts) do
  expiry = %{universal_time: {{1970, 1, 1}, {0, 0, 0}}, max_age: 0}
  write_cookie(conn, key, opts, expiry, true, nil)
end

defp cookie_age(opts), do: [:temper_cookie_cache, max_age: Keyword.get(opts, :max_age) || 86_400]

defp write_cookie(conn, key, options, required, deleting, value) do
  attrs =
    Temper.Portable.cookie_options(conn.scheme == :https, %{secure: true}, options, required)

COOKIE_UPDATE
end
