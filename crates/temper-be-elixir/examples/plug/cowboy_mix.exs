# The adapter must declare Plug itself, even though the root overrides its source.
adapter = Enum.find(Mix.Dep.cached(), &(&1.app == :plug_cowboy))
%{requirement: "~> 1.14"} = Enum.find(adapter.deps, &(&1.app == :plug))
true = :plug in Application.spec(:plug_cowboy, :applications)
true = :plug_cowboy in Enum.map(Application.started_applications(), &elem(&1, 0))
paths = Mix.Project.deps_paths()
true = paths.plug == System.fetch_env!("TEMPER_MIDDLEWARE")
true = paths.plug_cowboy == Path.expand("plug_cowboy")

for {app, module} <- [
      plug: Plug,
      plug: Plug.Conn,
      plug: Temper.Middleware,
      plug_cowboy: Plug.Cowboy,
      transport: EchoRouter
    ] do
  expected =
    Path.join([Mix.Project.build_path(), "lib", Atom.to_string(app), "ebin", "#{module}.beam"])

  ^expected = List.to_string(:code.which(module))
  {:ok, ^app} = :application.get_application(module)
end

Code.require_file("cowboy_http.exs", __DIR__)
Code.require_file("static_range_cases.exs", __DIR__)

if System.get_env("TEMPER_NET_CLIENT") do
  Code.require_file("order_contracts.exs", __DIR__)
  Code.require_file("order_delivery_cases.exs", __DIR__)

  defmodule PackagedOrdersTest do
    use ExUnit.Case

    test "canonical query parsing preserves decoded text and failures" do
      for {query, status, body} <- Consumer.OrderSearchInputs.cases() do
        conn = Plug.Test.conn(:get, "/search?" <> query)

        case body do
          failure when failure in ["invalid query", "query too long"] ->
            error = assert_raise Plug.Conn.InvalidQueryError, fn -> Temper.Orders.search_orders(conn) end
            assert error.plug_status == status
            expected =
              case failure do
                "invalid query" -> "invalid UTF-8 on urlencoded params, got byte 255"
                "query too long" -> "maximum query string length is 64, got a query with 65 bytes"
              end
            assert Exception.message(error) == expected
            assert_raise RuntimeError, ~r/no sent response/, fn -> Plug.Test.sent_resp(conn) end

          _ ->
            sent = Temper.Orders.search_orders(conn)
            assert {^status, _, ^body} = Plug.Test.sent_resp(sent)
            assert sent.halted == (status != 200)
        end
      end
    end

    test "canonical uploads preserve binary responses and filename headers" do
      for {media, data, status, body, name, _} <- Consumer.OrderAttachments.cases() do
        conn =
          Plug.Test.conn(:post, "/attachment?file=query", data)
          |> Plug.Conn.put_req_header("content-type", media)

        try do
          sent = Temper.Orders.attachment(conn)
          assert {^status, _, ^body} = Plug.Test.sent_resp(sent)
          expected = if name, do: [Base.url_encode64(name, padding: false)], else: []
          assert Plug.Conn.get_resp_header(sent, "x-upload-name") == expected
        rescue
          error in [Plug.Parsers.BadEncodingError, Plug.Parsers.RequestTooLargeError] ->
            assert status in [400, 413]
            assert error.plug_status == status
        end
      end
    end
  end
end
