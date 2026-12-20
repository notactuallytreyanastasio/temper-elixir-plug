defmodule Consumer.SessionStore do
  def init(opts), do: Keyword.fetch!(opts, :stored)

  def get(conn, cookie, stored) do
    send(self(), {:store, {:get, cookie, conn.req_cookies}})

    case cookie do
      "raise" -> raise ArgumentError, "store unavailable"
      "throw" -> throw(:busy)
      "shape" -> {:unexpected, stored, :extra}
      "invalid" -> {:id, :invalid}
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
      end

    sent = api.send_resp(ready, 200, "ok")
    {values, sent.resp_cookies, client.sent_resp(sent), events()}
  end

  test "fetch once and overlay private values before reading, writing or renewing" do
    for cookie <- [nil, "", "old"],
        overrides <- [nil, @private, @large],
        action <- [:read, :write, :renew] do
      expected = request(@reference, cookie, overrides, action)
      actual = request(@generated, cookie, overrides, action)
      assert actual === expected
      {values, _, {200, _, "ok"}, trace} = actual
      assert values === Map.merge(if(cookie, do: @stored, else: %{}), overrides || %{})
      id = if cookie, do: {:id, cookie}
      reads = if cookie, do: [{:get, cookie, %{"sid" => cookie}}], else: []

      writes =
        case action do
          :read -> []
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
