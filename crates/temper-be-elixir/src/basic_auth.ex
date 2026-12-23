@spec basic_auth(Plug.Conn.t(), [auth_option]) :: Plug.Conn.t()
      when auth_option: {:username, String.t()} | {:password, String.t()} | {:realm, String.t()}
def basic_auth(%Plug.Conn{} = conn, opts \\ []) when is_list(opts) do
  user = Keyword.fetch!(opts, :username)
  password = Keyword.fetch!(opts, :password)
  deny = fn -> conn |> request_basic_auth(opts) |> :auth_conn.halt() end

  case parse_basic_auth(conn) do
    :error -> deny.()
    {given_user, given_password} ->
      :auth_policy.basic_access(conn, user, password, given_user, given_password,
        fn expected, actual -> Plug.Crypto.secure_compare(expected, actual) end, deny)
  end
end

@spec parse_basic_auth(Plug.Conn.t()) :: {user :: String.t(), password :: String.t()} | :error
def parse_basic_auth(%Plug.Conn{} = conn) do
  headers = :auth_conn.get_req_header(conn, "authorization")
  :auth_policy.basic_credentials(headers, &decode_credentials/1) || :error
end

defp decode_credentials(token) do
  case Base.decode64(token) do
    {:ok, bytes} -> bytes
    :error -> nil
  end
end

@spec encode_basic_auth(String.t(), String.t()) :: String.t()
def encode_basic_auth(user, password) when is_binary(user) and is_binary(password),
  do: :auth_policy.basic_header(user, password, &Base.encode64/1)

@spec request_basic_auth(Plug.Conn.t(), [option]) :: Plug.Conn.t() when option: {:realm, String.t()}
def request_basic_auth(%Plug.Conn{} = conn, opts \\ []) when is_list(opts) do
  challenge = :auth_policy.basic_challenge(Keyword.get(opts, :realm, "Application"))
  conn
  |> :auth_conn.put_resp_header("www-authenticate", challenge)
  |> :auth_conn.resp(401, "Unauthorized")
end
