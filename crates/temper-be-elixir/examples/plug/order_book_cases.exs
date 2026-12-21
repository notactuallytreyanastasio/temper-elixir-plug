Code.require_file("order_book_inputs.exs", __DIR__)

defmodule Consumer.OrderBookTest do
  use ExUnit.Case, async: true
  alias Consumer.OrderBook

  @reference {Plug.Test, Plug.Conn, Consumer.OrderReference}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}

  defp request({client, api, orders}, table, method, id, body) do
    conn =
      client.conn(method, "/book/" <> id, body)
      |> api.put_req_header("content-type", "application/x-www-form-urlencoded")

    sent = OrderBook.call(conn, table, id, orders, api)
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
