Code.require_file("reference_offers.exs", __DIR__)
Code.require_file("order_book_inputs.exs", __DIR__)

defmodule Consumer.OrderBookTest do
  use ExUnit.Case, async: true
  alias Consumer.OrderBook

  @reference {Plug.Test, Plug.Conn, Consumer.OrderReference, Consumer.ReferenceOffers}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders, Temper.Middleware}

  defp request({client, api, orders, matcher}, table, method, id, body, headers \\ []) do
    conn =
      client.conn(method, "/book/" <> id, body)
      |> api.put_req_header("content-type", "application/x-www-form-urlencoded")

    conn = Enum.reduce(headers, conn, fn {k, v}, c -> api.put_req_header(c, k, v) end)
    sent = OrderBook.call(conn, table, id, orders, api, matcher)
    client.sent_resp(sent)
  rescue
    error in [Plug.Parsers.BadEncodingError, Temper.Plug.Parsers.BadEncodingError] ->
      {Map.fetch!(error, :plug_status), [], "invalid form"}
  end

  test "subsequent requests observe committed order revisions" do
    table = OrderBook.new()

    for {_, method, id, body, status, message} <- Consumer.OrderBookInputs.steps() do
      result = request(@generated, table, method, id, body)
      assert result === request(@reference, table, method, id, body)
      assert {^status, _, ^message} = result
    end
  end

  test "clients share order revisions but keep independent response counters" do
    alias Temper.Orders
    table = OrderBook.new()
    initial = Orders.temper_main()
    clients = %{0 => {initial, []}, 1 => {initial, []}}

    final =
      Enum.reduce(Consumer.OrderBookInputs.steps(), clients, fn row, clients ->
        {client, method, id, body, expected, _} = row
        {status, _, _} = request(@generated, table, method, id, body)
        assert status == expected
        {previous, history} = Map.fetch!(clients, client)
        {streak, current} = Orders.record_response(previous, status)
        newest = [status | history]
        assert streak == length(Enum.take_while(newest, &(&1 >= 400)))
        assert Orders.Outcomes.streak(current) == streak
        assert {0, ^current} = Orders.initial_streak(current)
        assert Orders.responses(current) == length(newest)
        assert Orders.errors(current) == Enum.count(newest, &(&1 >= 400))
        assert Orders.responses(previous) == length(history)
        Map.put(clients, client, {current, newest})
      end)

    assert Orders.responses(initial) == 0
    assert Orders.errors(initial) == 0
    assert Orders.temper_main() == initial
    assert Enum.sum(for {_, {state, _}} <- final, do: Orders.responses(state)) == 26
  end

  test "conditional requests cannot overwrite edits or replay a deleted order's tag" do
    compare_conditions(Consumer.OrderBookInputs.conditional())
  end

  test "cache validation selects GET and HEAD responses without committing rejected changes" do
    compare_conditions(Consumer.OrderBookInputs.cache())
  end

  test "combined validators allow a corrected edit once and prevent stale replays" do
    compare_conditions([
      {0, "POST", "note=tea", nil, 201, "1: tea", :tea},
      {1, "PUT", "note=hot", :tea, 200, "2: hot", nil},
      {0, "GET", "", nil, 200, "2: hot", :hot},
      {1, "PATCH", "note=milk", {:both, {:list, :hot}, {:weak, :hot}}, 412, "stale", nil},
      {0, "GET", "", nil, 200, "2: hot", :hot},
      {1, "PATCH", "note=milk", {:both, {:list, :hot}, {:weak, :tea}}, 200, "3: hot\nmilk", nil},
      {0, "GET", "", nil, 200, "3: hot\nmilk", :milk},
      {1, "PATCH", "note=milk", {:both, {:list, :hot}, {:weak, :tea}}, 412, "stale", nil},
      {0, "POST", "_method=DELETE", {:both, :milk, :any}, 412, "stale", nil},
      {1, "GET", "", nil, 200, "3: hot\nmilk", :milk},
      {0, "POST", "_method=DELETE", {:both, :milk, :hot}, 200, "cancelled", nil},
      {1, "POST", "note=tea", {:both, :any, :any}, 412, "stale", nil},
      {0, "GET", "", nil, 404, "missing", nil}
    ])
  end

  defp compare_conditions(rows) do
    table = OrderBook.new()

    Enum.reduce(rows, %{}, fn row, tags ->
      {_, method, body, condition, status, message, name} = row
      headers = Consumer.OrderBookInputs.condition(condition, tags)
      result = request(@generated, table, method, "C", body, headers)
      assert result === request(@reference, table, method, "C", body, headers)
      expected = if method == "HEAD", do: "", else: message
      assert {^status, fields, ^expected} = result
      if method in ["GET", "HEAD"], do: assert({"x-effective-method", method} in fields)
      Consumer.OrderBookInputs.remember(tags, name, fields)
    end)
  end

  test "a single validator permits only one competing edit" do
    for service <- [@reference, @generated] do
      table = OrderBook.new()
      {201, fields, _} = request(service, table, "POST", "A", "note=start")
      tag = List.keyfind(fields, "etag", 0) |> elem(1)

      results =
        1..16
        |> Task.async_stream(
          fn n ->
            request(service, table, "PATCH", "A", "note=#{n}", [{"if-match", tag}])
          end,
          max_concurrency: 8
        )
        |> Enum.map(fn {:ok, result} -> result end)

      assert Enum.frequencies_by(results, &elem(&1, 0)) == %{200 => 1, 412 => 15}
      assert [{200, _, winner}] = Enum.filter(results, &(elem(&1, 0) == 200))
      assert {200, _, ^winner} = request(service, table, "GET", "A", "")
    end
  end

  test "concurrent appends receive unique revisions and lose no notes" do
    for service <- [@reference, @generated] do
      table = OrderBook.new()
      assert {201, _, "1: start"} = request(service, table, "POST", "A", "note=start")

      revisions =
        1..16
        |> Task.async_stream(
          fn n ->
            {200, _, body} = request(service, table, "PATCH", "A", "note=#{n}")
            {revision, _} = Integer.parse(body)
            revision
          end,
          max_concurrency: 8
        )
        |> Enum.map(fn {:ok, revision} -> revision end)

      assert Enum.sort(revisions) == Enum.to_list(2..17)
      assert {200, _, "17: start\n" <> notes} = request(service, table, "GET", "A", "")

      assert notes |> String.split("\n") |> Enum.map(&String.to_integer/1) |> Enum.sort() ==
               Enum.to_list(1..16)
    end
  end
end
