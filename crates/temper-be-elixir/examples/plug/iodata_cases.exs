defmodule Consumer.BodyProbe do
  def send_resp({adapter, state}, status, headers, body) do
    send(self(), {:body_event, {:whole, body}})
    {:ok, bytes, next} = adapter.send_resp(state, status, headers, body)
    {:ok, bytes, {adapter, next}}
  end

  def send_chunked({adapter, state}, status, headers) do
    send(self(), {:body_event, :start})
    {:ok, bytes, next} = adapter.send_chunked(state, status, headers)
    {:ok, bytes, {adapter, next}}
  end

  def chunk({adapter, state}, body) do
    send(self(), {:body_event, {:chunk, body}})

    if body == ["reject"] do
      {:error, :closed}
    else
      {:ok, bytes, next} = adapter.chunk(state, body)
      {:ok, bytes, {adapter, next}}
    end
  end
end

defmodule Consumer.IodataTest do
  use ExUnit.Case, async: true
  @reference {Plug.Test, Plug.Conn}
  @generated {Temper.Plug.Test, Temper.Plug.Conn}
  @valid [
    "",
    [],
    [[], ["", []]],
    [[] | <<>>],
    <<0, 255, 128>>,
    [0, 255],
    ["π", [0, "茶"]],
    [1, 2 | <<3>>],
    [[255 | <<0>>] | "end"],
    Enum.to_list(0..255)
  ]
  @invalid [[-1], [256], ["ok", [:bad]], [nil], [1 | 2], [<<1::1>>], [1 | :bad], [[%{}]]]

  defp events(ref, acc) do
    receive do
      {:body_event, event} -> events(ref, [event | acc])
      {^ref, reply} -> events(ref, [{:reply, reply} | acc])
      {:plug_conn, :sent} -> events(ref, [:sent | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp attempt(fun) do
    case fun.() do
      {:error, _} = error -> error
      {:ok, conn} -> {conn.state, conn.resp_body}
    end
  rescue
    error in ArgumentError -> {:invalid, Exception.message(error)}
  end

  defp run({client, api}, method, mode, body) do
    input = client.conn(method, "/export")
    {_, %{ref: ref}} = input.adapter

    conn =
      api.register_before_send(%{input | adapter: {Consumer.BodyProbe, input.adapter}}, fn c ->
        send(self(), {:body_event, {:before, c.state, c.resp_body}})
        if mode == :repair, do: api.resp(c, 200, ["ok", 0]), else: c
      end)

    {result, retry} =
      case mode do
        :chunk ->
          started = api.send_chunked(conn, 200)
          {:ok, prefix} = api.chunk(started, ["prefix"])
          result = attempt(fn -> api.chunk(prefix, body) end)

          retry =
            if elem(result, 0) != :chunked, do: attempt(fn -> api.chunk(prefix, ["ok", 0]) end)

          {result, retry}

        _ ->
          result = attempt(fn -> {:ok, api.send_resp(conn, 200, body)} end)

          retry =
            if elem(result, 0) == :invalid,
              do: attempt(fn -> {:ok, api.send_resp(conn, 200, ["ok", 0])} end)

          {result, retry}
      end

    {result, retry, events(ref, [])}
  end

  defp compare(method, mode, body) do
    expected = run(@reference, method, mode, body)
    actual = run(@generated, method, mode, body)
    assert actual === expected
    {_, _, trace} = actual
    assert Enum.count(trace, &(&1 == :sent)) == 1
    actual
  end

  test "GET preserves bytes and HEAD suppresses them for whole and chunked responses" do
    for method <- [:get, :head], mode <- [:whole, :chunk], body <- @valid do
      {result, nil, trace} = compare(method, mode, body)
      bytes = IO.iodata_to_binary(body)

      case mode do
        :whole ->
          assert result == {:sent, if(method == :get, do: bytes, else: "")}
          assert [{:before, :set, ^body}, {:whole, ^body}, {:reply, {200, _, _}}, :sent] = trace

        :chunk ->
          assert result == {:chunked, if(method == :get, do: "prefix" <> bytes, else: "")}
          calls = if bytes == "", do: [], else: [{:chunk, body}]

          assert trace ==
                   [{:before, :set_chunked, nil}, :start, :sent, {:chunk, ["prefix"]}] ++ calls
      end
    end
  end

  test "malformed fragments fail during GET conversion and a valid retry succeeds" do
    for mode <- [:whole, :chunk], body <- @invalid do
      {{:invalid, _}, retry, _} = compare(:get, mode, body)
      assert retry == if(mode == :whole, do: {:sent, "ok\0"}, else: {:chunked, "prefixok\0"})
      {result, nil, _} = compare(:head, mode, body)
      assert result in [{:sent, ""}, {:chunked, ""}]

      for method <- [:get, :head] do
        {{:sent, bytes}, nil, trace} = compare(method, :repair, body)
        assert bytes == if(method == :get, do: "ok\0", else: "")
        assert [{:before, :set, ^body}, {:whole, ["ok", 0]} | _] = trace
      end
    end
  end

  test "a rejected chunk leaves the caller's last accepted prefix available" do
    for method <- [:get, :head] do
      {{:error, :closed}, {:chunked, bytes}, _} = compare(method, :chunk, ["reject"])
      assert bytes == if(method == :get, do: "prefixok\0", else: "")
    end
  end
end
