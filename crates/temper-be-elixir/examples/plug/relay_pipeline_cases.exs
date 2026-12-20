defmodule Consumer.RelayTransport do
  # Keep the actual Plug.Test response adapter. Script read boundaries
  # independently of the request's framing, including an empty last read.
  def send_chunked({{adapter, state}, parts, failure}, status, headers) do
    {:ok, body, next} = adapter.send_chunked(state, status, headers)
    {:ok, body, {adapter, next, parts, failure, 0}}
  end

  def read_req_body({adapter, state, [part | rest], failure, index}, opts) do
    send(self(), {:relay, {:read, index, opts}})

    case failure do
      {:read, ^index, reason} ->
        {:error, reason}

      _ ->
        tag = if rest == [], do: :ok, else: :more
        {tag, part, {adapter, state, rest, failure, index + 1}}
    end
  end

  def chunk({adapter, state, rest, failure, next}, data) do
    index = next - 1
    send(self(), {:relay, {:write, index, data}})

    case failure do
      {:write, ^index, reason} ->
        {:error, reason}

      _ ->
        {:ok, body, updated} = adapter.chunk(state, data)
        {:ok, body, {adapter, updated, rest, failure, next}}
    end
  end
end

defmodule Consumer.RelayPipelineTest do
  use ExUnit.Case, async: true

  @opts [length: 2, read_length: 2]
  @parts [<<0, 255>>, "\r\n", "π", <<128>>]

  defp events(acc) do
    receive do
      {:plug_conn, :sent} -> events([:sent | acc])
      {:relay, event} -> events([event | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp reference(conn) do
    case Plug.Conn.read_body(conn, @opts) do
      {:ok, data, next} ->
        Plug.Conn.chunk(next, data)

      {:more, data, next} ->
        case Plug.Conn.chunk(next, data) do
          {:ok, written} -> reference(written)
          error -> error
        end

      error ->
        error
    end
  end

  defp generated(conn) do
    Temper.Middleware.relay_body(
      {:ok, conn},
      fn {:ok, current} -> Temper.Plug.Conn.read_body(current, @opts) end,
      fn {_, data, next} -> Temper.Plug.Conn.chunk(next, data) end,
      &match?({:error, _}, &1),
      &match?({:more, _, _}, &1)
    )
  end

  defp run(test, api, relay, method, parts, failure) do
    input = test.conn(method, "/relay")
    adapter = {Consumer.RelayTransport, {input.adapter, parts, failure}}
    ready = api.send_chunked(%{input | adapter: adapter}, 200)

    result =
      case relay.(ready) do
        {:ok, %{adapter: {_, {_, _, [], _, count}}} = conn} ->
          {:ok, conn.status, conn.state, conn.resp_body, count}

        {:error, _} = error ->
          error
      end

    {result, events([])}
  end

  defp compare(method, parts, failure) do
    expected = run(Plug.Test, Plug.Conn, &reference/1, method, parts, failure)
    actual = run(Temper.Plug.Test, Temper.Plug.Conn, &generated/1, method, parts, failure)
    assert actual === expected
    actual
  end

  defp trace(parts) do
    Enum.with_index(parts)
    |> Enum.flat_map(fn {data, index} ->
      read = {:read, index, @opts}
      if data == "", do: [read], else: [read, {:write, index, data}]
    end)
  end

  test "every nonempty part is forwarded before the next read" do
    for method <- [:post, :head],
        parts <- [[""], ["a"], @parts, @parts ++ [""], ["", "a", "", "b"]] do
      body = if method == :head, do: "", else: IO.iodata_to_binary(parts)

      assert compare(method, parts, nil) ==
               {{:ok, 200, :chunked, body, length(parts)}, [:sent | trace(parts)]}
    end
  end

  for operation <- [:read, :write] do
    test "a rejected #{operation} preserves the error and stops all further adapter calls" do
      for method <- [:post, :head], reason <- [:closed, :timeout, {:reset, 7}], index <- 0..3 do
        failure = {unquote(operation), index, reason}

        through_failure =
          Enum.take(trace(@parts), 2 * index + unquote(if operation == :read, do: 1, else: 2))

        assert compare(method, @parts, failure) == {{:error, reason}, [:sent | through_failure]}
      end
    end
  end
end
