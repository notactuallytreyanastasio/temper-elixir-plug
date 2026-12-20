@doc """
Sets the response status and body and sends them through the connection adapter.

Runs the registered before-send callbacks and returns the updated connection.
Use that connection for subsequent operations. Sending a second response raises
an already-sent error.
"""
@spec send_resp(Plug.Conn.t(), Plug.Conn.status(), Plug.Conn.body()) :: Plug.Conn.t() | no_return()
def send_resp(%Plug.Conn{} = conn, status, body) do
  conn |> resp(status, body) |> send_resp()
end

@spec send_chunked(Plug.Conn.t(), Plug.Conn.status()) :: Plug.Conn.t() | no_return()
def send_chunked(%Plug.Conn{state: state}, status) when state not in @unsent do
  _ = Plug.Conn.Status.code(status)
  raise Plug.Conn.AlreadySentError
end

def send_chunked(%Plug.Conn{} = conn, status) do
  deliver_response(%{
    conn
    | status: Plug.Conn.Status.code(status),
      resp_body: nil,
      state: :set_chunked
  })
end

defp deliver_response(
       %Plug.Conn{adapter: {adapter, payload}, owner: owner, state: expected} = conn,
       file_range \\ nil
     ) do
  deliver = fn ready ->
    if ready.state != expected do
      raise ArgumentError, "cannot send/change response from run_before_send callback"
    end

    headers =
      COOKIE_HEADERS

    {state, result} =
      case expected do
        DELIVERY_CLAUSES
      end

    {:ok, body, next} = result
    %{ready | resp_headers: headers, adapter: {adapter, next}, resp_body: body, state: state}
  end

  notify = fn ->
    send(owner, {:plug_conn, :sent})
    nil
  end

  Temper.Portable.send_response(conn.private[:before_send] || [], conn, deliver, notify)
end

defp encode_cookie!(key, options) do
  cookie = Plug.Conn.Cookies.encode(key, options)
  verify_cookie!(cookie, key)
  cookie
end

defp verify_cookie!(cookie, key) when byte_size(cookie) > COOKIE_BYTE_LIMIT do
  raise Plug.Conn.CookieOverflowError,
        "cookie named #{inspect(key)} exceeds maximum size of COOKIE_BYTE_LIMIT bytes"
end

defp verify_cookie!(cookie, _key) do
  if invalid_cookie_value(cookie) do
    raise Plug.Conn.InvalidHeaderError,
          "value for header \"set-cookie\" contains control feed (\\r), newline (\\n) or null (\\x00): #{inspect(cookie)}"
  end
end

@spec chunk(Plug.Conn.t(), Plug.Conn.body()) :: {:ok, Plug.Conn.t()} | {:error, term()} | no_return()
def chunk(%Plug.Conn{state: :chunked, adapter: {adapter, payload}} = conn, data) do
  if empty_iodata?(data) do
    {:ok, conn}
  else
    case adapter.chunk(payload, data) do
      CHUNK_REPLIES
    end
  end
end

def chunk(%Plug.Conn{}, data) when is_binary(data) or is_list(data) do
  raise ArgumentError,
        "chunk/2 expects a chunked response. Please ensure you have called send_chunked/2 before you send a chunk"
end

IODATA_CLAUSES

@spec put_status(Plug.Conn.t(), Plug.Conn.status()) :: Plug.Conn.t()
def put_status(%Plug.Conn{state: state}, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def put_status(%Plug.Conn{} = conn, nil), do: %{conn | status: nil}
def put_status(%Plug.Conn{} = conn, status), do: %{conn | status: Plug.Conn.Status.code(status)}

@spec resp(Plug.Conn.t(), Plug.Conn.status(), Plug.Conn.body()) :: Plug.Conn.t()
def resp(%Plug.Conn{state: state}, status, _) when state not in @unsent do
  _ = Plug.Conn.Status.code(status)
  raise Plug.Conn.AlreadySentError
end

def resp(%Plug.Conn{}, _, nil), do: raise(ArgumentError, "response body cannot be set to nil")

def resp(%Plug.Conn{} = conn, status, body) when is_binary(body) or is_list(body) do
  %{conn | status: Plug.Conn.Status.code(status), resp_body: body, state: :set}
end
