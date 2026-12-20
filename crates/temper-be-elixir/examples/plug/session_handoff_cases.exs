defmodule Consumer.CartJSON do
  def encode(cart) do
    send(self(), :encoded_cart)
    {:ok, JSON.encode!(cart)}
  end

  def decode(bytes) do
    send(self(), :decoded_cart)
    {:ok, JSON.decode!(bytes)}
  end
end

defmodule Consumer.VersionedCart do
  def encode(cart), do: {:ok, "v2:" <> JSON.encode!(cart)}
  def decode("v2:" <> bytes), do: {:ok, JSON.decode!(bytes)}
  def decode(_), do: {:error, :old_format}
end

defmodule Consumer.SessionHandoffTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Session}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session}

  @tea %{"items" => ["茶"]}
  @cake %{"items" => ["茶", "cake"]}
  @checkout Map.put(@cake, "coupon", nil)
  @steps [
    {:create, %{}, @tea, :set},
    {:append, @tea, @cake, :set},
    {:read, @cake, @cake, :keep},
    {:preview, @cake, %{}, :keep},
    {:checkout, @cake, @checkout, :set},
    {:read, @checkout, @checkout, :keep},
    {:drop, @checkout, @checkout, :clear},
    {:read, %{}, %{}, :keep},
    {:create, %{}, @tea, :set},
    {:read, @tea, @tea, :keep}
  ]

  defp update(conn, api, :create), do: api.put_session(conn, :items, ["茶"])

  defp update(conn, api, :append),
    do: api.put_session(conn, :items, api.get_session(conn, :items) ++ ["cake"])

  defp update(conn, api, :preview),
    do: conn |> api.configure_session(ignore: true) |> api.clear_session()

  defp update(conn, api, :checkout),
    do: conn |> api.configure_session(renew: true) |> api.put_session(:coupon, nil)

  defp update(conn, api, :drop), do: api.configure_session(conn, drop: true)
  defp update(conn, _, :read), do: conn

  defp exchange({client, api, session}, config, secret, cookie, {action, before, view, effect}) do
    conn = client.conn(:post, "https://shop.example.org/cart/#{action}")

    conn =
      if cookie, do: api.put_req_header(conn, "cookie", "lang=en; shop=" <> cookie), else: conn

    loaded = %{conn | secret_key_base: secret} |> session.call(config) |> api.fetch_session()
    assert api.get_session(loaded) === before
    ready = update(loaded, api, action)
    sent = api.send_resp(ready, 200, JSON.encode!(api.get_session(ready)))
    {200, headers, body} = client.sent_resp(sent)
    assert JSON.decode!(body) === view
    cookies = for {"set-cookie", value} <- headers, do: value

    case effect do
      :keep ->
        assert cookies == []
        cookie

      :clear ->
        assert ["shop=;" <> attrs] = cookies
        assert attrs =~ "max-age=0"
        nil

      :set ->
        assert ["shop=" <> value] = cookies
        [token, attrs] = String.split(value, ";", parts: 2)
        refute token == ""
        for attr <- ["path=/", "HttpOnly", "secure", "SameSite=Lax"], do: assert(attrs =~ attr)
        token
    end
  end

  defp workflow(options, first, second) do
    secret = :crypto.strong_rand_bytes(64)

    servers =
      for {_, _, session} = server <- [first, second] do
        {server, session.init([key: "shop", same_site: "Lax"] ++ options)}
      end

    Enum.zip(@steps, Stream.cycle(servers))
    |> Enum.reduce(nil, fn {{action, _, _, effect} = step, {server, config}}, cookie ->
      next = exchange(server, config, secret, cookie, step)

      if options[:serializer] == Consumer.CartJSON do
        if cookie, do: assert_received(:decoded_cart)
        if effect == :set, do: assert_received(:encoded_cart)
        refute_received :decoded_cart
        refute_received :encoded_cart
      end

      if table = options[:table] do
        assert :ets.info(table, :size) == if(next, do: 1, else: 0)
        if action == :append, do: assert(next == cookie)
        if action == :checkout, do: refute(next == cookie)
      end

      next
    end)
  end

  test "both implementations can update, renew and drop the same ETS cart" do
    for {a, b} <- [{@reference, @generated}, {@generated, @reference}] do
      table = :ets.new(:cart, [:private])
      workflow([store: :ets, table: table], a, b)
      :ets.delete(table)
    end
  end

  test "alternate signed and encrypted cookie writers with standard and JSON serialization" do
    for {a, b} <- [{@reference, @generated}, {@generated, @reference}],
        encryption <- [[], [encryption_salt: "shop"]],
        serializer <- [:external_term_format, Consumer.CartJSON] do
      workflow([store: :cookie, signing_salt: "cart", serializer: serializer] ++ encryption, a, b)
    end
  end

  test "an incompatible reader leaves the cookie alone until an explicit write" do
    for {{_, _, old_session} = old, {_, _, new_session} = new} <- [
          {@reference, @generated},
          {@generated, @reference}
        ],
        encryption <- [[], [encryption_salt: "shop"]] do
      secret = :crypto.strong_rand_bytes(64)
      opts = [store: :cookie, key: "shop", same_site: "Lax", signing_salt: "cart"] ++ encryption
      legacy = old_session.init([serializer: Consumer.CartJSON] ++ opts)
      current = new_session.init([serializer: Consumer.VersionedCart] ++ opts)
      upgraded = old_session.init([serializer: Consumer.VersionedCart] ++ opts)
      create = {:create, %{}, @tea, :set}
      read = {:read, @tea, @tea, :keep}
      cookie = exchange(old, legacy, secret, nil, create)
      assert exchange(new, current, secret, cookie, {:read, %{}, %{}, :keep}) == cookie
      assert exchange(old, legacy, secret, cookie, read) == cookie
      replacement = exchange(new, current, secret, cookie, create)
      refute replacement == cookie
      assert exchange(old, upgraded, secret, replacement, read) == replacement
    end
  end
end
