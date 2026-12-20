defmodule Consumer.SearchPipelineTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Conn.Query, Plug.Parsers, Plug.Exception}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Conn.Query, Temper.Plug.Parsers,
              Temper.Plug.Exception}
  @form "application/x-www-form-urlencoded"
  @json "application/json"
  @save "/searches?sort=recent&page=1"

  defp request({test, api, query, parsers, exception}, {method, url, media, body, limit}) do
    input = test.conn(method, url, body)
    input = if media, do: api.put_req_header(input, "content-type", media), else: input

    response =
      try do
        case method do
          :post ->
            config = parsers.init(parsers: [:urlencoded, :json], json_decoder: JSON)
            parsed = parsers.call(input, config)
            location = "/search?" <> query.encode(parsed.params)
            parsed |> api.put_resp_header("location", location) |> api.send_resp(303, "")

          :get ->
            fetched = api.fetch_query_params(input, length: limit)

            fetched
            |> api.put_resp_content_type(@json)
            |> api.send_resp(200, JSON.encode!(fetched.params))
        end
      rescue
        error ->
          status = exception.status(error)
          api.send_resp(input, status, "invalid search")
      end

    test.sent_resp(response)
  end

  defp compare(opts) do
    expected = request(@reference, opts)
    actual = request(@generated, opts)
    assert actual === expected
    actual
  end

  defp results(location, limit) do
    assert {200, headers, bytes} = compare({:get, location, nil, nil, limit})
    assert {"content-type", "application/json; charset=utf-8"} in headers
    JSON.decode!(bytes)
  end

  test "URL-encoded and JSON submissions produce the same bookmark and search results" do
    many = Map.new(1..40, fn n -> {"facet#{n}", Integer.to_string(n)} end)

    for {form, data} <- [
          {"q=tea+%26+coffee%3D%2B", %{"q" => "tea & coffee=+"}},
          {"q=first&q=last&sort=name&page=2", %{"q" => "last", "sort" => "name", "page" => "2"}},
          {"filter[tags][]=a&filter[tags][]=b&filter[tags][]=a",
           %{"filter" => %{"tags" => ["a", "b", "a"]}}},
          {"filter[price][min]=1&filter[price][max]=9",
           %{"filter" => %{"price" => %{"min" => "1", "max" => "9"}}}},
          {"a%5Bb%5D%5B%5D=%E6%9D%B1%E4%BA%AC", %{"a" => %{"b" => ["東京"]}}},
          {"π[🐙][size]=L&π[🐙][color]=red",
           %{"π" => %{"🐙" => %{"size" => "L", "color" => "red"}}}},
          {"&&flag&&q=&list[]=&", %{"flag" => "", "q" => "", "list" => [""]}},
          {"a[b]tail=test&%5Broot%5D=v", %{"a[b]tail" => "test", "[root]" => "v"}},
          {"sort=asc&sort=desc&path=a%2Fb%3Fid%3D1", %{"sort" => "desc", "path" => "a/b?id=1"}},
          {URI.encode_query(many), many}
        ] do
      bookmarks =
        for {media, body} <- [{@form, form}, {@json, JSON.encode!(data)}] do
          assert {303, fields, ""} = compare({:post, @save, media, body, nil})
          assert {"location", "/search?" <> raw = url} = List.keyfind(fields, "location", 0)

          assert results(url, byte_size(raw)) ===
                   Map.merge(%{"sort" => "recent", "page" => "1"}, data)

          url
        end

      assert [url, url] = bookmarks
    end
  end

  test "invalid submissions and invalid or oversized query strings never redirect" do
    for {opts, expected} <- [
          {{:post, @save, @form, "q=%FF", nil}, 400},
          {{:post, @save, @json, "{", nil}, 400},
          {{:post, @save, "text/plain", "q=1", nil}, 415},
          {{:get, "/search?q=%FF", nil, nil, 5}, 400},
          {{:get, "/search?q=%FF", nil, nil, 4}, 414},
          {{:get, "/search?q=%CF%80", nil, nil, 7}, 414}
        ] do
      assert {^expected, headers, "invalid search"} = compare(opts)
      refute List.keymember?(headers, "location", 0)
    end

    assert results("/search?q=%CF%80", 8) == %{"q" => "π"}
    assert results("/search", 0) == %{}
  end
end
