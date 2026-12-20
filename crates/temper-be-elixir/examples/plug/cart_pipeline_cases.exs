defmodule Consumer.CartPipelineTest do
  use ExUnit.Case, async: false

  @reference {Plug.Test, Plug.Conn, Plug.Session}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session}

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
      Consumer.Cart.config(session, kind, :private)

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
          |> Consumer.Cart.respond(api, input.path_info)

        reply = response(client.sent_resp(sent), effect, scheme)
        assert {200, _, body} = reply
        assert JSON.decode!(body) === view
        {reply, Map.put(previous, shopper, sent)}
      end)

    responses
  end

  for kind <- [:ets, :signed, :encrypted], scheme <- ["http", "https"] do
    test "two independent carts with #{kind} sessions over #{scheme}" do
      steps = Consumer.Cart.steps()
      expected = workflow(@reference, unquote(kind), unquote(scheme), steps)
      assert workflow(@generated, unquote(kind), unquote(scheme), steps) === expected
    end
  end
end
