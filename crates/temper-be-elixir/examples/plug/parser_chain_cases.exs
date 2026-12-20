defmodule Consumer.ParserChainTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Parsers, Plug.Exception}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Parsers, Temper.Plug.Exception}
  @media "Application/X-Job; version=2"
  @bytes <<0, 255, "payload">>

  defmodule Stage do
    def init(opts) do
      {api, opts} = Keyword.pop!(opts, :api)
      send(self(), {:stage, {:init, opts}})
      if opts[:step] == :broken, do: raise(ArgumentError, "failed to configure")
      {api, opts[:step], opts[:length]}
    end

    def parse(conn, type, subtype, params, {api, step, length}) do
      send(
        self(),
        {:stage, {:parse, step, type, subtype, params, conn.assigns, conn.query_params}}
      )

      case step do
        :prefix ->
          {:more, bytes, next} = api.read_body(conn, length: length)
          next = next |> api.assign(:prefix, bytes) |> api.put_resp_header("x-prefix", "read")
          {:next, next}

        :accept ->
          {:ok, tail, next} = api.read_body(conn, length: length)

          {:ok, %{"id" => "body", "source" => "body", "data" => conn.assigns.prefix <> tail},
           next}

        :reject ->
          {:error, :too_large, conn}

        :raise ->
          raise ArgumentError, "invalid job"

        :throw ->
          throw(:cancelled)

        :invalid ->
          :unexpected

        :next ->
          {:next, api.assign(conn, :continued, true)}

        :last ->
          {:next, api.put_resp_header(conn, "x-last", "reached")}
      end
    end
  end

  defp events(acc \\ []) do
    receive do
      {:stage, event} -> events([event | acc])
    after
      0 -> Enum.reverse(acc)
    end
  end

  defp configure(parsers, api, action, pass) do
    parsers.init(
      parsers: [{Stage, step: :prefix, length: 2}, {Stage, step: action}, Stage],
      api: api,
      step: :last,
      length: 64,
      validate_utf8: true,
      pass: pass,
      query_string_length: 128
    )
  end

  defp run({test, api, parsers, exception}, action, pass, media, opts \\ []) do
    config = configure(parsers, api, action, pass)
    init = events()
    method = Keyword.get(opts, :method, :post)
    query = Keyword.get(opts, :query, "id=query&source=query")
    input = test.conn(method, "/jobs?" <> query, @bytes)
    input = if media, do: api.put_req_header(input, "content-type", media), else: input
    input = %{input | path_params: %{"id" => "route"}, params: %{"source" => "prior"}}
    input = if opts[:preset], do: %{input | body_params: %{"source" => "preset"}}, else: input

    result =
      try do
        parsed = parsers.call(input, config)
        {:ok, rest, next} = api.read_body(parsed, [])
        body = if is_struct(parsed.body_params), do: :unfetched, else: parsed.body_params
        sent = api.send_resp(next, 200, rest)
        {:ok, body, parsed.params, parsed.assigns, test.sent_resp(sent)}
      rescue
        error ->
          {:error, exception.status(error), Module.split(error.__struct__) |> List.last(),
           Exception.message(error)}
      catch
        :throw, reason -> {:throw, reason}
      end

    if elem(result, 0) != :ok do
      assert_raise RuntimeError, ~r/no sent response/, fn -> test.sent_resp(input) end
    end

    {init, events(), result}
  end

  test "parser options, partial reads and early termination match Plug" do
    for media <- [@media, "malformed"],
        action <- [:accept, :reject, :raise, :throw, :invalid, :next],
        pass <- [[], ["*/*"]] do
      {init, calls, result} = expected = run(@reference, action, pass, media)
      assert run(@generated, action, pass, media) === expected

      assert Enum.map(init, fn {:init, opts} -> {opts[:step], opts[:length]} end) ==
               [{:prefix, 2}, {action, 64}, {:last, 64}]

      steps = Enum.map(calls, &elem(&1, 1))
      assert steps == if(action == :next, do: [:prefix, :next, :last], else: [:prefix, action])

      assert {:parse, ^action, _, _, _, %{prefix: <<0, 255>>}, %{"id" => "query"}} =
               Enum.at(calls, 1)

      case action do
        :accept ->
          assert {:ok, %{"data" => @bytes}, %{"id" => "route", "source" => "body"}, _,
                  {200, headers, ""}} = result

          assert {"x-prefix", "read"} in headers

        :next when pass != [] ->
          assert {:ok, :unfetched, %{"source" => "prior"}, %{continued: true},
                  {200, headers, "payload"}} = result

          assert {"x-last", "reached"} in headers

        :next ->
          assert {:error, 415, "UnsupportedMediaTypeError", _} = result

        :reject ->
          assert {:error, 413, "RequestTooLargeError", _} = result

        :raise ->
          assert {:error, 500, "ArgumentError", "invalid job"} = result

        :throw ->
          assert result == {:throw, :cancelled}

        :invalid ->
          assert {:error, 500, "CaseClauseError", _} = result
      end
    end
  end

  test "missing media, pre-parsed bodies and other methods bypass all stages" do
    for method <- [:post, :put, :get, :options],
        media <- [nil, @media],
        preset <- [true, false],
        preset or is_nil(media) or method in [:get, :options] do
      {_, [], result} =
        expected = run(@reference, :raise, [], media, method: method, preset: preset)

      assert run(@generated, :raise, [], media, method: method, preset: preset) === expected
      assert {:ok, _, %{"id" => "route"}, %{}, {200, _, @bytes}} = result
    end
  end

  test "failed parser initialization skips later stages" do
    for {_, api, parsers, _} <- [@reference, @generated] do
      assert_raise ArgumentError, "failed to configure", fn ->
        configure(parsers, api, :broken, [])
      end

      assert [{:init, first}, {:init, second}] = events()
      assert {first[:step], second[:step]} == {:prefix, :broken}
    end
  end

  test "query validation precedes body callbacks even when the body would be skipped" do
    for {query, status} <- [
          {"q=" <> String.duplicate("a", 126), 200},
          {"q=" <> String.duplicate("a", 127), 414},
          {"q=%FF", 400},
          {"q=%FF" <> String.duplicate("a", 124), 414}
        ],
        opts <- [[], [method: :get], [preset: true]] do
      options = Keyword.put(opts, :query, query)
      {_, calls, result} = expected = run(@reference, :accept, [], @media, options)
      assert run(@generated, :accept, [], @media, options) === expected

      if status == 200 do
        assert {:ok, _, _, _, {200, _, _}} = result
        assert length(calls) == if(opts == [], do: 2, else: 0)
      else
        assert calls == []
        assert {:error, ^status, "InvalidQueryError", _} = result
      end
    end
  end

  test "media pass rules apply only after every parser declines" do
    for {pass, allowed} <- [
          {["application/x-job"], true},
          {["text/plain", "application/*"], true},
          {["text/*"], false},
          {["*/*", "text/plain"], false},
          {["Application/X-Job"], false}
        ],
        method <- [:patch, :delete] do
      {_, calls, result} = expected = run(@reference, :next, pass, @media, method: method)
      assert run(@generated, :next, pass, @media, method: method) === expected
      assert length(calls) == 3

      for event <- calls do
        assert {:parse, _, "application", "x-job", %{"version" => "2"}, _, _} = event
      end

      if allowed do
        assert {:ok, :unfetched, _, _, {200, _, "payload"}} = result
      else
        assert {:error, 415, "UnsupportedMediaTypeError", _} = result
      end
    end
  end
