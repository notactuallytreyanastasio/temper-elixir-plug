defmodule Consumer.RequestPipelineTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Head, Plug.Parsers, Plug.MethodOverride, Plug.Exception}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Head, Temper.Plug.Parsers,
              Temper.Plug.MethodOverride, Temper.Plug.Exception}
  @form "application/x-www-form-urlencoded"
  @multipart "multipart/form-data; boundary=abc"
  @query "?id=query&tag[]=a&tag[]=b&keep=yes"

  defp request({test, conn, head, parsers, override, exception}, method, media, body, opts) do
    input = test.conn(method, "/orders/42" <> @query, body)
    input = if media, do: conn.put_req_header(input, "content-type", media), else: input
    config = parsers.init(opts ++ [parsers: [:urlencoded, :multipart, :json], json_decoder: JSON])

    try do
      parsed =
        %{input | path_params: %{"id" => "42"}}
        |> head.call(head.init([]))
        |> parsers.call(config)
        |> override.call(override.init([]))

      sent =
        parsed
        |> conn.put_resp_content_type("application/json")
        |> conn.put_resp_header("x-method", parsed.method)
        |> conn.send_resp(200, JSON.encode!(parsed.params))

      {status, headers, bytes} = test.sent_resp(sent)
      {:sent, status, headers, bytes, sent.method, sent.query_params, sent.params}
    rescue
      error -> {:error, exception.status(error), Exception.message(error)}
    end
  end

  defp compare(method, media, body, opts \\ []) do
    expected = request(@reference, method, media, body, opts)
    actual = request(@generated, method, media, body, opts)
    assert actual === expected, inspect({method, media, body, opts, expected, actual})
    actual
  end

  test "request methods and media types determine parsing, overrides and HEAD responses" do
    for method <- [:get, :head, :post, :put, :patch, :delete, :options],
        {media, body} <- [
          {nil, "ignored"},
          {@form, "id=form&_method=patch&tag[]=one&tag[]=two"},
          {@form <> "; charset=utf-8", "user[name]=Ana+Mar%C3%ADa&keep="},
          {"application/json", ~s({"id":"json","_method":"DELETE","keep":false})},
          {"application/vnd.orders+json", ~s([1,null,{"a":"π"}])},
          {"application/json", "null"},
          {"application/json", ""},
          {@multipart,
           "--abc\r\nContent-Disposition: form-data; name=_method\r\n\r\nPUT\r\n--abc--\r\n"},
          {"text/plain", "unhandled"},
          {"application/json", "{"},
          {@form, "bad=%FF"},
          {"invalid content type", <<0, 255>>}
        ] do
      result = compare(method, media, body)

      case {method, media, body} do
        {:head, _, _} ->
          assert {:sent, 200, _, "", "GET", _, _} = result

        {verb, _, _} when verb in [:get, :options] ->
          assert {:sent, 200, _, _, _, _, _} = result

        {_, type, _} when type in ["text/plain", "invalid content type"] ->
          assert {:error, 415, _} = result

        {_, _, bad} when bad in ["{", "bad=%FF"] ->
          assert {:error, 400, _} = result

        {:post, @form, _} ->
          assert {:sent, 200, _, _, "PATCH", _, %{"id" => "42", "tag" => ["one", "two"]}} = result

        {:post, @multipart, _} ->
          assert {:sent, 200, _, _, "PUT", _, _} = result

        {:post, "application/json", "{" <> _} ->
          assert {:sent, 200, _, _, "DELETE", _, %{"id" => "42", "keep" => false}} = result

        _ ->
          assert {:sent, 200, _, _, _, _, _} = result
      end
    end
  end

  test "pass rules, body limits and nested JSON affect the response" do
    for pass <- [[], ["text/*"], ["*/*"]] do
      result = compare(:post, "text/csv", "one,two", pass: pass)

      if pass == [],
        do: assert({:error, 415, _} = result),
        else: assert({:sent, 200, _, _, _, _, _} = result)
    end

    for {type, body} <- [{@form, "name=π"}, {"application/json", ~s({"name":"π"})}],
        diff <- [-1, 0, 1] do
      result = compare(:post, type, body, length: byte_size(body) + diff)

      if diff < 0,
        do: assert({:error, 413, _} = result),
        else: assert({:sent, 200, _, _, _, _, _} = result)
    end

    for nest <- [false, true], body <- ["null", "42", "[1,2]", ~s({"id":"body"})] do
      assert {:sent, 200, _, _, _, _, params} =
               compare(:post, "application/json", body, nest_all_json: nest)

      if nest, do: assert(Map.fetch!(params, "_json") === JSON.decode!(body))
    end
  end
end
