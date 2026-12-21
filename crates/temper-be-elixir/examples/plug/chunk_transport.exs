defmodule Consumer.ChunkTransport do
  def send_chunked({{adapter, payload}, mode}, status, headers) do
    send(self(), {:stream, {:start, status, headers}})
    {:ok, body, next} = adapter.send_chunked(payload, status, headers)
    {:ok, body, {{adapter, next}, mode}}
  end

  def chunk({{adapter, payload}, mode}, data) do
    send(self(), {:stream, {:write, data}})

    case mode do
      :ack ->
        :ok

      {0, reason} ->
        {:error, reason}

      {remaining, reason} ->
        {:ok, body, next} = adapter.chunk(payload, data)
        {:ok, body, {{adapter, next}, {remaining - 1, reason}}}
    end
  end
end
