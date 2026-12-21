Code.require_file("order_form_inputs.exs", __DIR__)

defmodule Consumer.OrderFormTest do
  use ExUnit.Case, async: true

  alias Consumer.OrderFormInputs, as: Inputs

  defp run({client, api, orders}, {method, media, query, body}, path, existing, stage, read) do
    request = client.conn(method, "/notes?" <> query, body)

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
      Inputs.preview(orders, conn, stage)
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
        {:ok, remaining, _} = api.read_body(sent)

        consumed =
          read == :consumed or
            (read == :auto and method in ~w(POST PUT PATCH DELETE) and media != nil)

        assert remaining == if(consumed, do: "", else: body)
        {client.sent_resp(sent), sent.halted, params, sent.body_params, sent.query_params}
    end
  end

  defp post(query, body, path \\ %{"id" => "42"}, existing \\ nil) do
    compare({"POST", "application/x-www-form-urlencoded", query, body}, path, existing)
  end

  defp compare(request, path, existing, stage \\ nil, read \\ :auto) do
    actual =
      run(
        {Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders},
        request,
        path,
        existing,
        stage,
        read
      )

    assert actual ===
             run(
               {Plug.Test, Plug.Conn, Consumer.OrderReference},
               request,
               path,
               existing,
               stage,
               read
             )

    actual
  end

  test "form preview selects methods, consumes eligible forms and sends exactly once" do
    for {{method, _, _, _} = request, status, message} <- Consumer.OrderFormInputs.cases() do
      result = compare(request, %{"id" => "42"}, nil)

      case message do
        "unsupported media type" ->
          assert {:error, "UnsupportedMediaTypeError", 415, _} = result

        "invalid form" ->
          assert {:error, "BadEncodingError", 400, _} = result

        msg when msg in ["invalid query", "query too long"] ->
          assert {:error, "InvalidQueryError", ^status, _} = result

        _ ->
          expected = if method == "HEAD", do: "", else: message
          assert {{^status, _, ^expected}, halted, %{"id" => "42"}, _, _} = result
          assert halted == (status != 200)
      end
    end
  end

  test "outer parsers and supplied maps preserve precedence and unread bytes" do
    for {stage, media, query, body, status, message, read} <- Inputs.cached_cases() do
      result = compare({"POST", media, query, body}, %{"id" => "42"}, nil, stage, read)

      case read do
        :error ->
          type = if message == "invalid form", do: "BadEncodingError", else: "InvalidQueryError"
          assert {:error, ^type, ^status, _} = result

        _ ->
          assert {{^status, _, ^message}, halted, %{"id" => "42"}, _, _} = result
          assert halted == (status != 200)
      end
    end
  end

  test "path overrides body, body overrides existing params, existing params override query" do
    assert {{200, _, "42: body"}, false, %{"source" => "existing"}, %{"id" => "b"},
            %{"id" => "q"}} =
             post("id=q&source=q&note=q", "id=b&note=body", %{"id" => "42"}, %{
               "note" => "old",
               "source" => "existing"
             })

    assert {{200, _, "b: hi"}, false, _, _, _} = post("id=q", "id=b&note=hi", %{})
    assert {{200, _, "q: hi"}, false, _, _, _} = post("id=q", "note=hi", %{})
    assert {{400, _, "missing order"}, true, _, _, _} = post("", "note=hi", %{})
  end

  test "test adapter rejects a 65-byte form before sending" do
    assert {:error, "RequestTooLargeError", 413, _} =
             post("", "note=" <> String.duplicate("n", 60))
  end
end
