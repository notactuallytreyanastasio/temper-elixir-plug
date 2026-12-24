defmodule Consumer.CommitProbe do
  def init(opts), do: Keyword.fetch!(opts, :probe)

  def step(fault, event) do
    send(self(), {:step, event})
    if event == fault, do: raise(ArgumentError, "failed at #{event}")
  end

  def get(_, key, {table, _}) do
    case :ets.lookup(table, key) do
      [] -> {nil, %{}}
      [{^key, values}] -> {key, values}
    end
  end

  def delete(_, key, {table, fault}) do
    step(fault, :delete)
    :ets.delete(table, key)
  end

  def put(_, id, values, {table, fault}) do
    step(fault, :put)
    key = id || "new"
    :ets.insert(table, {key, values})

    case fault do
      :overflow -> String.duplicate("x", 4097)
      :newline -> "bad\nvalue"
      _ -> key
    end
  end

  def send_resp(fault, status, headers, body) do
    send(self(), {:step, {status, headers, body}})
    step(fault, :delivery)
    {:ok, body, fault}
  end
end

defmodule Consumer.SessionCommitTest do
  use ExUnit.Case, async: true
  alias Consumer.CommitProbe

  @reference {Plug.Test, Plug.Conn, Plug.Session}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session}
  @old %{"count" => 1}
  @updated %{"count" => 2}

  defp trace(acc) do
    receive do
      {:step, step} -> trace([step | acc])
      {:plug_conn, :sent} -> trace([:sent | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp run({client, api, session}, action, fault) do
    table = :ets.new(:sessions, [:private])
    :ets.insert(table, {"old", @old})
    config = session.init(key: "sid", store: CommitProbe, probe: {table, fault})

    request = fn cookie ->
      conn = client.conn(:get, "/cart")
      conn = if cookie, do: client.put_req_cookie(conn, "sid", cookie), else: conn
      session.call(conn, config)
    end

    conn =
      request.("old")
      |> api.register_before_send(&tap(&1, fn _ -> CommitProbe.step(fault, :after_store) end))
      |> api.fetch_session()
      |> then(fn conn ->
        if action == :read do
          conn
        else
          conn |> api.put_session(:count, 2) |> api.configure_session([{action, true}])
        end
      end)
      |> api.register_before_send(&tap(&1, fn _ -> CommitProbe.step(fault, :before_store) end))

    result =
      try do
        sent = api.send_resp(%{conn | adapter: {CommitProbe, fault}}, 200, "ok")
        {:ok, sent.state, sent.resp_cookies}
      rescue
        error -> {:error, List.last(Module.split(error.__struct__)), Exception.message(error)}
      end

    steps = trace([])

    # A failed response leaves the client holding its original cookie.
    cookie =
      case result do
        {:ok, :sent, %{"sid" => %{max_age: 0}}} -> nil
        {:ok, :sent, %{"sid" => %{value: key}}} -> key
        _ -> "old"
      end

    next = request.(cookie) |> api.fetch_session() |> api.get_session()
    records = Map.new(:ets.tab2list(table))
    :ets.delete(table)
    {result, steps, records, next}
  end

  defp compare(action, fault) do
    expected = run(@reference, action, fault)
    actual = run(@generated, action, fault)
    assert actual === expected
    {result, steps, records, next} = actual

    if action in [:read, :ignore] do
      refute :put in steps
      refute :delete in steps
      assert records == %{"old" => @old}
      if fault == :none, do: assert(result == {:ok, :sent, %{}})
    end

    if fault == :none do
      assert {:ok, :sent, _} = result
      assert List.last(steps) == :sent

      expected =
        case action do
          :drop -> %{}
          idle when idle in [:read, :ignore] -> @old
          _ -> @updated
        end

      assert next == expected
    else
      kind =
        case fault do
          :overflow -> "CookieOverflowError"
          :newline -> "InvalidHeaderError"
          _ -> "ArgumentError"
        end

      assert {:error, ^kind, _} = result
      refute :sent in steps
      assert next == Map.get(records, "old", %{})
    end

    records
  end

  test "session configuration is matched before installing a fetch callback" do
    for {client, _, session} <- [@reference, @generated] do
      conn = client.conn(:get, "/")
      config = %{store: CommitProbe, store_config: :unused, key: "sid"}

      for invalid <- [nil, [], %{} | Enum.map(Map.keys(config), &Map.delete(config, &1))] do
        error = assert_raise MatchError, fn -> session.call(conn, invalid) end
        assert error.term === invalid
      end

      pending = session.call(conn, config)
      assert is_function(pending.private.plug_session_fetch, 1)
      assert trace([]) == []
    end
  end

  test "before-send removal of session data writes nil and preserves renewal order" do
    for {client, api, session} <- [@reference, @generated], action <- [:write, :renew] do
      table = :ets.new(:sessions, [:private])
      :ets.insert(table, {"old", @old})
      config = session.init(key: "sid", store: CommitProbe, probe: {table, :none})

      sent =
        client.conn(:get, "/")
        |> client.put_req_cookie("sid", "old")
        |> session.call(config)
        |> api.fetch_session()
        |> api.put_private(:plug_session_info, action)
        |> api.register_before_send(fn conn ->
          %{conn | private: Map.delete(conn.private, :plug_session)}
        end)
        |> api.send_resp(200, "ok")

      id = if action == :renew, do: "new", else: "old"
      assert sent.resp_cookies["sid"].value == id
      assert :ets.tab2list(table) == [{id, nil}]
      assert trace([]) == if(action == :renew, do: [:delete, :put, :sent], else: [:put, :sent])
      :ets.delete(table)
    end
  end

  test "commit rejects invalid private fields before touching the store" do
    for {client, api, session} <- [@reference, @generated] do
      config = session.init(key: "sid", store: CommitProbe, probe: {:unused, :none})
      loaded = client.conn(:get, "/") |> session.call(config) |> api.fetch_session()
      [commit | _] = loaded.private.before_send

      for invalid <- [nil, false, [plug_session_info: :ignore]] do
        error = assert_raise BadMapError, fn -> commit.(%{loaded | private: invalid}) end
        assert error.term === invalid
      end

      assert trace([]) == []
    end
  end

  test "later failures preserve store changes even when the client receives no cookie" do
    for action <- [:read, :ignore, :write, :renew, :drop],
        fault <- [:none, :before_store, :after_store, :delivery] do
      records = compare(action, fault)

      cond do
        fault == :before_store or action in [:read, :ignore] -> assert records == %{"old" => @old}
        action == :drop -> assert records == %{}
        action == :renew -> assert records == %{"new" => @updated}
        true -> assert records == %{"old" => @updated}
      end
    end
  end

  test "a failed renewal can delete the original before the replacement write fails" do
    for action <- [:renew, :drop], do: assert(compare(action, :delete) == %{"old" => @old})
    assert compare(:renew, :put) == %{}
    assert compare(:write, :put) == %{"old" => @old}
  end

  test "cookie encoding errors happen after persistence" do
    for fault <- [:overflow, :newline] do
      assert compare(:renew, fault) == %{"new" => @updated}
      assert compare(:write, fault) == %{"old" => @updated}
    end
  end
end
