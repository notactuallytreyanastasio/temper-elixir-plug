Code.require_file("order_contracts.exs", __DIR__)
Code.require_file("order_delivery_cases.exs", __DIR__)

defmodule Consumer.OrderClientTest do
  use ExUnit.Case, async: true
  alias Consumer.OrderReference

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
      expected = run({Plug.Test, Plug.Conn, Plug, &OrderReference.require_order/1}, method, ids)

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

  defp upstream,
    do:
      {Plug.Test, Plug.Conn, Plug, &OrderReference.require_order/1, &OrderReference.audit_order/2}

  defp generated do
    {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug, &Temper.Orders.require_order/1,
     &Temper.Orders.audit_order/2}
  end

  test "Temper callbacks capture request labels and update pending responses in LIFO order" do
    for method <- [:post, :head], ids <- [[], [""], ["A", "B"], ["A-42"]] do
      label = "audit-#{method}-#{length(ids)}"
      assert audited(generated(), method, ids, label) === audited(upstream(), method, ids, label)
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
             late_audit(Plug.Test, Plug.Conn, &OrderReference.audit_order/2)
  end

  defp failed_audit({client, api, plug, gate, audit}, method, ids, label) do
    trace = make_ref()

    observe = fn phase ->
      fn pending ->
        send(self(), {trace, phase, pending.status})
        pending
      end
    end

    original =
      client.conn(method, "/orders")
      |> api.prepend_req_headers(Enum.map(ids, &{"x-order-id", &1}))
      |> api.register_before_send(observe.(:outer))

    attempt = fn value ->
      pending =
        original
        |> audit.(value)
        |> api.register_before_send(observe.(:inner))

      plug.run(pending, [gate, &api.send_resp(&1, 202, "accepted")])
    end

    error =
      assert_raise Module.concat(original.__struct__, InvalidHeaderError), fn -> attempt.(label) end

    assert_received {^trace, :inner, status}
    refute_received {^trace, _, _}
    unsent = assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(original) end

    # Retry from the same pre-registration snapshot, preserving the adapter reference.
    sent = attempt.("corrected")
    assert_received {^trace, first, ^status}
    assert first == :inner
    assert_received {^trace, :outer, ^status}
    refute_received {^trace, _, _}
    assert {^status, headers, body} = response = client.sent_resp(original)
    assert (for {"x-order-audit", value} <- headers, do: value) == ["corrected"]
    assert api.get_resp_header(original, "x-order-audit") == []
    assert sent.halted == (status != 202)
    if method == :head, do: assert(body == "")
    {status, Exception.message(error), Exception.message(unsent), response}
  end

  test "a failed audit stops delivery and a corrected retry runs the remaining callbacks" do
    for method <- [:post, :head],
        {ids, status} <- [{[], 400}, {["A", "B"], 422}, {["A-42"], 202}],
        label <- ["bad\rvalue", "bad\nvalue"] do
      expected = failed_audit(upstream(), method, ids, label)
      assert {^status, _, _, _} = expected
      assert failed_audit(generated(), method, ids, label) === expected
    end
  end

  defp interleaved({client, api, plug, gate, audit}, first_method, second_method) do
    prepare = fn method, id ->
      client.conn(method, "/orders")
      |> api.put_req_header("x-order-id", id)
      |> audit.("audit-" <> id)
    end

    first = prepare.(first_method, "A")
    second = prepare.(second_method, "B")
    finish = fn conn -> plug.run(conn, [gate, &api.send_resp(&1, 202, "accepted")]) end
    finish.(second)
    assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(first) end
    finish.(first)

    for {conn, id} <- [{first, "A"}, {second, "B"}] do
      {202, headers, _} = response = client.sent_resp(conn)
      assert {"x-order-id", id} in headers
      assert {"x-order-audit", "audit-" <> id} in headers
      response
    end
  end

  test "two pending requests completed in reverse order keep their own callbacks and responses" do
    for {first, second} <- [post: :head, head: :post] do
      assert interleaved(generated(), first, second) === interleaved(upstream(), first, second)
    end
  end
end
