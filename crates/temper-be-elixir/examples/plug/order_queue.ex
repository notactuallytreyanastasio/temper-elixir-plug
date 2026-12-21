# Test-only, one-shot result retrieval. The listener owns the job table.
defmodule Consumer.OrderQueue do
  def new, do: :ets.new(:uploads, [:set, :public])

  def submit(conn, table, key, orders, api, observer) do
    owner = self()
    worker = spawn(fn -> await_upload(owner, key, observer) end)

    if :ets.insert_new(table, {key, worker}) do
      try do
        sent = orders.queue_attachment(conn, worker)
        if sent.status != 202, do: discard(table, key, worker)
        sent
      catch
        kind, reason ->
          discard(table, key, worker)
          :erlang.raise(kind, reason, __STACKTRACE__)
      end
    else
      send(worker, :discard)
      api.send_resp(conn, 409, "job exists")
    end
  end

  defp discard(table, key, worker) do
    :ets.delete_object(table, {key, worker})
    send(worker, :discard)
  end

  defp await_upload(owner, key, observer) do
    monitor = Process.monitor(owner)

    receive do
      {:upload, ^owner, path} ->
        receive do
          {:DOWN, ^monitor, :process, ^owner, _} ->
            send(observer, {:ready, key, self(), path})
            serve(path)

          :discard ->
            :ok
        after
          10_000 -> :timeout
        end

      :discard ->
        :ok

      {:DOWN, ^monitor, :process, ^owner, _} ->
        :ok
    after
      10_000 -> :timeout
    end
  end

  defp serve(path) do
    receive do
      {:collect, client, ref} -> send(client, {ref, File.read!(path)})
    after
      10_000 -> :timeout
    end
  end

  def collect(conn, table, key, api) do
    case :ets.take(table, key) do
      [] ->
        api.send_resp(conn, 404, "missing")

      [{_, worker}] ->
        ref = Process.monitor(worker)
        send(worker, {:collect, self(), ref})

        receive do
          {^ref, bytes} ->
            Process.demonitor(ref, [:flush])

            conn
            |> api.put_resp_header("content-type", "application/octet-stream")
            |> api.send_resp(200, bytes)

          {:DOWN, ^ref, :process, ^worker, _} ->
            api.send_resp(conn, 410, "gone")
        after
          5000 ->
            Process.demonitor(ref, [:flush])
            api.send_resp(conn, 504, "timeout")
        end
    end
  end
end
