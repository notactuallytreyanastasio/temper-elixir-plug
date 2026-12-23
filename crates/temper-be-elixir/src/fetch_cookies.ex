@spec fetch_cookies(Plug.Conn.t(), Keyword.t()) :: Plug.Conn.t()
def fetch_cookies(conn, opts \\ [])

def fetch_cookies(%Plug.Conn{req_cookies: %kind{}} = conn, opts) when kind in :temper_unfetched_types do
  headers = for {"cookie", value} <- conn.req_headers, do: value
  request = Temper.Portable.request_cookies(headers)
  changes = for {key, attrs} <- conn.resp_cookies, do: {key, Map.get(attrs, :value) || nil}
  cookies = Temper.Portable.response_cookies(request, changes)
  fetch_cookies(%{conn | req_cookies: request, cookies: cookies}, opts)
end

def fetch_cookies(%Plug.Conn{} = conn, []), do: conn

def fetch_cookies(%Plug.Conn{} = conn, opts) do
  cookies =
    conn.cookies
    |> read_cookie_values(conn, opts[:signed], &Plug.Crypto.verify/4)
    |> read_cookie_values(conn, opts[:encrypted], &Plug.Crypto.decrypt/4)

  %{conn | cookies: cookies}
end

defp read_cookie_values(cookies, conn, names, read) do
  Temper.Portable.read_cookie_values(
    cookies,
    List.wrap(names),
    fn name -> conn.req_cookies[name] || nil end,
    fn name, wire -> read.(conn.secret_key_base, name <> "_cookie", wire, :temper_cookie_cache) end,
    fn {status, _} -> status == :ok end,
    fn {_, value} -> value end
  )
end

@spec get_cookies(Plug.Conn.t()) :: %{optional(binary()) => term()}
def get_cookies(conn) do
  case conn.cookies do
    %kind{} when kind in :temper_unfetched_types -> raise ArgumentError, "cookies not fetched, call fetch_cookies/2"
    %{} = cookies -> cookies
  end
end

@spec get_resp_cookies(Plug.Conn.t()) :: %{optional(binary()) => map()}
def get_resp_cookies(conn), do: conn.resp_cookies
