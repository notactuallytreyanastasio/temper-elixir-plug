def send_resp(%Plug.Conn{state: :unset}) do
  raise ArgumentError, "cannot send a response that was not set"
end

def send_resp(%Plug.Conn{state: :set} = conn), do: deliver_response(conn)

def send_resp(%Plug.Conn{}), do: raise(Plug.Conn.AlreadySentError)

def send_resp(%Plug.Conn{} = conn, status, body) do
  conn |> resp(status, body) |> send_resp()
end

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
      Enum.reduce(ready.resp_cookies, ready.resp_headers, fn {key, options}, headers ->
        cookie = Plug.Conn.Cookies.encode(key, options)

        if byte_size(cookie) > 4096 do
          raise Plug.Conn.CookieOverflowError,
                "cookie named #{inspect(key)} exceeds maximum size of 4096 bytes"
        end

        if :binary.match(cookie, ["\n", "\r", "\x00"]) != :nomatch do
          raise Plug.Conn.InvalidHeaderError,
                "value for header \"set-cookie\" contains control feed (\\r), newline (\\n) or null (\\x00): #{inspect(cookie)}"
        end

        [{"set-cookie", cookie} | headers]
      end)

    {state, result} =
      case expected do
        :set ->
          {:sent, adapter.send_resp(payload, ready.status, headers, ready.resp_body)}

        :set_chunked ->
          {:chunked, adapter.send_chunked(payload, ready.status, headers)}

        :set_file ->
          {path, offset, length} = file_range
          {:file, adapter.send_file(payload, ready.status, headers, path, offset, length)}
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

def chunk(%Plug.Conn{state: :chunked, adapter: {adapter, payload}} = conn, data) do
  if empty_iodata?(data) do
    {:ok, conn}
  else
    case adapter.chunk(payload, data) do
      :ok -> {:ok, conn}
      {:error, _} = error -> error
      {:ok, body, next} -> {:ok, %{conn | adapter: {adapter, next}, resp_body: body}}
    end
  end
end

def chunk(%Plug.Conn{}, data) when is_binary(data) or is_list(data) do
  raise ArgumentError,
        "chunk/2 expects a chunked response. Please ensure you have called send_chunked/2 before you send a chunk"
end

defp empty_iodata?([]), do: true
defp empty_iodata?(""), do: true
defp empty_iodata?([head | rest]), do: empty_iodata?(head) and empty_iodata?(rest)
defp empty_iodata?(_), do: false

def put_status(%Plug.Conn{state: state}, _) when state not in @unsent,
  do: raise(Plug.Conn.AlreadySentError)

def put_status(%Plug.Conn{} = conn, nil), do: %{conn | status: nil}
def put_status(%Plug.Conn{} = conn, status), do: %{conn | status: Plug.Conn.Status.code(status)}

def resp(%Plug.Conn{state: state}, status, _) when state not in @unsent do
  _ = Plug.Conn.Status.code(status)
  raise Plug.Conn.AlreadySentError
end

def resp(%Plug.Conn{}, _, nil), do: raise(ArgumentError, "response body cannot be set to nil")

def resp(%Plug.Conn{} = conn, status, body) when is_binary(body) or is_list(body) do
  %{conn | status: Plug.Conn.Status.code(status), resp_body: body, state: :set}
end
