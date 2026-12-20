defmodule Consumer.Cart do
  def config(session, kind, access) do
    opts =
      case kind do
        :ets -> [store: :ets, table: :ets.new(:carts, [access, :set])]
        :signed -> [store: :cookie, signing_salt: "cart"]
        :encrypted -> [store: :cookie, signing_salt: "cart", encryption_salt: "cart contents"]
      end

    session.init(opts ++ [key: "shop", path: "/", same_site: "Lax", http_only: true])
  end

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

  def respond(c, api, path) do
    c = update(c, api, c.method, path)
    view = [api.get_session(c, "cart", %{}), api.get_session(c, :locale, "en")]
    c |> api.put_resp_content_type("application/json") |> api.send_resp(200, JSON.encode!(view))
  end

  def steps do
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
end
