Code.require_file("order_form_inputs.exs", __DIR__)

defmodule Consumer.OrderFormTest do
  use ExUnit.Case, async: true

  defp run({client, api, orders}, query, body, path, existing, media) do
    request = client.conn(:post, "/notes?" <> query, body)

    input =
      Enum.reduce(Consumer.OrderFormInputs.headers(media), request, fn {key, value}, conn ->
        api.put_req_header(conn, key, value)
      end)

    ref = make_ref()

    conn =
      api.register_before_send(
        %{input | path_params: path, params: existing || input.params},
        fn c ->
          send(self(), {ref, c.status, c.params})
          c
        end
      )

    try do
      orders.preview_note(conn)
    rescue
      error ->
        refute_received {^ref, _, _}
        assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(conn) end
        type = Module.split(error.__struct__) |> List.last()
        {:error, type, Map.fetch!(error, :plug_status), Exception.message(error)}
    else
      sent ->
        assert_received {^ref, status, params}
        refute_received {^ref, _, _}
        assert {status, params} === {sent.status, sent.params}
        assert sent.path_params === path
        {client.sent_resp(sent), sent.halted, params, sent.body_params, sent.query_params}
    end
  end

  defp compare(
         query,
         body,
         path \\ %{"id" => "42"},
         existing \\ nil,
         media \\ "application/x-www-form-urlencoded"
       ) do
    actual =
      run({Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}, query, body, path, existing, media)

    assert actual ===
             run(
               {Plug.Test, Plug.Conn, Consumer.OrderReference},
               query,
               body,
               path,
               existing,
               media
             )

    actual
  end

  test "form preview decodes and validates merged values before sending exactly once" do
    for {media, query, body, status, message} <- Consumer.OrderFormInputs.cases() do
      result = compare(query, body, %{"id" => "42"}, nil, media)

      case message do
        "unsupported media type" ->
          assert {:error, "UnsupportedMediaTypeError", 415, _} = result

        "invalid form" ->
          assert {:error, "BadEncodingError", 400, _} = result

        msg when msg in ["invalid query", "query too long"] ->
          assert {:error, "InvalidQueryError", ^status, _} = result

        _ ->
          assert {{^status, _, ^message}, halted, %{"id" => "42"}, _, _} = result
          assert halted == (status != 200)
      end
    end
  end

  test "path overrides body, body overrides existing params, existing params override query" do
    assert {{200, _, "42: body"}, false, %{"source" => "existing"}, %{"id" => "b"},
            %{"id" => "q"}} =
             compare("id=q&source=q&note=q", "id=b&note=body", %{"id" => "42"}, %{
               "note" => "old",
               "source" => "existing"
             })

    assert {{200, _, "b: hi"}, false, _, _, _} = compare("id=q", "id=b&note=hi", %{})
    assert {{200, _, "q: hi"}, false, _, _, _} = compare("id=q", "note=hi", %{})
    assert {{400, _, "missing order"}, true, _, _, _} = compare("", "note=hi", %{})
  end

  test "test adapter rejects a 65-byte form before sending" do
    assert {:error, "RequestTooLargeError", 413, _} =
             compare("", "note=" <> String.duplicate("n", 60))
  end
end
