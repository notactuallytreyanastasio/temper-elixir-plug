Code.require_file("reference_offers.exs", __DIR__)
Code.require_file("catalog_cases.exs", __DIR__)

for {name, router, api, head, offers} <- [
      {Consumer.ReferenceCatalog, Plug.Router, Plug.Conn, Plug.Head, Consumer.ReferenceOffers},
      {Consumer.GeneratedCatalog, Temper.Plug.Router, Temper.Plug.Conn, Temper.Plug.Head,
       Temper.Middleware}
    ] do
  routes =
    quote do
      use unquote(router)
      plug(unquote(head))
      plug(:match)
      plug(:dispatch)

      get "/catalog/:sku" do
        Consumer.Catalog.respond(unquote(api), unquote(offers), var!(conn), var!(sku))
      end

      match "/items/:sku", via: [:get, :put] do
        Consumer.Catalog.item(unquote(api), unquote(offers), var!(conn), var!(sku))
      end

      match _ do
        send_resp(var!(conn), 404, "missing")
      end
    end

  Module.create(name, routes, Macro.Env.location(__ENV__))
end

defmodule Consumer.NegotiationTest do
  use ExUnit.Case, async: true

  defp request(client, router, method, fields) do
    deliver(client, router, method, Enum.map(fields, &{"accept", &1}))
  end

  defp deliver(client, router, method, headers) do
    input = client.conn(method, "/catalog/%CF%80")
    headers = headers ++ input.req_headers
    sent = router.call(%{input | req_headers: headers}, router.init([]))
    client.sent_resp(sent)
  end

  test "only the selected representation can validate a cached catalog response" do
    Enum.reduce(Consumer.CatalogCases.conditional(), %{}, fn
      {method, spec, status, type, bytes}, tags ->
        headers = Consumer.CatalogCases.headers(spec, tags)
        expected = deliver(Plug.Test, Consumer.ReferenceCatalog, method, headers)
        actual = deliver(Temper.Plug.Test, Consumer.GeneratedCatalog, method, headers)
        assert actual === expected, inspect({method, spec, expected, actual})
        assert {^status, fields, body} = actual
        assert body == if(method == :head or status == 304, do: "", else: bytes)
        Consumer.CatalogCases.observe(tags, status, type, fields)
    end)
  end

  test "catalog varies by Accept and HEAD keeps the selected headers without a body" do
    for {method, fields, status, type, bytes} <- Consumer.CatalogCases.requests() do
      expected = request(Plug.Test, Consumer.ReferenceCatalog, method, fields)
      actual = request(Temper.Plug.Test, Consumer.GeneratedCatalog, method, fields)
      assert actual === expected, inspect({method, fields, expected, actual})
      assert {^status, headers, body} = actual
      assert {"vary", "accept"} in headers
      assert {"content-type", type <> "; charset=utf-8"} in headers
      assert body == if(method == :head, do: "", else: bytes)
    end
  end
end

defmodule Consumer.ItemTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Consumer.ReferenceCatalog}
  @generated {Temper.Plug.Test, Consumer.GeneratedCatalog}
  @initial <<255, 0, 13, 10>>

  defp client({test, router}) do
    table = :ets.new(:catalog, [:set, :public])
    :ets.insert(table, {"π", @initial})
    {test, router, table}
  end

  defp send_item({test, router, table}, method, validators, bytes, ready) do
    input = test.conn(method, "/items/%CF%80", bytes)
    headers = Enum.map(validators, &{"if-match", &1}) ++ input.req_headers
    assigns = %{items: table, before_commit: ready}
    sent = router.call(%{input | req_headers: headers, assigns: assigns}, router.init([]))
    {status, fields, body} = test.sent_resp(sent)
    tags = for {"etag", tag} <- fields, do: tag
    {status, tags, body}
  end

  defp read(client), do: send_item(client, :get, [], "", fn -> :ok end)
  defp write(client, tags, bytes), do: send_item(client, :put, tags, bytes, fn -> :ok end)

  defp sequence(profile) do
    c = client(profile)
    {200, [first], @initial} = read(c)
    assert {428, [], "if-match required"} = write(c, [], "ignored")
    assert {412, [], "stale"} = write(c, ["W/" <> first], "weak")
    assert {200, [^first], @initial} = read(c)
    assert {204, [second], ""} = write(c, [~s("other,tag", #{first})], "茶")
    refute first == second
    assert {412, [], "stale"} = write(c, [first], "overwrite")
    assert {200, [^second], "茶"} = read(c)
    assert {204, [third], ""} = write(c, [first, second], "")
    assert {200, [^third], ""} = read(c)
    assert {204, [^first], ""} = write(c, ["*"], @initial)
    assert {200, [^first], @initial} = read(c)
    {first, second, third}
  end

  test "PUT requires strong comparison and preserves bytes across rejected writes" do
    assert sequence(@generated) == sequence(@reference)
  end

  test "only complete bodies at or below the limit replace an item" do
    exact = :binary.copy(<<255, 0, 13, 10>>, 6144)

    for profile <- [@reference, @generated] do
      c = client(profile)
      {200, [tag], @initial} = read(c)

      for excess <- [<<1>>, exact] do
        assert {413, [], "too large"} = write(c, [tag], exact <> excess)
        assert {200, [^tag], @initial} = read(c)
      end

      assert {204, [next], ""} = write(c, [tag], exact)
      assert {200, [^next], ^exact} = read(c)
    end
  end

  test "two writers validate the same version, then only one commits before retry" do
    for profile <- [@reference, @generated], winner <- [0, 1] do
      c = client(profile)
      {200, [tag], @initial} = read(c)
      {200, [^tag], @initial} = read(c)
      parent = self()

      writers =
        for bytes <- ["π", <<0, 255>>] do
          task =
            Task.async(fn ->
              send_item(c, :put, [tag], bytes, fn ->
                send(parent, {:ready, self()})

                receive do
                  :commit -> :ok
                after
                  5000 -> flunk("writer was never released")
                end
              end)
            end)

          {task, bytes}
        end

      for {%Task{pid: pid}, _} <- writers, do: assert_receive({:ready, ^pid}, 5000)
      {first, committed} = Enum.at(writers, winner)
      {last, rejected} = Enum.at(writers, 1 - winner)
      send(first.pid, :commit)
      assert {204, [fresh], ""} = Task.await(first)
      refute fresh == tag
      send(last.pid, :commit)
      assert {412, [], "stale"} = Task.await(last)
      assert {200, [^fresh], ^committed} = read(c)
      assert {204, [final], ""} = write(c, [fresh], rejected)
      assert {200, [^final], ^rejected} = read(c)
    end
  end
end
