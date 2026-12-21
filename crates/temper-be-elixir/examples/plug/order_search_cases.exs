Code.require_file("order_search_inputs.exs", __DIR__)

defmodule Consumer.OrderSearchTest do
  use ExUnit.Case, async: true

  @upstream {Plug.Test, Plug.Conn, Consumer.OrderReference}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}

  defp run({client, api, policy}, method, query, prepare) do
    conn = client.conn(method, "/search?" <> query) |> prepare.(api)
    ref = make_ref()

    pending =
      api.register_before_send(conn, fn c ->
        send(self(), {ref, c.status, c.params, c.query_params})
        c
      end)

    try do
      policy.search_orders(pending)
    rescue
      error ->
        if error.__struct__ != Module.concat(conn.__struct__, InvalidQueryError),
          do: reraise(error, __STACKTRACE__)

        refute_received {^ref, _, _, _}
        assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(conn) end
        {:error, Map.fetch!(error, :plug_status), Exception.message(error)}
    else
      sent ->
        assert_received {^ref, status, params, query_params}
        refute_received {^ref, _, _, _}
        assert {status, params, query_params} == {sent.status, sent.params, sent.query_params}
        {:ok, sent.halted, params, query_params, client.sent_resp(sent)}
    end
  end

  test "search decodes query values and stops malformed requests before sending" do
    for method <- [:get, :head], {query, status, message} <- Consumer.OrderSearchInputs.cases() do
      unchanged = fn c, _ -> c end
      result = run(@generated, method, query, unchanged)
      assert result === run(@upstream, method, query, unchanged)

      case message do
        "invalid query" ->
          assert {:error, 400, "invalid UTF-8" <> _} = result

        "query too long" ->
          assert {:error, 414, "maximum query string length is 64, got a query with 65 bytes"} =
                   result

        _ ->
          assert {:ok, halted, params, params, {^status, _, body}} = result
          assert halted == (status != 200)
          assert body == if(method == :head, do: "", else: message)
      end
    end
  end

  test "the search reads query values while preserving merged parameter precedence" do
    prepare = fn conn, _ -> %{conn | params: %{"q" => "body", "keep" => "yes"}} end
    result = run(@generated, :get, "q=url&page=1", prepare)
    assert result === run(@upstream, :get, "q=url&page=1", prepare)
    assert {:ok, false, params, query, {200, _, "url"}} = result
    assert params == %{"q" => "body", "page" => "1", "keep" => "yes"}
    assert query == %{"q" => "url", "page" => "1"}
  end

  test "a cached query is reused even after the raw input changes" do
    for raw <- ["q=%FF", "q=" <> String.duplicate("x", 63)] do
      prepare = fn conn, api -> %{api.fetch_query_params(conn) | query_string: raw} end
      result = run(@generated, :get, "q=cached", prepare)
      assert result === run(@upstream, :get, "q=cached", prepare)
      assert {:ok, false, %{"q" => "cached"}, _, {200, _, "cached"}} = result
    end
  end
end
