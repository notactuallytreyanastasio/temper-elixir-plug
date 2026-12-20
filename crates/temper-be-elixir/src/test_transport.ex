@behaviour Plug.Conn.Adapter

@impl true
def read_req_body(%{req_body: body} = state, options \\ []) do
  limit = Keyword.get(options, :length, 8_000_000)
  Temper.Portable.read_segment(byte_size(body), limit, fn size, more ->
    data = binary_part(body, 0, size)
    rest = binary_part(body, size, byte_size(body) - size)
    {if(more, do: :more, else: :ok), data, %{state | req_body: rest}}
  end)
end

@impl true
def send_resp(state, status, headers, body) do
  data = Temper.Portable.response_payload(state.method, "", fn -> IO.iodata_to_binary(body) end)
  deliver(state, status, headers, data)
end

@impl true
def send_file(state, status, headers, path, offset, length) do
  data = Temper.Portable.response_payload(state.method, "", fn ->
    %File.Stat{type: :regular, size: size} = File.stat!(path)
    count = if length == :all, do: size, else: length
    {:ok, bytes} = File.open!(path, [:read, :binary], &:file.pread(&1, offset, count))
    bytes
  end)
  deliver(state, status, headers, data)
end

defp deliver(%{owner: owner, ref: ref} = state, status, headers, data) do
  send(owner, {ref, {status, headers, data}})
  {:ok, data, state}
end

@impl true
def send_chunked(state, _status, _headers), do: {:ok, "", %{state | chunks: ""}}

@impl true
def chunk(state, body) do
  Temper.Portable.response_payload(state.method, {:ok, "", state}, fn ->
    chunks = state.chunks <> IO.iodata_to_binary(body)
    {:ok, chunks, %{state | chunks: chunks}}
  end)
end

@impl true
def inform(state, status, headers), do: notify(state, :inform, {status, headers})

@impl true
def push(state, path, headers), do: notify(state, :push, {path, headers})

@impl true
def upgrade(state, protocol, options) do
  notify(state, :upgrade, {protocol, options})
  if protocol == :not_supported, do: {:error, :not_supported}, else: {:ok, state}
end

defp notify(%{owner: owner, ref: ref}, kind, value) do
  send(owner, {ref, kind, value})
  :ok
end

@impl true
def get_peer_data(state), do: Map.fetch!(state, :peer_data)

@impl true
def get_sock_data(state), do: Map.fetch!(state, :sock_data)

@impl true
def get_ssl_data(state), do: Map.fetch!(state, :ssl_data)

@impl true
def get_http_protocol(state), do: Map.fetch!(state, :http_protocol)
