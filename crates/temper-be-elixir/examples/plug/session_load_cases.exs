defmodule Consumer.SessionStore do
  def init(opts), do: Keyword.fetch!(opts, :stored)

  def get(conn, cookie, stored) do
    send(self(), {:store, {:get, cookie, conn.req_cookies}})

    case cookie do
      "raise" -> raise ArgumentError, "store unavailable"
      "throw" -> throw(:busy)
      "shape" -> {:unexpected, stored, :extra}
      "invalid" -> {:id, :invalid}
      "zero" -> {0, stored}
      "false" -> {false, stored}
      "absent" -> {nil, stored}
      _ -> {{:id, cookie}, stored}
    end
  end

  def put(_, id, session, _) do
    send(self(), {:store, {:put, id, session}})
    "written"
  end

  def delete(_, id, _), do: send(self(), {:store, {:delete, id}})
end

defmodule Consumer.SessionLoadTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Session}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session}
  @stored %{"shared" => :remote, "nested" => %{"old" => 1}, "binary" => <<255, 0>>}
  @private %{"shared" => nil, "nested" => %{"new" => 2}, "flag" => false}
  @large Map.merge(@private, Map.new(1..40, &{"item#{&1}", &1}))

  test "session reads distinguish invalid private maps from missing sessions" do
    for {client, api, _} <- [@reference, @generated] do
      conn = client.conn(:get, "/")

      for invalid <- [nil, false, [plug_session: %{}], {:not, :a_map}] do
        broken = %{conn | private: invalid}
        error = assert_raise BadMapError, fn -> api.get_session(broken) end
        assert error.term === invalid
        assert_raise BadMapError, fn -> api.get_session(broken, :key, :default) end
      end

      for private <- [%{}, %{plug_session: nil}, %{plug_session: false}] do
        assert_raise ArgumentError, "session not fetched, call fetch_session/2", fn ->
          api.get_session(%{conn | private: private}, :key, :default)
        end
      end
    end
  end

  test "session defaults apply only to absent keys, including on large maps" do
    token = make_ref()
    entries = Map.merge(@large, %{"nil" => nil, "false" => false, <<255>> => token})

    for {client, api, _} <- [@reference, @generated] do
      conn = client.conn(:get, "/") |> api.put_private(:plug_session, entries)
      assert api.get_session(conn, nil, token) === nil
      assert api.get_session(conn, false, token) === false
      assert api.get_session(conn, <<255>>, nil) === token
      assert api.get_session(conn, "missing", token) === token
      assert api.get_session(conn, :missing) === nil
      assert api.get_session(conn) === entries
    end
  end

  test "absent, completed and invalid fetch entries remain distinct" do
    for {client, api, _} <- [@reference, @generated] do
      conn = client.conn(:get, "/") |> api.put_req_header("cookie", "sid=abc")

      assert_raise ArgumentError, "cannot fetch session without a configured session plug", fn ->
        api.fetch_session(conn)
      end

      done = api.put_private(conn, :plug_session_fetch, :done)
      assert api.fetch_session(done) === done

      for invalid <- [nil, false, :error] do
        pending = api.put_private(conn, :plug_session_fetch, invalid)
        error = assert_raise BadFunctionError, fn -> api.fetch_session(pending) end
        assert error.term === invalid
      end
    end
  end

  test "a custom fetch sees decoded cookies exactly once and can throw" do
    for {client, api, _} <- [@reference, @generated] do
      conn = client.conn(:get, "/") |> api.put_req_header("cookie", "sid=abc")

      callback = fn ready ->
        send(self(), {:decoded, ready.req_cookies})
        throw(:unavailable)
      end

      pending = api.put_private(conn, :plug_session_fetch, callback)
      assert catch_throw(api.fetch_session(pending)) == :unavailable
      assert_received {:decoded, %{"sid" => "abc"}}
      refute_received {:decoded, _}
    end
  end

  defp setup_conn({client, api, session}, cookie, overrides) do
    config = session.init(key: "sid", store: Consumer.SessionStore, stored: @stored)
    conn = client.conn(:get, "/account")
    conn = if cookie, do: client.put_req_cookie(conn, "sid", cookie), else: conn
    conn = if overrides, do: api.put_private(conn, :plug_session, overrides), else: conn
    pending = session.call(conn, config)
    refute_received {:store, _}
    pending
  end

  defp events(acc \\ []) do
    receive do
      {:store, event} -> events([event | acc])
      {:plug_conn, :sent} -> events([:sent | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp request({client, api, _} = modules, cookie, overrides, action) do
    pending = setup_conn(modules, cookie, overrides)
    loaded = api.fetch_session(pending)
    assert api.fetch_session(loaded) === loaded
    assert loaded.private.plug_session_fetch == :done
    assert length(loaded.private.before_send) == 1
    values = api.get_session(loaded)

    ready =
      case action do
        :read -> loaded
        :write -> api.put_session(loaded, :touch, 1)
        :renew -> api.configure_session(loaded, renew: true)
        :drop -> api.configure_session(loaded, drop: true)
        :ignore -> loaded |> api.put_session(:touch, 1) |> api.configure_session(ignore: true)
      end

    sent = api.send_resp(ready, 200, "ok")
    {values, sent.resp_cookies, client.sent_resp(sent), events()}
  end

  test "fetch once and preserve opaque store identifiers through commit" do
    for {cookie, id} <- [
          {nil, nil},
          {"", {:id, ""}},
          {"old", {:id, "old"}},
          {"zero", 0},
          {"false", false},
          {"absent", nil}
        ],
        overrides <- [nil, @private, @large],
        action <- [:read, :write, :renew, :ignore, :drop] do
      expected = request(@reference, cookie, overrides, action)
      actual = request(@generated, cookie, overrides, action)
      assert actual === expected
      {values, _, {200, _, "ok"}, trace} = actual
      assert values === Map.merge(if(cookie, do: @stored, else: %{}), overrides || %{})
      reads = if cookie, do: [{:get, cookie, %{"sid" => cookie}}], else: []

      writes =
        case action do
          :read -> []
          :ignore -> []
          :drop -> if(id, do: [{:delete, id}], else: [])
          :write -> [{:put, id, Map.put(values, "touch", 1)}]
          :renew -> if(id, do: [{:delete, id}], else: []) ++ [{:put, nil, values}]
        end

      assert trace === reads ++ writes ++ [:sent]
    end
  end

  defp retry({client, api, _} = modules, cookie) do
    pending = setup_conn(modules, cookie, @private)

    failure =
      try do
        api.fetch_session(pending)
        flunk("fetch unexpectedly succeeded")
      rescue
        error in [ArgumentError, MatchError, BadMapError] -> {:error, error}
      catch
        :throw, reason ->
          {:throw, reason}
      end

    assert events() == [{:get, cookie, %{"sid" => cookie}}]
    loaded = pending |> client.put_req_cookie("sid", "retry") |> api.fetch_session()
    assert length(loaded.private.before_send) == 1
    assert events() == [{:get, "retry", %{"sid" => "retry"}}]
    {failure, api.get_session(loaded)}
  end

  test "propagate store errors before registering a commit and retry the original connection" do
    for cookie <- ["raise", "throw", "shape", "invalid"] do
      expected = retry(@reference, cookie)
      assert retry(@generated, cookie) === expected
    end
  end
end
