defmodule Consumer.OrderClientTest do
  use ExUnit.Case, async: true

  defp reference(conn) do
    case Plug.Conn.get_req_header(conn, "x-order-id") do
      [] -> conn |> Plug.Conn.send_resp(400, "missing order") |> Plug.Conn.halt()
      [""] -> conn |> Plug.Conn.send_resp(400, "empty order") |> Plug.Conn.halt()
      [id] -> Plug.Conn.put_resp_header(conn, "x-order-id", id)
      _ -> conn |> Plug.Conn.send_resp(422, "ambiguous order") |> Plug.Conn.halt()
    end
  end

  defp run({client, api, plug, gate}, method, ids) do
    headers = [{"x-other", "ignore"} | Enum.map(ids, &{"x-order-id", &1})]
    conn = client.conn(method, "/orders") |> api.prepend_req_headers(headers)

    finish = fn conn ->
      conn |> api.put_resp_header("x-finished", "yes") |> api.send_resp(202, "accepted")
    end

    sent = plug.run(conn, [gate, finish])
    {sent.halted, client.sent_resp(sent)}
  end

  test "a compiled Temper client reads duplicate headers and stops rejected orders" do
    for method <- [:post, :head],
        {ids, status, message} <- [
          {[], 400, "missing order"},
          {[""], 400, "empty order"},
          {["A", "B"], 422, "ambiguous order"},
          {["A", "A"], 422, "ambiguous order"},
          {["", "B"], 422, "ambiguous order"},
          {["A-42"], 202, "accepted"},
          {["0"], 202, "accepted"}
        ] do
      expected = run({Plug.Test, Plug.Conn, Plug, &reference/1}, method, ids)

      actual =
        run(
          {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug, &Temper.Orders.require_order/1},
          method,
          ids
        )

      assert actual === expected
      {halted, {^status, headers, body}} = actual
      assert halted == (status != 202)
      assert body == if(method == :head, do: "", else: message)
      assert List.keymember?(headers, "x-finished", 0) == (status == 202)
      echoed = for {"x-order-id", id} <- headers, do: id
      assert echoed == if(status == 202, do: ids, else: [])
    end
  end
end
