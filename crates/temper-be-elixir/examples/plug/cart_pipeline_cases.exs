defmodule Consumer.CartPipelineTest do
  use ExUnit.Case, async: false

  @reference {Plug.Test, Plug.Conn, Plug.Session}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session}

  defp store(:ets), do: [store: :ets, table: :ets.new(:carts, [:private, :set])]
  defp store(:signed), do: [store: :cookie, signing_salt: "cart"]
  defp store(:encrypted), do: store(:signed) ++ [encryption_salt: "cart contents"]

  defp update(c, api, "POST", ["cart", item]) do
    cart = api.get_session(c, :cart, %{})
    api.put_session(c, "cart", Map.update(cart, item, 1, &(&1 + 1)))
  end

  defp update(c, api, "DELETE", ["cart"]), do: api.delete_session(c, :cart)
  defp update(c, api, "DELETE", ["all"]), do: api.clear_session(c)

  defp update(c, api, "POST", ["locale", value]), do: api.put_session(c, :locale, value)

  defp update(c, api, "POST", ["preview"]) do
    c |> api.configure_session(ignore: true) |> api.put_session(:cart, %{"sample" => 1})
  end

  defp update(c, api, "POST", ["checkout"]) do
    c |> api.configure_session(renew: true) |> api.delete_session("cart")
  end

  # The JSON snapshot is taken before delivery. The next request must
  # see changes from this callback registered after the session fetch.
  defp update(c, api, "POST", ["bonus"]) do
    api.register_before_send(c, &api.put_session(&1, :cart, %{"gift" => 1}))
  end

  defp update(c, api, "POST", ["leave"]), do: api.configure_session(c, drop: true)
  defp update(c, _, "GET", ["cart"]), do: c

  defp respond(c, api) do
    c = update(c, api, c.method, c.path_info)
    view = [api.get_session(c, "cart", %{}), api.get_session(c, :locale, "en")]
    c |> api.put_resp_content_type("application/json") |> api.send_resp(200, JSON.encode!(view))
  end

  # Compare all cookie attributes. Values are opaque and are exercised by
  # recycling each application's own response into its next request.
  defp response({status, headers, bytes}, effect, scheme) do
    cookies = for {"set-cookie", value} <- headers, do: value

    case effect do
      :read ->
        assert cookies == []

      :expire ->
        assert ["shop=" <> attrs] = cookies
        assert attrs =~ "max-age=0"

      :write ->
        assert ["shop=" <> value] = cookies
        [payload, attrs] = String.split(value, ";", parts: 2)
        refute payload == ""
        assert attrs =~ "path=/"
        assert attrs =~ "HttpOnly"
        assert attrs =~ "SameSite=Lax"
        assert String.contains?(attrs, "secure") == (scheme == "https")
    end

    headers =
      Enum.map(headers, fn
        {"set-cookie", "shop=" <> value} ->
          [_, attrs] = String.split(value, ";", parts: 2)
          {"set-cookie", "shop=<opaque>;" <> attrs}

        pair ->
          pair
      end)

    {status, headers, bytes}
  end

  defp workflow({client, api, session}, kind, scheme, steps) do
    config =
      session.init(store(kind) ++ [key: "shop", path: "/", same_site: "Lax", http_only: true])

    key = :crypto.strong_rand_bytes(64)

    {responses, _} =
      Enum.map_reduce(steps, %{}, fn {shopper, method, path, effect, view}, previous ->
        input = client.conn(method, scheme <> "://shop.example.org" <> path)

        input =
          case Map.fetch(previous, shopper) do
            {:ok, last} -> client.recycle_cookies(input, last)
            :error -> input
          end

        sent =
          %{input | secret_key_base: key}
          |> session.call(config)
          |> api.fetch_session()
          |> respond(api)

        reply = response(client.sent_resp(sent), effect, scheme)
        assert {200, _, body} = reply
        assert JSON.decode!(body) === view
        {reply, Map.put(previous, shopper, sent)}
      end)

    responses
  end

  defp cart_steps do
    empty = [%{}, "en"]
    first = [%{"tea" => 1}, "en"]
    second = [%{"coffee" => 1}, "en"]
    cart = [%{"tea" => 2, "cake" => 1}, "fr"]

    [
      {:a, :get, "/cart", :read, empty},
      {:a, :post, "/cart/tea", :write, first},
      {:b, :get, "/cart", :read, empty},
      {:b, :post, "/cart/coffee", :write, second},
      {:a, :get, "/cart", :read, first},
      {:a, :post, "/cart/tea", :write, [%{"tea" => 2}, "en"]},
      {:a, :post, "/locale/fr", :write, [%{"tea" => 2}, "fr"]},
      {:a, :post, "/cart/cake", :write, cart},
      {:a, :post, "/preview", :read, [%{"sample" => 1}, "fr"]},
      {:a, :get, "/cart", :read, cart},
      {:b, :get, "/cart", :read, second},
      {:a, :delete, "/cart", :write, [%{}, "fr"]},
      {:a, :get, "/cart", :read, [%{}, "fr"]},
      {:a, :post, "/cart/tea", :write, [%{"tea" => 1}, "fr"]},
      {:a, :post, "/checkout", :write, [%{}, "fr"]},
      {:a, :get, "/cart", :read, [%{}, "fr"]},
      {:a, :delete, "/all", :write, empty},
      {:a, :get, "/cart", :read, empty},
      {:b, :post, "/leave", :expire, second},
      {:b, :get, "/cart", :read, empty},
      {:b, :post, "/leave", :read, empty},
      {:a, :post, "/bonus", :write, empty},
      {:a, :get, "/cart", :read, [%{"gift" => 1}, "en"]},
      {:b, :get, "/cart", :read, empty}
    ]
  end

  for kind <- [:ets, :signed, :encrypted], scheme <- ["http", "https"] do
    test "two independent carts with #{kind} sessions over #{scheme}" do
      steps = cart_steps()
      expected = workflow(@reference, unquote(kind), unquote(scheme), steps)
      assert workflow(@generated, unquote(kind), unquote(scheme), steps) === expected
    end
  end
end
