defmodule Consumer.OrderReference do
  def require_order(conn) do
    case Plug.Conn.get_req_header(conn, "x-order-id") do
      [] -> conn |> Plug.Conn.send_resp(400, "missing order") |> Plug.Conn.halt()
      [""] -> conn |> Plug.Conn.send_resp(400, "empty order") |> Plug.Conn.halt()
      [id] -> Plug.Conn.put_resp_header(conn, "x-order-id", id)
      _ -> conn |> Plug.Conn.send_resp(422, "ambiguous order") |> Plug.Conn.halt()
    end
  end

  def audit_order(conn, label) do
    Plug.Conn.register_before_send(conn, &Plug.Conn.put_resp_header(&1, "x-order-audit", label))
  end

  def export_order(conn, "chunks", _, count, produce, _, _, _) do
    started = Plug.Conn.send_chunked(conn, 200)

    Enum.reduce_while(0..(count - 1)//1, {:ok, started}, fn index, {:ok, current} ->
      case Plug.Conn.chunk(current, produce.(index)) do
        {:ok, _} = next -> {:cont, next}
        {:error, _} = error -> {:halt, error}
      end
    end)
  end

  def export_order(conn, mode, path, _, _, _, _, _) do
    case mode do
      "response" -> Plug.Conn.send_resp(conn, 200, "initial")
      "file" -> Plug.Conn.send_file(conn, 200, path)
      "tail" -> Plug.Conn.send_file(conn, 206, path, 3, 3)
      "range" -> Plug.Conn.send_file(conn, 206, path, 1, 3)
      _ -> Plug.Conn.send_resp(conn, 404, "unknown export")
    end
    |> then(&{:ok, &1})
  end

  def search_orders(conn) do
    fetched = Plug.Conn.fetch_query_params(conn, length: 64)

    case Map.fetch(fetched.query_params, "q") do
      :error -> fetched |> Plug.Conn.send_resp(400, "missing query") |> Plug.Conn.halt()
      {:ok, ""} -> fetched |> Plug.Conn.send_resp(400, "empty query") |> Plug.Conn.halt()
      {:ok, text} when is_binary(text) -> Plug.Conn.send_resp(fetched, 200, text)
      {:ok, _} -> fetched |> Plug.Conn.send_resp(422, "expected text") |> Plug.Conn.halt()
    end
  end

  def prepare_submission(conn) do
    opts =
      Plug.Parsers.init(
        parsers: [:urlencoded],
        length: 64,
        read_length: 65,
        query_string_length: 64
      )

    conn
    |> Plug.Parsers.call(opts)
    |> Plug.MethodOverride.call(Plug.MethodOverride.init([]))
    |> Plug.Conn.register_before_send(
      &Plug.Conn.put_resp_header(&1, "x-effective-method", &1.method)
    )
  end

  def finish_submission(conn, status, body, tag) do
    # PUT transforms the submitted form. Fetch its validator on a subsequent GET.
    reply =
      if tag && conn.method in ["GET", "HEAD", "POST"],
        do: Plug.Conn.put_resp_header(conn, "etag", tag),
        else: conn

    Plug.Conn.send_resp(reply, status, body)
  end

  def preview_after_query(conn) do
    conn |> Plug.Conn.fetch_query_params(length: 256) |> preview_note()
  end

  def preview_after_form(conn) do
    opts =
      Plug.Parsers.init(
        parsers: [:urlencoded],
        length: 256,
        read_length: 257,
        query_string_length: 256
      )

    conn |> Plug.Parsers.call(opts) |> preview_note()
  end

  def preview_note(conn) do
    opts =
      Plug.Parsers.init(
        parsers: [:urlencoded],
        length: 64,
        read_length: 65,
        query_string_length: 64
      )

    parsed = Plug.Parsers.call(conn, opts)

    case parsed.params do
      %{"id" => id, "note" => ""} when is_binary(id) ->
        parsed |> Plug.Conn.send_resp(400, "empty note") |> Plug.Conn.halt()

      %{"id" => id, "note" => note} when is_binary(id) and is_binary(note) ->
        Plug.Conn.send_resp(parsed, 200, id <> ": " <> note)

      %{"id" => id} when is_binary(id) ->
        parsed |> Plug.Conn.send_resp(422, "expected text") |> Plug.Conn.halt()

      _ ->
        parsed |> Plug.Conn.send_resp(400, "missing order") |> Plug.Conn.halt()
    end
  end

  def submission_change(conn, current, allowed, excluded) do
    note = Map.get(conn.body_params, "note")
    text = if is_binary(note), do: note
    checked_transition(current, conn.method, text, allowed, excluded)
  end

  def checked_transition(current, method, note, allowed, excluded) do
    action = if method == "HEAD", do: "GET", else: method
    proposed = transition(current, action, note)

    case {proposed.status, allowed, excluded, action} do
      {status, _, _, _} when status >= 400 -> proposed
      {_, true, false, _} -> proposed
      {_, true, true, "GET"} -> reply(current, 304, "")
      _ -> reply(current, 412, "stale")
    end
  end

  def transition(nil, "POST", note) when is_binary(note) and note != "",
    do: saved(%{note: note, revision: 1}, 201)

  def transition(nil, "POST", _), do: reply(nil, 422, "expected note")
  def transition(current, "POST", _), do: reply(current, 409, "already exists")

  def transition(nil, method, _) when method in ["GET", "PUT", "PATCH", "DELETE"],
    do: reply(nil, 404, "missing")

  def transition(current, "GET", _), do: saved(current, 200)
  def transition(_, "DELETE", _), do: reply(nil, 200, "cancelled")

  def transition(current, method, note) when method in ["PATCH", "PUT"] do
    if is_binary(note) and note != "" do
      text = if method == "PUT", do: note, else: current.note <> "\n" <> note
      saved(%{current | note: text, revision: current.revision + 1}, 200)
    else
      reply(current, 422, "expected note")
    end
  end

  def transition(current, _, _), do: reply(current, 405, "unsupported")
  defp saved(order, status), do: reply(order, status, "#{order.revision}: #{order.note}")
  defp reply(order, status, text), do: %{next: order, status: status, body: text}

  def attachment(conn) do
    with_attachment(conn, fn named, file ->
      named
      |> Plug.Conn.put_resp_header("content-type", "application/octet-stream")
      |> Plug.Conn.send_resp(200, File.read!(file.path))
    end)
  end

  def queue_attachment(conn, worker) do
    with_attachment(conn, fn named, file ->
      case Plug.Upload.give_away(file, worker) do
        :ok ->
          send(worker, {:upload, self(), file.path})
          Plug.Conn.send_resp(named, 202, "queued")

        {:error, :unknown_path} ->
          named |> Plug.Conn.send_resp(409, "ownership lost") |> Plug.Conn.halt()
      end
    end)
  end

  defp with_attachment(conn, deliver) do
    opts = Plug.Parsers.init(parsers: [:multipart], length: 32768, read_length: 4096)
    parsed = Plug.Parsers.call(conn, opts)

    case parsed.body_params["file"] do
      %Plug.Upload{content_type: type} = file when type in [nil, "application/octet-stream"] ->
        parsed
        |> Plug.Conn.put_resp_header(
          "x-upload-name",
          Base.url_encode64(file.filename, padding: false)
        )
        |> deliver.(file)

      %Plug.Upload{} ->
        parsed |> Plug.Conn.send_resp(415, "expected binary") |> Plug.Conn.halt()

      _ ->
        parsed |> Plug.Conn.send_resp(422, "expected file") |> Plug.Conn.halt()
    end
  end
end
