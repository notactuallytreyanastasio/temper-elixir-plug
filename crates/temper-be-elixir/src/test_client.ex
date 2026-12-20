@typep params :: binary() | list() | map() | nil
@spec conn(String.Chars.t(), binary(), params()) :: Plug.Conn.t()
def conn(method, path, input \\ nil), do: Temper.Adapter.conn(%Plug.Conn{}, method, path, input)

def sent_resp(%Plug.Conn{adapter: {Temper.Adapter, %{ref: ref}}}) do
  receive do
    {^ref, response} ->
      receive do
        {^ref, _} -> raise "a response for the given connection has been sent more than once"
      after
        0 ->
          send(self(), {ref, response})
          response
      end
  after
    0 ->
      raise "no sent response available for the given connection. Maybe the application did not send anything?"
  end
end

def sent_informs(conn), do: events(conn, :inform)
def sent_upgrades(conn), do: events(conn, :upgrade)
def sent_pushes(conn), do: events(conn, :push)

defp events(%Plug.Conn{adapter: {Temper.Adapter, %{ref: ref}}}, kind), do: collect(ref, kind, [])

defp collect(ref, kind, acc) do
  receive do
    {^ref, ^kind, value} -> collect(ref, kind, [value | acc])
  after
    0 -> Enum.reverse(acc)
  end
end

def put_peer_data(conn, data), do: put_metadata(conn, :peer_data, data)
def put_sock_data(conn, data), do: put_metadata(conn, :sock_data, data)
def put_ssl_data(conn, data), do: put_metadata(conn, :ssl_data, data)
def put_http_protocol(conn, data), do: put_metadata(conn, :http_protocol, data)

defp put_metadata(conn, key, value) do
  update_in(conn.adapter, fn {adapter, state} -> {adapter, Map.put(state, key, value)} end)
end
