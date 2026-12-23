defmodule Consumer.KeyPolicyTest do
  use ExUnit.Case, async: true

  defp reference(%{method: method} = conn) when method in ["POST", "PATCH"] do
    case Plug.Conn.get_req_header(conn, "idempotency-key") do
      [] -> reject(conn, "missing key")
      [""] -> reject(conn, "empty key")
      [_] -> conn
      _ -> reject(conn, "duplicate key")
    end
  end

  defp reference(conn), do: conn
  defp reject(conn, reason), do: conn |> Plug.Conn.send_resp(400, reason) |> Plug.Conn.halt()

  defp run({client, api, plug, gate}, method, values) do
    trace = make_ref()
    headers = Enum.map(values, &{"idempotency-key", &1})

    request =
      client.conn(method, "/orders")
      |> api.prepend_req_headers(headers)
      |> api.register_before_send(fn pending ->
        send(self(), {trace, pending.status})
        pending
      end)

    save = fn conn ->
      send(self(), {trace, :save})
      api.send_resp(conn, 202, "saved")
    end

    sent = plug.run(request, [gate, save])
    {status, _, _} = response = client.sent_resp(sent)

    for expected <- if(status == 202, do: [:save, status], else: [status]) do
      assert_received {^trace, event}
      assert event == expected
    end

    refute_received {^trace, _}
    {sent.halted, response}
  end

  test "the nested gate rejects missing, empty and repeated keys before saving" do
    for method <- [:post, :patch, :put, :get, :head],
        values <- [[], [""], ["0"], ["a-42"], ["a", "a"], ["a", "b"], ["", "b"]] do
      expected = run({Plug.Test, Plug.Conn, Plug, &reference/1}, method, values)

      actual =
        run(
          {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug, &Temper.Policy.Gate.require_key/1},
          method,
          values
        )

      assert actual === expected
      rejected = method in [:post, :patch] and (length(values) != 1 or values == [""])
      assert {^rejected, {status, _, _}} = actual
      assert status == if(rejected, do: 400, else: 202)
    end
  end

  test "recording sent responses shares validation counts only within a snapshot" do
    gate = {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug, &Temper.Policy.Gate.require_key/1}
    initial = Temper.Policy.temper_main()

    record = fn values, state ->
      result = run(gate, :post, values)
      assert result === run({Plug.Test, Plug.Conn, Plug, &reference/1}, :post, values)
      {_, {status, _, _}} = result
      Temper.Policy.record(state, status)
    end

    assert {1, first} = record.([], initial)
    assert {1, accepted} = record.(["a"], first)
    assert {2, duplicate} = record.(["b", "b"], first)
    assert Temper.Policy.responses(duplicate) == 2
    assert Temper.KeyValidation.rejected(duplicate) == 2
    assert Temper.Policy.responses(accepted) == 2
    assert Temper.KeyValidation.rejected(accepted) == 1
    assert Temper.Policy.responses(first) == 1
    assert Temper.KeyValidation.rejected(initial) == 0
    assert Temper.Policy.temper_main() === initial
  end
end
