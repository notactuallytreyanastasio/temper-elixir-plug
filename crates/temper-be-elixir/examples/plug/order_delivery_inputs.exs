defmodule Consumer.OrderDeliveryInputs do
  @chunks [[<<0>>, [255, 1]], <<128, 2, 3>>]

  def deliver(conn, orders, api, mode, path, chunks \\ @chunks) do
    parts = List.to_tuple(chunks)
    stream(conn, orders, api, mode, path, tuple_size(parts), &elem(parts, &1))
  end

  def stream(conn, orders, api, mode, path, count, produce) do
    orders.export_order(
      conn,
      mode,
      path,
      count,
      produce,
      &{:ok, &1},
      &match?({:error, _}, &1),
      fn {:ok, current}, data -> api.chunk(current, data) end
    )
    |> case do
      {:ok, sent} -> sent
      {:error, _} = error -> error
    end
  end

  def swap(prepared, replacement, api, status) do
    body = if prepared.state == :set, do: "callback", else: prepared.resp_body

    %{
      prepared
      | adapter: replacement.adapter,
        owner: replacement.owner,
        status: status,
        resp_body: body
    }
    |> api.put_resp_header("x-source", "callback")
  end

  # Run both callbacks in one send. The outer callback must observe the
  # replacement before it can restore the prepared delivery mode.
  def repair(conn, api, mode) do
    prepared =
      case mode do
        "response" -> :set
        "chunks" -> :set_chunked
        _ -> :set_file
      end

    temporary = if prepared == :set, do: :unset, else: :set
    status = if mode == "range", do: 206, else: 202
    body = if mode == "response", do: "repaired"

    conn
    |> api.register_before_send(fn
      %{state: ^temporary, status: 409, resp_body: "replacement"} = changed ->
        %{changed | state: prepared, status: status, resp_body: body}
        |> api.put_resp_cookie("export", "ready", secure: false)
        |> api.put_resp_header("x-repaired", mode)
    end)
    |> api.register_before_send(fn %{state: ^prepared} = initial ->
      changed = api.resp(initial, 409, "replacement")

      %{changed | state: temporary}
      |> api.put_resp_cookie("export", String.duplicate("a", 4097), secure: false)
    end)
  end
end
