# Use the same endpoint and expectations with upstream and replacement Plug.
unless Code.ensure_loaded?(Consumer.OrderBook), do: Code.require_file("order_book.ex", __DIR__)
Code.require_file("order_book_inputs.exs", __DIR__)

unless Application.spec(:plug, :vsn) == ~c"1.18.1-temper.0" do
  unless Code.ensure_loaded?(Consumer.OrderReference),
    do: Code.require_file("order_reference.ex", __DIR__)

  Code.require_file("reference_offers.exs", __DIR__)
end

defmodule NetOrders do
  @behaviour Plug

  def init(opts), do: opts

  def call(%{path_info: ["book", id]} = conn, opts) do
    %{table: table, orders: orders, matcher: matcher, trace: trace} = opts
    Agent.update(trace, &[{:request, id, conn.method} | &1])

    pending =
      conn
      |> Plug.Conn.register_before_send(fn reply ->
        audit = Plug.Conn.get_resp_header(reply, "x-order-audit")
        effective = Plug.Conn.get_resp_header(reply, "x-effective-method")
        Agent.update(trace, &[{:reply, id, reply.status, audit, effective} | &1])
        reply
      end)
      |> orders.audit_order(id)

    try do
      Consumer.OrderBook.call(pending, table, id, orders, Plug.Conn, matcher)
    rescue
      error in Plug.Conn.InvalidQueryError ->
        case error.plug_status do
          414 -> Plug.Conn.send_resp(pending, 414, "query too long")
          400 -> Plug.Conn.send_resp(pending, 400, "invalid query")
        end

      error in Plug.Parsers.UnsupportedMediaTypeError ->
        Plug.Conn.send_resp(pending, error.plug_status, "unsupported media")

      Plug.Parsers.BadEncodingError ->
        Plug.Conn.send_resp(pending, 400, "invalid form")

      Plug.Parsers.RequestTooLargeError ->
        Plug.Conn.send_resp(pending, 413, "form too large")
    end
  end
end

