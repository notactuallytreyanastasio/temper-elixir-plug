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

  defp reference_audit(conn, label) do
    Plug.Conn.register_before_send(conn, &Plug.Conn.put_resp_header(&1, "x-order-audit", label))
  end

  defp audited({client, api, plug, gate, audit}, method, ids, label) do
    trace = make_ref()

    observe = fn phase ->
      fn pending ->
        send(
          self(),
          {trace, phase, pending.status, api.get_resp_header(pending, "x-order-audit")}
        )

        pending
      end
    end

    conn =
      client.conn(method, "/orders")
      |> api.prepend_req_headers(Enum.map(ids, &{"x-order-id", &1}))
      |> api.put_resp_header("x-order-audit", "original")
      |> api.register_before_send(observe.(:outer))
      |> audit.(label)
      |> api.register_before_send(observe.(:inner))

    assert api.get_resp_header(conn, "x-order-audit") == ["original"]
    refute_received {^trace, _, _, _}
    sent = plug.run(conn, [gate, &api.send_resp(&1, 202, "accepted")])
    {status, headers, _body} = response = client.sent_resp(sent)

    for expected <- [inner: ["original"], outer: [label]] do
      assert_received {^trace, phase, ^status, values}
      assert {phase, values} == expected
    end

    refute_received {^trace, _, _, _}
    assert List.keyfind(headers, "x-order-audit", 0) == {"x-order-audit", label}
    {sent.halted, response}
  end

  test "Temper callbacks capture request labels and update pending responses in LIFO order" do
    upstream = {Plug.Test, Plug.Conn, Plug, &reference/1, &reference_audit/2}

    generated =
      {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug, &Temper.Orders.require_order/1,
       &Temper.Orders.audit_order/2}

    for method <- [:post, :head], ids <- [[], [""], ["A", "B"], ["A-42"]] do
      label = "audit-#{method}-#{length(ids)}"
      assert audited(generated, method, ids, label) === audited(upstream, method, ids, label)
    end
  end

  defp late_audit(client, api, audit) do
    sent = client.conn(:post, "/orders") |> api.send_resp(202, "accepted")

    error =
      assert_raise Module.concat(sent.__struct__, AlreadySentError), fn ->
        audit.(sent, "late")
      end

    {Exception.message(error), client.sent_resp(sent)}
  end

  test "late callback registration preserves the sent response and raises Plug's error" do
    assert late_audit(Temper.Plug.Test, Temper.Plug.Conn, &Temper.Orders.audit_order/2) ===
             late_audit(Plug.Test, Plug.Conn, &reference_audit/2)
  end
end
