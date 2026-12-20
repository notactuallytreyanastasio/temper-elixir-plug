defmodule Consumer.SessionOverlapTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Session}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session}
  @actions [:read, :write, :ignore, :renew, :drop]

  defp options(:ets, table), do: [store: :ets, table: table]
  defp options(:signed, _), do: [store: :cookie, signing_salt: "shop"]
  defp options(:encrypted, table), do: options(:signed, table) ++ [encryption_salt: "items"]

  defp prepare(conn, api, action, item) do
    assert api.get_session(conn) == %{"cart" => ["tea"]}

    case action do
      :read ->
        conn

      :drop ->
        api.configure_session(conn, drop: true)

      _ ->
        cart = api.get_session(conn, :cart)
        updated = api.put_session(conn, :cart, cart ++ [item])
        if action == :write, do: updated, else: api.configure_session(updated, [{action, true}])
    end
  end

  # Use the cookie on the wire. An absent Set-Cookie leaves the current jar alone.
  defp deliver(conn, {client, api, _}, action) do
    sent = api.send_resp(conn, 200, JSON.encode!(api.get_session(conn)))
    {200, headers, body} = client.sent_resp(sent)
    cookies = for {"set-cookie", value} <- headers, do: value

    case action do
      a when a in [:read, :ignore] ->
        assert cookies == []
        {:keep, nil, body}

      :drop ->
        assert ["shop=;" <> attributes] = cookies
        assert attributes =~ "max-age=0"
        {:clear, attributes, body}

      _ ->
        assert ["shop=" <> value] = cookies
        [token, attributes] = String.split(value, ";", parts: 2)
        refute token == ""
        {token, attributes, body}
    end
  end

  defp apply_cookie({:keep, _, _}, previous), do: previous
  defp apply_cookie({:clear, _, _}, _), do: nil
  defp apply_cookie({token, _, _}, _), do: token

  defp run({client, api, session} = modules, kind, first, second) do
    table = if kind == :ets, do: :ets.new(:overlap, [:private])
    config = session.init([key: "shop"] ++ options(kind, table))
    secret = :crypto.strong_rand_bytes(64)

    request = fn cookie ->
      input = client.conn(:post, "/cart")
      input = if cookie, do: client.put_req_cookie(input, "shop", cookie), else: input
      %{input | secret_key_base: secret} |> session.call(config) |> api.fetch_session()
    end

    {original, _, _} =
      request.(nil) |> api.put_session(:cart, ["tea"]) |> deliver(modules, :write)

    # Both snapshots exist before either response runs its before-send callbacks.
    left = prepare(request.(original), api, first, "cake")
    right = prepare(request.(original), api, second, "jam")
    a = deliver(left, modules, first)
    b = deliver(right, modules, second)
    left_cookie = apply_cookie(a, original)
    right_cookie = apply_cookie(b, original)
    shared = apply_cookie(b, left_cookie)
    cookies = [original, left_cookie, right_cookie, shared]
    names = cookies |> Enum.reject(&is_nil/1) |> Enum.uniq() |> Enum.with_index() |> Map.new()

    records =
      if table do
        rows =
          Map.new(:ets.tab2list(table), fn {id, data, _} -> {Map.fetch!(names, id), data} end)

        assert map_size(rows) == :ets.info(table, :size)
        rows
      end

    reads = for cookie <- cookies, do: api.get_session(request.(cookie))
    if table, do: :ets.delete(table)
    replies = for {token, attrs, body} <- [a, b], do: {Map.get(names, token, token), attrs, body}
    {replies, records, reads}
  end

  for kind <- [:ets, :signed, :encrypted] do
    test "overlapping #{kind} requests with separate and shared cookie jars" do
      kind = unquote(kind)

      for first <- @actions, second <- @actions do
        expected = run(@reference, kind, first, second)
        actual = run(@generated, kind, first, second)
        assert {first, second, actual} === {first, second, expected}
        {_, records, [original, left, right, shared]} = actual

        if is_map(records) and first == :write and second == :write do
          assert original == %{"cart" => ["tea", "jam"]}
          assert left == right
        end

        if is_map(records) and first in [:drop, :renew] and second == :write do
          assert original == %{"cart" => ["tea", "jam"]}
          assert right == original
        end

        if first == :renew and second == :renew do
          assert left == %{"cart" => ["tea", "cake"]}
          assert right == %{"cart" => ["tea", "jam"]}
        end

        assert shared == if(second in [:read, :ignore], do: left, else: right)
      end
    end
  end
end
