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
  def once(conn, opts, api) do
    {:more, prefix, next} = reply = api.read_body(conn, opts)
    {_, payload} = next.adapter
    send(self(), {:read_trace, {:more, prefix, payload.req_body, opts[:read_timeout]}})
    reply
  end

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

  @body <<0, 255, 13, 10, "unread">>
  @types ["application/json", "application/problem+json", "application/x-www-form-urlencoded"]

  @implementations [
    {Plug.Test, Plug.Conn, Plug.Parsers},
    {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Parsers}
  ]

  defp request(test, api, pipeline, type, reader_opts) do
    input =
      test.conn(:post, "/save?source=query", @body)
      |> api.put_req_header("content-type", type)
      |> api.register_before_send(fn current ->
        send(self(), {:read_trace, {:sending, current.status, is_struct(current.body_params)}})
        api.put_resp_header(current, "x-recovered", "true")
      end)

    opts =
      [
        parsers: [:urlencoded, :json],
        json_decoder: Consumer.PartialReader,
        read_timeout: 4321
      ] ++ reader_opts

    error =
      try do
        pipeline.call(input, opts)
        :returned
      rescue
        e -> {List.last(Module.split(e.__struct__)), Exception.message(e)}
      end

    {error, test.sent_resp(input), trace()}
  end

  defp compare_request(type, options) do
    reference = request(Plug.Test, Plug.Conn, Consumer.ReferenceRead, type, options.(Plug.Conn))

    actual =
      request(
        Temper.Plug.Test,
        Temper.Plug.Conn,
        Consumer.GeneratedRead,
        type,
        options.(Temper.Plug.Conn)
      )

    assert actual === reference
    actual
  end

  test "form and JSON reader failures preserve the unread suffix and deliver one error" do
    for type <- @types,
        reason <- [:timeout, :closed, :econnreset, "timeout", {:timeout, 1}],
        count <- 0..2 do
      options = fn api -> [body_reader: {Consumer.PartialReader, :read, [api, reason, count]}] end
      actual = compare_request(type, options)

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

  test "a reader returning more triggers one 413 without decoding or retrying" do
    for type <- @types, limit <- 0..(byte_size(@body) - 1) do
      options = fn api -> [length: limit, body_reader: {Consumer.PartialReader, :once, [api]}] end
      actual = compare_request(type, options)
      {{"RequestTooLargeError", _}, {413, headers, "Something went wrong"}, events} = actual
      assert {"x-recovered", "true"} in headers
      <<prefix::binary-size(limit), suffix::binary>> = @body
      assert events == [{:more, prefix, suffix, 4321}, {:sending, 413, true}, :sent]
    end
  end

  test "the direct parser reply lets the caller resume at the first unread byte" do
    for type <- @types, limit <- 0..(byte_size(@body) - 1) do
      [media, subtype] = String.split(type, "/")
      parser = if subtype == "x-www-form-urlencoded", do: "URLENCODED", else: "JSON"
      <<_::binary-size(limit), suffix::binary>> = @body

      for {client, api, namespace} <- @implementations do
        input = client.conn(:post, "/save", @body)
        module = Module.concat(namespace, parser)
        opts = module.init(length: limit, json_decoder: Consumer.PartialReader)
        assert {:error, :too_large, next} = module.parse(input, media, subtype, %{}, opts)
        assert {:ok, ^suffix, done} = api.read_body(next)
        assert {:ok, "", _} = api.read_body(done)
        assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(input) end
        assert trace() == []
      end
    end
  end

  test "a new parse on the returned connection decodes only the remaining bytes" do
    for type <- @types, prefix <- [<<0>>, <<255>>, <<255, 13, 10>>] do
      [media, subtype] = String.split(type, "/")
      form = subtype == "x-www-form-urlencoded"
      suffix = if form, do: "name=tea", else: ~s({"name":"tea"})

      for {client, api, namespace} <- @implementations do
        input = client.conn(:post, "/save", prefix <> suffix)
        module = Module.concat(namespace, if(form, do: "URLENCODED", else: "JSON"))
        short = module.init(length: byte_size(prefix), json_decoder: Consumer.PartialReader)
        exact = module.init(length: byte_size(suffix), json_decoder: JSON)
        assert {:error, :too_large, next} = module.parse(input, media, subtype, %{}, short)
        assert {:ok, %{"name" => "tea"}, done} = module.parse(next, media, subtype, %{}, exact)
        assert {:ok, "", _} = api.read_body(done)
        assert {:ok, original, _} = api.read_body(input)
        assert original == prefix <> suffix
        assert trace() == []
      end
    end
  end
end
