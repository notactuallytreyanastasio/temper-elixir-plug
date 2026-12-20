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

defmodule Consumer.StreamPipelineTest do
  use ExUnit.Case, async: true

  @chunks {[[], ""], ["a", 0], [], [255 | <<1>>], "", ["π", [2]], <<3>>}
  @success {4, :closed}

  defp events(acc) do
    receive do
      {:stream, event} -> events([event | acc])
      {:plug_conn, :sent} -> events([:sent | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp snapshot({:ok, conn}), do: {:ok, conn.status, conn.state, conn.resp_body}
  defp snapshot({:error, _} = error), do: error

  defp run(api, test, method, chunks, mode, fail_at) do
    input = test.conn(method, "/download")
    conn = %{input | adapter: {Consumer.ChunkTransport, {input.adapter, mode}}}

    ready =
      conn
      |> api.register_before_send(fn c ->
        send(self(), {:stream, {:before, c.status, c.state}})
        api.put_resp_header(c, "x-stream", "lazy")
      end)
      |> api.send_chunked(206)

    produce = fn i ->
      send(self(), {:stream, {:pull, i}})
      if i == fail_at, do: raise(ArgumentError, "source failed at #{i}")
      elem(chunks, i)
    end

    write = fn {:ok, current}, data ->
      result = api.chunk(current, data)
      send(self(), {:stream, {:reply, snapshot(result)}})
      result
    end

    result =
      try do
        case api do
          Plug.Conn ->
            Enum.reduce_while(0..(tuple_size(chunks) - 1)//1, {:ok, ready}, fn i, acc ->
              case write.(acc, produce.(i)) do
                {:ok, _} = next -> {:cont, next}
                {:error, _} = error -> {:halt, error}
              end
            end)

          Temper.Plug.Conn ->
            {reply, _state} =
              Temper.Middleware.stream_response(
                %{},
                tuple_size(chunks),
                produce,
                {:ok, ready},
                write,
                &match?({:ok, _}, &1)
              )

            reply
        end
        |> snapshot()
      rescue
        e in ArgumentError -> {:raised, e.message}
      end

    {result, events([])}
  end

  defp compare(method, chunks, mode, fail_at \\ nil) do
    expected = run(Plug.Conn, Plug.Test, method, chunks, mode, fail_at)
    actual = run(Temper.Plug.Conn, Temper.Plug.Test, method, chunks, mode, fail_at)
    assert actual === expected
    {result, [{:before, 206, :set_chunked}, {:start, 206, headers}, :sent | trace]} = actual
    assert {"x-stream", "lazy"} in headers
    {result, trace}
  end

  defp expected_body(:head, _, _), do: ""
  defp expected_body(_, :ack, _), do: ""
  defp expected_body(_, _, values), do: IO.iodata_to_binary(values)

  for method <- [:get, :head] do
    test "lazy #{method} delivery preserves iodata, empty chunks and adapter acknowledgements" do
      method = unquote(method)

      for chunks <- [{}, {"", [[], ""]}, @chunks], mode <- [@success, :ack] do
        {result, trace} = compare(method, chunks, mode)
        values = Tuple.to_list(chunks)
        body = expected_body(method, mode, values)
        assert result === {:ok, 206, :chunked, body}
        assert for({:pull, i} <- trace, do: i) == Enum.to_list(0..(length(values) - 1)//1)

        assert for({:write, data} <- trace, do: data) ==
                 Enum.reject(values, &(IO.iodata_length(&1) == 0))
      end
    end

    test "lazy #{method} stops on the exact rejected write" do
      for reason <- [:closed, :timeout, {:transport, :reset}],
          {index, accepted} <- Enum.with_index([1, 3, 5, 6]) do
        # Failing on a later pull would expose even one speculative read.
        {result, trace} = compare(unquote(method), @chunks, {accepted, reason}, index + 1)
        assert result == {:error, reason}
        assert for({:pull, i} <- trace, do: i) == Enum.to_list(0..index)

        assert Enum.take(trace, -3) == [
                 {:pull, index},
                 {:write, elem(@chunks, index)},
                 {:reply, result}
               ]
      end
    end

    test "lazy #{method} propagates producer failure without another write" do
      for index <- [0, 2, 4, 6] do
        {result, trace} = compare(unquote(method), @chunks, @success, index)
        assert result == {:raised, "source failed at #{index}"}
        assert List.last(trace) == {:pull, index}
        assert Enum.count(trace, &match?({:reply, _}, &1)) == index
      end
    end
  end
end