end

defmodule Consumer.ReadTransport do
  def read_req_body({adapter, payload, reason, remaining}, opts) do
    if remaining == 0 do
      send(self(), {:read_trace, {:failure, reason, payload.req_body, opts[:read_timeout]}})
      {:error, reason}
    else
      {:more, data, next} = adapter.read_req_body(payload, Keyword.put(opts, :length, 2))
      send(self(), {:read_trace, {:prefix, data}})
      {:more, data, {adapter, next, reason, remaining - 1}}
    end
  end
end

defmodule Consumer.PartialReader do
  def read(conn, opts, api, reason, remaining) do
    {adapter, payload} = conn.adapter
    wrapped = {Consumer.ReadTransport, {adapter, payload, reason, remaining}}
    drain(%{conn | adapter: wrapped}, opts, api)
  end

  defp drain(conn, opts, api) do
    case api.read_body(conn, opts) do
      {:more, _, next} -> drain(next, opts, api)
      {:error, _} = error -> error
    end
  end

  def decode!(data) do
    send(self(), {:read_trace, {:unexpected_decode, data}})
    JSON.decode!(data)
  end
end

for {name, handler, parsers} <- [
      {Consumer.ReferenceRead, Plug.ErrorHandler, Plug.Parsers},
      {Consumer.GeneratedRead, Temper.Plug.ErrorHandler, Temper.Plug.Parsers}
    ] do
  pipeline =
    quote do
      use unquote(handler)
      def call(conn, opts), do: unquote(parsers).call(conn, unquote(parsers).init(opts))
    end

  Module.create(name, pipeline, Macro.Env.location(__ENV__))
end

defmodule Consumer.PartialReadTest do
  use ExUnit.Case, async: true

  defp trace do
    receive do
      {:read_trace, item} -> [item | trace()]
      {:plug_conn, :sent} -> [:sent | trace()]
    after
      0 -> []
    end
  end

  defp request(test, api, pipeline, type, reason, count) do
    input =
      test.conn(:post, "/save?source=query", <<0, 255, 13, 10, "unread">>)
      |> api.put_req_header("content-type", type)
      |> api.register_before_send(fn current ->
        send(self(), {:read_trace, {:sending, current.status, is_struct(current.body_params)}})
        api.put_resp_header(current, "x-recovered", "true")
      end)

    opts = [
      parsers: [:urlencoded, :json],
      json_decoder: Consumer.PartialReader,
      read_timeout: 4321,
      body_reader: {Consumer.PartialReader, :read, [api, reason, count]}
    ]

    error =
      try do
        pipeline.call(input, opts)
        :returned
      rescue
        e -> {List.last(Module.split(e.__struct__)), Exception.message(e)}
      end

    {error, test.sent_resp(input), trace()}
  end

  test "form and JSON reader failures preserve the unread suffix and deliver one error" do
    for type <- [
          "application/json",
          "application/problem+json",
          "application/x-www-form-urlencoded"
        ],
        reason <- [:timeout, :closed, :econnreset, "timeout", {:timeout, 1}],
        count <- 0..2 do
      reference = request(Plug.Test, Plug.Conn, Consumer.ReferenceRead, type, reason, count)

      actual =
        request(Temper.Plug.Test, Temper.Plug.Conn, Consumer.GeneratedRead, type, reason, count)

      assert actual === reference

      {name, status} =
        if reason == :timeout, do: {"TimeoutError", 408}, else: {"BadRequestError", 400}

      {{^name, _}, {^status, headers, "Something went wrong"}, events} = actual
      assert {"x-recovered", "true"} in headers
      prefixes = Enum.take([{:prefix, <<0, 255>>}, {:prefix, <<13, 10>>}], count)
      suffix = Enum.at([<<0, 255, 13, 10, "unread">>, <<13, 10, "unread">>, "unread"], count)

      assert events ==
               prefixes ++ [{:failure, reason, suffix, 4321}, {:sending, status, true}, :sent]
    end
  end
end