defmodule NetOrderTest do
  use ExUnit.Case
  alias Temper.Client
  alias Temper.Client.{OrderReply, Submission}

  setup do
    {orders, matcher} =
      if Application.spec(:plug, :vsn) == ~c"1.18.1-temper.0" do
        assert :application.get_application(Temper.Orders) == {:ok, :transport}
        {Temper.Orders, Temper.Middleware}
      else
        {Consumer.OrderReference, Consumer.ReferenceOffers}
      end

    trace = start_supervised!({Agent, fn -> [] end})
    opts = %{table: Consumer.OrderBook.new(), orders: orders, matcher: matcher, trace: trace}
    {:ok, _} = Plug.Cowboy.http(NetOrders, opts, ip: {127, 0, 0, 1}, port: 0, ref: NetOrders)
    on_exit(fn -> Plug.Cowboy.shutdown(NetOrders) end)
    %{base: "http://127.0.0.1:#{:ranch.get_port(NetOrders)}/book/", trace: trace}
  end

  defp poll({promise, state}) do
    assert {{:ok, value}, next} = Client.temper_poll(state, promise)
    assert {{:ok, ^value}, ^next} = Client.temper_poll(next, promise)
    {value, next}
  end

  defp trace(agent), do: Agent.get_and_update(agent, &{Enum.reverse(&1), []})

  defp read_events(id, status) do
    [{:request, id, "GET"}, {:reply, id, status, [id], ["GET"]}]
  end

  test "two generated callers observe committed revisions and rejected writes", %{
    base: base,
    trace: observer
  } do
    # std/net exposes GET and POST. Exercise the other write verbs through
    # Plug.MethodOverride. The raw transport suite covers OPTIONS.
    steps = Consumer.OrderBookInputs.steps() |> Enum.reject(&(elem(&1, 1) == "OPTIONS"))
    missing = %OrderReply{status: 404, body: "missing"}

    Enum.reduce(steps, {{%{}, %{}}, %{}}, fn {caller, method, id, form, status, text},
                                             {clients, visible} ->
      state = elem(clients, caller)
      url = base <> id
      expected = %OrderReply{status: status, body: text}

      if method == "GET" do
        assert {^expected, next} = poll(Client.read_order(state, url))
        assert trace(observer) == read_events(id, status)
        {put_elem(clients, caller, next), visible}
      else
        form = if method == "POST", do: form, else: "_method=#{method}&#{form}"
        verb = Map.get(URI.decode_query(form), "_method", "POST") |> String.upcase()

        committed =
          cond do
            status >= 400 -> Map.get(visible, id, missing)
            verb == "DELETE" -> missing
            true -> %OrderReply{status: 200, body: text}
          end

        assert {%Submission{write: ^expected, read: ^committed}, next} =
                 poll(Client.submit_order(state, url, form))

        headers = if status in [400, 413], do: [], else: [verb]

        assert trace(observer) ==
                 [{:request, id, "POST"}, {:reply, id, status, [id], headers}] ++
                   read_events(id, committed.status)

        {put_elem(clients, caller, next), Map.put(visible, id, committed)}
      end
    end)
  end

  test "query fields cannot supply a note or override the form method", %{
    base: base,
    trace: observer
  } do
    id = "fields"
    url = base <> id <> "?note=query&_method=DELETE"
    missing = %OrderReply{status: 404, body: "missing"}
    created = %OrderReply{status: 200, body: "1: body"}
    edited = %OrderReply{status: 200, body: "2: body\nlast"}

    cases = [
      {"other=value", "POST", 422, "expected note", missing},
      {"note=body", "POST", 201, created.body, created},
      {"note=duplicate", "POST", 409, "already exists", created},
      {"_method=PATCH", "PATCH", 422, "expected note", created},
      {"_method=PUT&note=", "PUT", 422, "expected note", created},
      {"_method=PATCH&note[]=item", "PATCH", 422, "expected note", created},
      {"_method=PUT&note[key]=value", "PUT", 422, "expected note", created},
      {"_method=DELETE&note=%FF", nil, 400, "invalid form", created},
      {"_method=PATCH&note=first&note=last", "PATCH", 200, edited.body, edited},
      {"_method=DELETE&_method=PUT&note=final", "PUT", 200, "3: final",
       %OrderReply{status: 200, body: "3: final"}}
    ]

    Enum.reduce(cases, %{}, fn {form, verb, status, body, read}, state ->
      write = %OrderReply{status: status, body: body}

      assert {%Submission{write: ^write, read: ^read}, next} =
               poll(Client.submit_order(state, url, form))

      assert trace(observer) ==
               [{:request, id, "POST"}, {:reply, id, status, [id], List.wrap(verb)}] ++
                 read_events(id, read.status)

      next
    end)
  end

  test "media type controls whether form edits reach the order", %{base: base, trace: observer} do
    id = "media"
    url = base <> id
    type = "application/x-www-form-urlencoded"
    first = %OrderReply{status: 200, body: "1: tea"}
    last = %OrderReply{status: 200, body: "2: tea\n☕"}

    cases = [
      {type <> "; charset=UTF-8", "note=tea", 201, first.body, ["POST"], first},
      {"text/plain", "_method=DELETE", 415, "unsupported media", [], first},
      {"application/json", "_method=DELETE", 415, "unsupported media", [], first},
      {"multipart/form-data; boundary=x", "_method=DELETE", 415, "unsupported media", [], first},
      {"broken", "_method=DELETE", 415, "unsupported media", [], first},
      {"", "_method=DELETE", 415, "unsupported media", [], first},
      {type <> "; charset=iso-8859-1", "_method=PUT&note=%FF", 400, "invalid form", [], first},
      {"Application/X-Www-Form-Urlencoded; charset=\"utf-8\"", "_method=PATCH&note=%E2%98%95",
       200, last.body, ["PATCH"], last}
    ]

    Enum.reduce(cases, %{}, fn {mime, form, status, body, effective, read}, state ->
      write = %OrderReply{status: status, body: body}

      assert {%Submission{write: ^write, read: ^read}, next} =
               poll(Client.submit_with_type(state, url, form, mime))

      assert trace(observer) ==
               [{:request, id, "POST"}, {:reply, id, status, [id], effective}] ++
                 read_events(id, 200)

      next
    end)
  end

  test "a missing Content-Type leaves a form body unparsed", %{base: base, trace: observer} do
    # std/net emits the header even when its value is empty.
    id = "absent"
    url = base <> id
    %{port: port, path: path} = URI.parse(url)
    {:ok, socket} = :gen_tcp.connect({127, 0, 0, 1}, port, [:binary, active: false], 5000)

    try do
      :ok =
        :gen_tcp.send(socket, [
          "POST ",
          path,
          " HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n",
          "Content-Length: 8\r\n\r\nnote=tea"
        ])

      response =
        Stream.repeatedly(fn -> :gen_tcp.recv(socket, 0, 5000) end)
        |> Enum.reduce_while("", fn
          {:ok, chunk}, acc -> {:cont, acc <> chunk}
          {:error, :closed}, acc -> {:halt, acc}
        end)

      assert ["HTTP/1.1 422 " <> _, "expected note"] = :binary.split(response, "\r\n\r\n")
    after
      :gen_tcp.close(socket)
    end

    assert {%OrderReply{status: 404, body: "missing"}, _} = poll(Client.read_order(%{}, url))

    assert trace(observer) ==
             [{:request, id, "POST"}, {:reply, id, 422, [id], ["POST"]}] ++
               read_events(id, 404)
  end

  # The generated client opens one connection per request with Connection: close.
  # Drain the selected Cowboy reply but close the client socket without delivering it.
  defp relay(client, server, discard) do
    receive do
      {:tcp, ^client, bytes} ->
        :ok = :gen_tcp.send(server, bytes)
        relay(client, server, discard)

      {:tcp, ^server, bytes} ->
        unless discard, do: :ok = :gen_tcp.send(client, bytes)
        relay(client, server, discard)

      {:tcp_closed, ^server} ->
        :gen_tcp.close(client)
    after
      5000 -> flunk("timed out waiting for Cowboy to finish the response")
    end
  end

  defp drop_response(url, drop) do
    host = {127, 0, 0, 1}
    port = URI.parse(url).port

    {:ok, listener} = :gen_tcp.listen(0, [:binary, ip: host, active: true])
    {:ok, proxy_port} = :inet.port(listener)

    proxy =
      Task.async(fn ->
        for index <- 1..drop do
          {:ok, client} = :gen_tcp.accept(listener, 5000)
          {:ok, server} = :gen_tcp.connect(host, port, [:binary, active: true], 5000)
          relay(client, server, index == drop)
        end

        :gen_tcp.close(listener)
      end)

    {URI.to_string(%{URI.parse(url) | port: proxy_port}), proxy}
  end

  test "lost acknowledgement or readback never replays a committed order", %{
    base: base,
    trace: observer
  } do
    for {id, drop} <- [{"lost-write", 1}, {"lost-read", 2}] do
      {url, proxy} = drop_response(base <> id, drop)
      {promise, state} = Client.submit_order(%{}, url, "note=once")
      assert {:broken, next} = Client.temper_poll(state, promise)
      assert :ok = Task.await(proxy, 10000)
      assert {:broken, ^next} = Client.temper_poll(next, promise)

      assert {%OrderReply{status: 200, body: "1: once"}, _} =
               poll(Client.read_order(next, base <> id))

      assert trace(observer) ==
               [{:request, id, "POST"}, {:reply, id, 201, [id], ["POST"]}] ++
                 List.flatten(List.duplicate(read_events(id, 200), drop))
    end
  end

  test "retrying a lost creation conflicts, but retrying an unguarded append repeats it", %{
    base: base,
    trace: observer
  } do
    id = "retry"
    url = base <> id

    cases = [
      {"note=seed", "POST", 201, 409, "already exists", "1: seed"},
      {"_method=PATCH&note=more", "PATCH", 200, 200, "3: seed\nmore\nmore", "3: seed\nmore\nmore"}
    ]

    Enum.reduce(cases, %{}, fn {form, method, original, retry, body, saved}, state ->
      {proxied, proxy} = drop_response(url, 1)
      {promise, pending} = Client.submit_order(state, proxied, form)
      assert {:broken, failed} = Client.temper_poll(pending, promise)
      assert :ok = Task.await(proxy, 10000)
      assert {:broken, ^failed} = Client.temper_poll(failed, promise)
      assert trace(observer) == [{:request, id, "POST"}, {:reply, id, original, [id], [method]}]

      # This is a fresh submission. Only polling the original promise is side-effect free.
      write = %OrderReply{status: retry, body: body}
      read = %OrderReply{status: 200, body: saved}

      assert {%Submission{write: ^write, read: ^read}, next} =
               poll(Client.submit_order(failed, url, form))

      assert trace(observer) ==
               [{:request, id, "POST"}, {:reply, id, retry, [id], [method]}] ++
                 read_events(id, 200)

      next
    end)
  end

  test "retrying with the original If-Match cannot append twice after a lost response", %{
    base: base,
    trace: observer
  } do
    {:ok, _} = Application.ensure_all_started(:inets)
    id = "guarded"
    url = base <> id
    assert {201, fields, "1: seed"} = exchange(url, "POST", "note=seed", [])
    %{seed: tag} = Consumer.OrderBookInputs.remember(%{}, :seed, fields)

    form = "_method=PATCH&note=more"
    headers = [{"if-match", tag}, {"connection", "close"}]
    {proxied, proxy} = drop_response(url, 1)
    assert {:error, :socket_closed_remotely} = request(proxied, "POST", form, headers)
    assert :ok = Task.await(proxy, 10000)
    assert {412, rejected, "stale"} = exchange(url, "POST", form, headers)
    refute List.keymember?(rejected, "etag", 0)
    assert {200, current, "2: seed\nmore"} = exchange(url, "GET", "", [{"if-none-match", tag}])
    Consumer.OrderBookInputs.remember(%{seed: tag}, :edited, current)

    assert trace(observer) ==
             [
               {:request, id, "POST"},
               {:reply, id, 201, [id], ["POST"]},
               {:request, id, "POST"},
               {:reply, id, 200, [id], ["PATCH"]},
               {:request, id, "POST"},
               {:reply, id, 412, [id], ["PATCH"]}
             ] ++ read_events(id, 200)
  end

  test "generated conditional edits survive a lost acknowledgement and a stale retry", %{
    base: base,
    trace: observer
  } do
    id = "generated-guard"
    url = base <> id
    form = "_method=PATCH&note=more"
    assert {%Submission{write: %{status: 201}}, _} = poll(Client.submit_order(%{}, url, "note=seed"))
    {seed, _} = poll(Client.refresh_order(%{}, url, nil))
    assert is_binary(seed.validator)
    assert trace(observer) ==
             [{:request, id, "POST"}, {:reply, id, 201, [id], ["POST"]}] ++
               read_events(id, 200) ++ read_events(id, 200)

    {proxied, proxy} = drop_response(url, 1)
    {promise, pending} = Client.edit_order(%{}, proxied, form, seed.validator)
    assert {:broken, failed} = Client.temper_poll(pending, promise)
    assert :ok = Task.await(proxy, 10000)
    assert {:broken, ^failed} = Client.temper_poll(failed, promise)
    assert trace(observer) == [{:request, id, "POST"}, {:reply, id, 200, [id], ["PATCH"]}]

    assert {%Submission{
              write: %OrderReply{status: 412, body: "stale"},
              read: %OrderReply{status: 200, body: "2: seed\nmore"}
            }, _} = poll(Client.edit_order(failed, url, form, seed.validator))

    {edited, _} = poll(Client.refresh_order(%{}, url, seed))
    assert edited.body == "2: seed\nmore"
    assert is_binary(edited.validator) and edited.validator != seed.validator
    assert trace(observer) ==
             [{:request, id, "POST"}, {:reply, id, 412, [id], ["PATCH"]}] ++
               read_events(id, 200) ++ read_events(id, 200)

    assert {%Submission{
              write: %OrderReply{status: 200, body: "3: seed\nmore\nlast"},
              read: %OrderReply{status: 200, body: "3: seed\nmore\nlast"}
            }, _} = poll(Client.edit_order(%{}, url, "_method=PATCH&note=last", edited.validator))

    assert trace(observer) ==
             [{:request, id, "POST"}, {:reply, id, 200, [id], ["PATCH"]}] ++ read_events(id, 200)
  end

  test "a generated retry cannot delete an identical replacement", %{base: base, trace: observer} do
    id = "generated-delete"
    url = base <> id
    form = "_method=DELETE"
    create = fn ->
      assert {%Submission{write: %{status: 201}, read: %{status: 200, body: "1: tea"}}, _} =
               poll(Client.submit_order(%{}, url, "note=tea"))
    end

    create.()
    {original, _} = poll(Client.refresh_order(%{}, url, nil))
    assert is_binary(original.validator)

    {proxied, proxy} = drop_response(url, 1)
    {promise, pending} = Client.edit_order(%{}, proxied, form, original.validator)
    assert {:broken, failed} = Client.temper_poll(pending, promise)
    assert :ok = Task.await(proxy, 10000)
    assert {:broken, ^failed} = Client.temper_poll(failed, promise)

    missing = %OrderReply{status: 404, body: "missing"}
    assert {%Submission{write: ^missing, read: ^missing}, _} =
             poll(Client.edit_order(failed, url, form, original.validator))

    create.()
    assert {%Submission{
              write: %OrderReply{status: 412, body: "stale"},
              read: %OrderReply{status: 200, body: "1: tea"}
            }, _} = poll(Client.edit_order(%{}, url, form, original.validator))

    {replacement, _} = poll(Client.refresh_order(%{}, url, original))
    assert replacement.status == 200
    assert replacement.body == original.body
    assert is_binary(replacement.validator) and replacement.validator != original.validator
    {hit, _} = poll(Client.refresh_order(%{}, url, replacement))
    assert hit == %{replacement | status: 304}

    post = fn status, method ->
      [{:request, id, "POST"}, {:reply, id, status, [id], [method]}]
    end

    creation = post.(201, "POST") ++ read_events(id, 200)
    assert trace(observer) ==
             creation ++ read_events(id, 200) ++ post.(200, "DELETE") ++
               post.(404, "DELETE") ++ read_events(id, 404) ++ creation ++
               post.(412, "DELETE") ++ read_events(id, 200) ++ read_events(id, 200) ++
               read_events(id, 304)
  end

  test "a lost conditional delete cannot remove an identical replacement", %{
    base: base,
    trace: observer
  } do
    {:ok, _} = Application.ensure_all_started(:inets)
    alias Consumer.OrderBookInputs

    for {id, method, body} <- [
          {"direct", "DELETE", ""},
          {"override", "POST", "_method=DELETE"}
        ] do
      url = base <> id
      assert {201, initial, "1: tea"} = exchange(url, "POST", "note=tea", [])
      %{original: tag} = tags = OrderBookInputs.remember(%{}, :original, initial)
      headers = [{"if-match", tag}, {"connection", "close"}]

      {proxied, proxy} = drop_response(url, 1)
      assert {:error, :socket_closed_remotely} = request(proxied, method, body, headers)
      assert :ok = Task.await(proxy, 10000)
      assert {404, absent, "missing"} = exchange(url, method, body, headers)
      refute List.keymember?(absent, "etag", 0)
      assert {404, _, "missing"} = exchange(url, "GET", "", [])

      # The replacement has the same visible revision and note but a fresh validator.
      assert {201, created, "1: tea"} = exchange(url, "POST", "note=tea", [])
      tags = OrderBookInputs.remember(tags, :replacement, created)
      assert {412, stale, "stale"} = exchange(url, method, body, headers)
      refute List.keymember?(stale, "etag", 0)
      assert {200, current, "1: tea"} = exchange(url, "GET", "", [{"if-none-match", tag}])
      assert ^tags = OrderBookInputs.remember(tags, :replacement, current)

      create = [{:request, id, "POST"}, {:reply, id, 201, [id], ["POST"]}]
      delete = fn status -> [{:request, id, method}, {:reply, id, status, [id], ["DELETE"]}] end

      assert trace(observer) ==
               create ++ delete.(200) ++ delete.(404) ++ read_events(id, 404) ++
                 create ++ delete.(412) ++ read_events(id, 200)
    end
  end

  test "Cowboy accepts a complete 65-byte form and rejects a 65-byte query before mutation", %{
    base: base,
    trace: observer
  } do
    note = String.duplicate("a", 59)
    url = base <> "limit"
    body = "1: " <> note
    original = %OrderReply{status: 200, body: body}

    assert {%Submission{write: %OrderReply{status: 201, body: ^body}, read: ^original}, _} =
             poll(Client.submit_order(%{}, url, "note=" <> note))

    # Cowboy returns a completed read at the read_length threshold.
    replacement = String.duplicate("x", 48)
    form = "_method=PUT&note=" <> replacement
    assert byte_size(form) == 65
    updated = %OrderReply{status: 200, body: "2: " <> replacement}

    assert {%Submission{write: ^updated, read: ^updated}, _} =
             poll(Client.submit_order(%{}, url, form))

    query = "q=" <> String.duplicate("y", 63)
    rejected = %OrderReply{status: 414, body: "query too long"}

    assert {%Submission{write: ^rejected, read: ^rejected}, _} =
             poll(Client.submit_order(%{}, url <> "?" <> query, "_method=DELETE"))

    assert {^updated, _} = poll(Client.read_order(%{}, url))

    assert trace(observer) ==
             [{:request, "limit", "POST"}, {:reply, "limit", 201, ["limit"], ["POST"]}] ++
               read_events("limit", 200) ++
               [{:request, "limit", "POST"}, {:reply, "limit", 200, ["limit"], ["PUT"]}] ++
               read_events("limit", 200) ++
               [
                 {:request, "limit", "POST"},
                 {:reply, "limit", 414, ["limit"], []},
                 {:request, "limit", "GET"},
                 {:reply, "limit", 414, ["limit"], []}
               ] ++
               read_events("limit", 200)
  end

  test "eight clients append once each and observe their own or a later revision",
       %{base: base, trace: observer} do
    url = base <> "race"

    assert {%Submission{write: %OrderReply{status: 201, body: "1: start"}, read: initial}, _} =
             poll(Client.submit_order(%{}, url, "note=start"))

    assert initial == %OrderReply{status: 200, body: "1: start"}

    assert trace(observer) ==
             [{:request, "race", "POST"}, {:reply, "race", 201, ["race"], ["POST"]}] ++
               read_events("race", 200)

    parent = self()

    writers =
      for i <- 1..8 do
        Task.async(fn ->
          send(parent, {:waiting, self()})

          receive do
            :start -> :ok
          end

          note = "line-#{i}"
          {result, _} = poll(Client.submit_order(%{}, url, "_method=PATCH&note=" <> note))
          {note, result}
        end)
      end

    for %{pid: pid} <- writers, do: assert_receive({:waiting, ^pid}, 2000)
    for writer <- writers, do: send(writer.pid, :start)
    results = Task.await_many(writers, 10000)
    assert {%OrderReply{status: 200, body: final}, _} = poll(Client.read_order(%{}, url))
    ["9: start" | notes] = String.split(final, "\n")
    assert Enum.sort(notes) == Enum.map(results, &elem(&1, 0))

    # Derive every valid prefix from the actual commit order.
    revisions =
      for n <- 1..8 do
        "#{n + 1}: start\n" <> Enum.join(Enum.take(notes, n), "\n")
      end

    for {note, result} <- results do
      assert %Submission{write: write, read: read} = result
      index = Enum.find_index(notes, &(&1 == note))
      assert write == %OrderReply{status: 200, body: Enum.at(revisions, index)}
      assert read.status == 200
      assert read.body in Enum.drop(revisions, index)
    end

    assert Enum.frequencies(trace(observer)) == %{
             {:request, "race", "POST"} => 8,
             {:reply, "race", 200, ["race"], ["PATCH"]} => 8,
             {:request, "race", "GET"} => 9,
             {:reply, "race", 200, ["race"], ["GET"]} => 9
           }
  end

  # Keep an independent client for response validators, writes and HEAD.
  # Replay supported conditional reads with the generated client below.
  defp request(url, verb, body, headers) do
    method =
      Map.fetch!(
        %{
          "GET" => :get,
          "HEAD" => :head,
          "OPTIONS" => :options,
          "PUT" => :put,
          "PATCH" => :patch,
          "POST" => :post,
          "DELETE" => :delete
        },
        verb
      )

    fields = for {k, v} <- headers, do: {to_charlist(k), to_charlist(v)}

    request =
      if body == "" do
        {to_charlist(url), fields}
      else
        {to_charlist(url), fields, ~c"application/x-www-form-urlencoded", body}
      end

    :httpc.request(method, request, [timeout: 5000, autoredirect: false], body_format: :binary)
  end

  defp exchange(url, verb, body, headers) do
    assert {:ok, {{_, status, _}, response, text}} = request(url, verb, body, headers)

    {status, for({k, v} <- response, do: {to_string(k), to_string(v)}), text}
  end

  test "a generated caller refreshes a cached order across edits and deletion", %{
    base: base,
    trace: observer
  } do
    id = "refresh"
    url = base <> id

    refresh = fn old, status, body ->
      assert {entry, _} = poll(Client.refresh_order(%{}, url, old))
      assert %Client.CachedOrder{url: ^url, status: ^status, body: ^body} = entry
      assert trace(observer) == read_events(id, status)
      entry
    end

    submit = fn form, method, status, read ->
      assert {%Submission{write: %{status: ^status}, read: %{status: ^read}}, _} =
               poll(Client.submit_order(%{}, url, form))

      assert trace(observer) == [
               {:request, id, "POST"},
               {:reply, id, status, [id], [method]}
               | read_events(id, read)
             ]
    end

    assert refresh.(nil, 404, "missing").validator == nil
    submit.("note=tea", "POST", 201, 200)
    first = refresh.(nil, 200, "1: tea")
    assert is_binary(first.validator)
    hit = refresh.(first, 304, "1: tea")
    assert hit.validator == first.validator

    submit.("_method=PUT&note=ice", "PUT", 200, 200)
    edited = refresh.(hit, 200, "2: ice")
    assert is_binary(edited.validator) and edited.validator != first.validator
    current = refresh.(edited, 304, "2: ice")
    assert current.validator == edited.validator

    submit.("_method=DELETE", "DELETE", 200, 404)
    assert refresh.(current, 404, "missing").validator == nil
  end

  test "conditional reads and edits publish only current validators", %{
    base: base,
    trace: observer
  } do
    {:ok, _} = Application.ensure_all_started(:inets)
    alias Consumer.OrderBookInputs

    for {id, rows} <- [
          {"edit", OrderBookInputs.conditional()},
          {"cache", OrderBookInputs.cache()},
          {"retry", OrderBookInputs.retries()},
          {"precedence", OrderBookInputs.precedence()}
        ] do
      Enum.reduce(rows, %{}, fn {_, method, form, condition, status, message, name}, tags ->
        headers = OrderBookInputs.condition(condition, tags)
        expected = if method == "HEAD", do: "", else: message
        assert {^status, fields, ^expected} = exchange(base <> id, method, form, headers)
        effective = OrderBookInputs.effective_methods(method, form)
        assert {"x-order-audit", id} in fields
        assert (for {"x-effective-method", value} <- fields, do: value) == effective
        assert trace(observer) == [
                 {:request, id, method},
                 {:reply, id, status, [id], effective}
               ]

        if method == "GET" and match?([{"if-none-match", _}], headers) do
          [{"if-none-match", validator}] = headers
          assert {%OrderReply{status: ^status, body: ^expected}, _} =
                   poll(Client.revalidate_order(%{}, base <> id, validator))
          assert trace(observer) == read_events(id, status)
        end

        OrderBookInputs.remember(tags, name, fields)
      end)
    end
  end

  test "eight generated clients see the same winner after racing guarded appends", %{base: base} do
    url = base <> "generated-race"
    assert {%Submission{write: %{status: 201}}, _} = poll(Client.submit_order(%{}, url, "note=seed"))
    {seed, _} = poll(Client.refresh_order(%{}, url, nil))
    assert is_binary(seed.validator)

    edits =
      1..8
      |> Task.async_stream(
        fn i ->
          form = "_method=PATCH&note=edit-#{i}"
          {submission, _} = poll(Client.edit_order(%{}, url, form, seed.validator))
          assert submission.write.body ==
                   if(submission.write.status == 200, do: "2: seed\nedit-#{i}", else: "stale")

          submission
        end,
        max_concurrency: 8,
        timeout: 10000
      )
      |> Enum.map(fn {:ok, result} -> result end)

    assert Enum.frequencies_by(edits, & &1.write.status) == %{200 => 1, 412 => 7}
    winner = Enum.find(edits, &(&1.write.status == 200)).write
    for edit <- edits, do: assert(edit.read == winner)
    {current, _} = poll(Client.refresh_order(%{}, url, seed))
    assert current.status == 200
    assert current.body == winner.body
    assert is_binary(current.validator) and current.validator != seed.validator
  end

  test "only one of eight conditional edits can consume a validator", %{base: base} do
    {:ok, _} = Application.ensure_all_started(:inets)
    url = base <> "exclusive"
    assert {201, fields, "1: seed"} = exchange(url, "POST", "note=seed", [])
    %{seed: tag} = Consumer.OrderBookInputs.remember(%{}, :seed, fields)

    edits =
      1..8
      |> Task.async_stream(
        fn i ->
          note = "edit-#{i}"

          {status, fields, text} =
            exchange(url, "POST", "_method=PATCH&note=" <> note, [{"if-match", tag}])

          assert {"x-effective-method", "PATCH"} in fields
          refute List.keymember?(fields, "etag", 0)
          assert text == if(status == 200, do: "2: seed\n" <> note, else: "stale")
          {status, text}
        end,
        max_concurrency: 8,
        timeout: 10000
      )
      |> Enum.map(fn {:ok, result} -> result end)

    assert Enum.frequencies_by(edits, &elem(&1, 0)) == %{200 => 1, 412 => 7}
    {200, winner} = List.keyfind(edits, 200, 0)
    assert {200, current, ^winner} = exchange(url, "GET", "", [{"if-none-match", tag}])
    Consumer.OrderBookInputs.remember(%{seed: tag}, :edited, current)
  end
end
