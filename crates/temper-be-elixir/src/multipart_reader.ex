@spec read_part_headers(Plug.Conn.t(), Keyword.t()) :: {:ok, Plug.Conn.headers(), Plug.Conn.t()} | {:done, Plug.Conn.t()}
def read_part_headers(%Plug.Conn{} = conn, opts \\ []) do
  defaults = [length: 64_000, read_length: 64_000, read_timeout: 5000]
  read_part(conn, :headers, opts ++ defaults)
end

@spec read_part_body(Plug.Conn.t(), Keyword.t()) :: {:ok, binary(), Plug.Conn.t()} | {:more, binary(), Plug.Conn.t()} | {:done, Plug.Conn.t()}
def read_part_body(%Plug.Conn{} = conn, opts), do: read_part(conn, "", opts)

defp read_part(%{adapter: {adapter, state}} = conn, acc, opts) do
  case multipart_cursor(conn) do
    :done ->
      {:done, conn}

    {boundary, buffer} ->
      limit = if acc != :headers, do: Keyword.get(opts, :length, 8_000_000)

      {data, state} =
        case buffer do
          "" ->
            {_, bytes, next} = adapter.read_req_body(state, opts)
            {bytes, next}

          _ ->
            {buffer, state}
        end

      result = scan_part(data, acc, state, adapter, opts, boundary, limit)

      case result do
        {:done, state} ->
          {:done, store_cursor(conn, :done, adapter, state)}

        {status, value, rest, state} ->
          {status, value, store_cursor(conn, {boundary, rest}, adapter, state)}
      end
  end
end

defp multipart_cursor(%{private: %{plug_multipart: cursor}}), do: cursor

defp multipart_cursor(conn) do
  {_, raw} = List.keyfind(conn.req_headers, "content-type", 0)
  {:ok, "multipart", _, params} = Temper.Media.content_type(raw)

  case params do
    %{"boundary" => boundary} -> {boundary, ""}
    _ -> :done
  end
end

defp store_cursor(conn, cursor, adapter, state) do
  %{conn | private: Map.put(conn.private, :plug_multipart, cursor), adapter: {adapter, state}}
end

defp scan_part(data, :headers, state, adapter, opts, boundary, limit) do
  case Temper.Scanner.parse_headers(data, boundary) do
    {:ok, headers, rest} -> {:ok, headers, rest, state}
    {:done, _} -> {:done, state}
    :more -> refill_part(data, :headers, adapter, state, opts, boundary, limit)
    {:more, rest} -> refill_part(rest, :headers, adapter, state, opts, boundary, limit)
  end
end

defp scan_part(data, acc, state, _, _, _, limit) when byte_size(acc) > limit,
  do: {:more, acc, data, state}

defp scan_part(data, acc, state, adapter, opts, boundary, limit) do
  case Temper.Scanner.parse_body(data, boundary) do
    {:ok, bytes} -> refill_part("", join_part(acc, bytes), adapter, state, opts, boundary, limit)
    {:ok, bytes, rest} -> refill_part(rest, join_part(acc, bytes), adapter, state, opts, boundary, limit)
    :done -> {:ok, acc, "", state}
    {:done, bytes} -> {:ok, acc <> bytes, "", state}
    {:done, bytes, rest} -> {:ok, acc <> bytes, rest, state}
  end
end

@compile {:inline, join_part: 2}
defp join_part("", bytes) when is_binary(bytes), do: bytes
defp join_part(prefix, bytes), do: prefix <> bytes

defp refill_part(prefix, acc, adapter, state, opts, boundary, limit) do
  reply = adapter.read_req_body(state, opts)
  if match?({:ok, "", _}, reply), do: raise("invalid multipart, body terminated too soon")
  {_, bytes, next} = reply
  scan_part(join_part(prefix, bytes), acc, next, adapter, opts, boundary, limit)
end
