Code.require_file("order_submission_inputs.exs", __DIR__)

defmodule Consumer.OrderSubmissionTest do
  use ExUnit.Case, async: true
  alias Consumer.OrderSubmissions, as: Inputs

  @upstream {Plug.Test, Plug.Conn, Consumer.OrderReference, Consumer.ReferenceSubmissions}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders, Consumer.GeneratedSubmissions}

  defp run({client, api, orders, router}, {method, media, query, body, verb}) do
    input = client.conn(method, "/submit/test/check/42?" <> query, body)
    conn = if media, do: api.put_req_header(input, "content-type", media), else: input
    ref = make_ref()

    pending =
      api.register_before_send(conn, fn current ->
        send(self(), {ref, current.method, current.status})
        current
      end)

    {status, message} = Inputs.response(verb)

    try do
      orders.prepare_submission(pending)
    rescue
      error ->
        assert is_atom(verb)
        assert Map.fetch!(error, :plug_status) == status
        refute_received {^ref, _, _}
        assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(conn) end
        {List.last(Module.split(error.__struct__)), Exception.message(error)}
    else
      prepared ->
        assert prepared.method == verb
        refute_received {^ref, _, _}
        sent = router.call(prepared, router.init([]))
        assert_received {^ref, ^verb, ^status}
        refute_received {^ref, _, _}
        assert {^status, fields, bytes} = client.sent_resp(sent)
        assert bytes == if(method == "HEAD", do: "", else: message)

        for {key, expected} <- Inputs.headers(verb) do
          assert api.get_resp_header(sent, key) == expected
        end

        {sent.method, sent.path_params, sent.query_params, sent.body_params, sent.params, fields,
         bytes}
    end
  end

  test "dispatch uses the effective method and path ID after form parsing" do
    for row <- Inputs.cases() do
      assert run(@generated, row) === run(@upstream, row)
    end
  end
end
