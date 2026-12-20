defmodule Consumer.FormPipelineTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Session, Plug.Parsers, Plug.MethodOverride,
              Plug.CSRFProtection, Plug.Exception}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session, Temper.Plug.Parsers,
              Temper.Plug.MethodOverride, Temper.Plug.CSRFProtection, Temper.Plug.Exception}

  defp store(:ets), do: [store: :ets, table: :ets.new(:profiles, [:public, :set])]
  defp store(:signed), do: [store: :cookie, signing_salt: "profile"]
  defp store(:encrypted), do: store(:signed) ++ [encryption_salt: "profile data"]

  defp dispatch(%{method: "GET", request_path: "/edit"} = c, api, csrf) do
    token = csrf.get_csrf_token()

    c
    |> api.put_resp_content_type("text/html")
    |> api.send_resp(200, ~s(<input type="hidden" name="_csrf_token" value="#{token}">))
  end

  defp dispatch(%{method: "GET", request_path: "/profile"} = c, api, _) do
    api.send_resp(c, 200, api.get_session(c, :name, "anonymous"))
  end

  defp dispatch(%{request_path: "/profile"} = c, api, _) do
    case {c.method, c.body_params} do
      {"DELETE", _} ->
        redirect(api.delete_session(c, :name), api)

      {method, %{"name" => name}} when method in ["POST", "PATCH"] ->
        if String.trim(name) == "" do
          api.send_resp(c, 422, "name required")
        else
          redirect(api.put_session(c, :name, name), api)
        end
    end
  end

  defp redirect(c, api) do
    c |> api.put_resp_header("location", "/profile") |> api.send_resp(303, "")
  end

  defp exchange(
         {test, api, session, parsers, override, csrf, exception},
         opts,
         previous,
         path,
         fields
       ) do
    url = "https://example.test" <> path

    input =
      if fields do
        test.conn(:post, url, URI.encode_query(fields))
        |> api.put_req_header("content-type", "application/x-www-form-urlencoded")
      else
        test.conn(:get, url)
      end

    input = if previous, do: test.recycle_cookies(input, previous), else: input

    c =
      %{input | secret_key_base: opts.key}
      |> session.call(opts.session)
      |> api.fetch_session()
      |> parsers.call(parsers.init(parsers: [:urlencoded]))
      |> override.call(override.init([]))

    sent =
      try do
        csrf.call(c, csrf.init([]))
      rescue
        e ->
          assert e.__struct__ == Module.concat(csrf, InvalidCSRFTokenError)
          api.send_resp(c, exception.status(e), "form expired")
      else
        checked -> dispatch(checked, api, csrf)
      end

    {status, headers, body} = test.sent_resp(sent)

    headers =
      Enum.map(headers, fn
        {"set-cookie", "profile=" <> value} ->
          [payload, attrs] = String.split(value, ";", parts: 2)
          refute payload == ""
          assert attrs =~ "secure"
          {"set-cookie", "profile=<opaque>;" <> attrs}

        pair ->
          pair
      end)

    {sent, {c.method, status, headers, body}}
  end

  defp workflow(modules, kind) do
    {_, _, session, _, _, _, _} = modules

    opts = %{
      key: :crypto.strong_rand_bytes(64),
      session: session.init(store(kind) ++ [key: "profile", same_site: "Lax"])
    }

    name = "Zoë + 李 & Co."

    steps = [
      :form,
      {:submit, "POST", %{"name" => name}, 303, ""},
      {:follow, name},
      :missing_token,
      {:read, name},
      :form,
      {:submit, "PATCH", %{"name" => "  "}, 422, "name required"},
      {:read, name},
      {:submit, "PATCH", %{"name" => "π"}, 303, ""},
      {:follow, "π"},
      :form,
      {:submit, "DELETE", %{}, 303, ""},
      {:follow, "anonymous"}
    ]

    {trace, _} =
      Enum.map_reduce(steps, {nil, nil, nil}, fn step, {previous, token, location} ->
        {method, path, fields, status, expected} =
          case step do
            :form ->
              {"GET", "/edit", nil, 200, :form}

            {:follow, value} ->
              {"GET", location, nil, 200, value}

            {:read, value} ->
              {"GET", "/profile", nil, 200, value}

            :missing_token ->
              {"POST", "/profile", %{"name" => "uncommitted"}, 403, "form expired"}

            {:submit, verb, data, code, value} ->
              data = if verb == "POST", do: data, else: Map.put(data, "_method", verb)
              {verb, "/profile", Map.put(data, "_csrf_token", token), code, value}
          end

        # Only the client's cookies and form fields survive between request processes.
        {sent, {^method, ^status, headers, body}} =
          Task.async(fn -> exchange(modules, opts, previous, path, fields) end) |> Task.await()

        token =
          if expected == :form do
            [_, value] =
              Regex.run(~r/^<input type="hidden" name="_csrf_token" value="([^"]+)">$/, body)

            value
          else
            assert body == expected
            token
          end

        location = List.keyfind(headers, "location", 0)

        if status == 303,
          do: assert(location == {"location", "/profile"}),
          else: assert(is_nil(location))

        {{method, status, headers, expected}, {sent, token, location && elem(location, 1)}}
      end)

    trace
  end

  for kind <- [:ets, :signed, :encrypted] do
    test "profile form redirects and rejected writes with #{kind} sessions" do
      expected = workflow(@reference, unquote(kind))
      assert workflow(@generated, unquote(kind)) === expected
    end
  end
end
