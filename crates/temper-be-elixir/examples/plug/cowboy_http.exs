# Keep the real transport in a separate VM from the missing-dependency tests.
# Mix starts Plug before loading this script and sets its own private root.
ExUnit.start()
Code.require_file("catalog_cases.exs", __DIR__)
Code.require_file("static_range_inputs.exs", __DIR__)
Code.require_file("proxy_inputs.exs", __DIR__)
Code.require_file("order_delivery_inputs.exs", __DIR__)
Code.require_file("order_search_inputs.exs", __DIR__)
Code.require_file("order_form_inputs.exs", __DIR__)
Code.require_file("order_submission_inputs.exs", __DIR__)
Code.require_file("order_book_inputs.exs", __DIR__)
Code.require_file("order_attachment_inputs.exs", __DIR__)
unless Code.ensure_loaded?(Consumer.OrderQueue), do: Code.require_file("order_queue.ex", __DIR__)
unless Code.ensure_loaded?(Consumer.OrderBook), do: Code.require_file("order_book.ex", __DIR__)
unless Code.ensure_loaded?(Consumer.Cart), do: Code.require_file("cart.ex", __DIR__)
unless Code.ensure_loaded?(Consumer.Catalog), do: Code.require_file("catalog.ex", __DIR__)

unless Application.spec(:plug) do
  root =
    Path.join(
      System.tmp_dir!(),
      "temper-wire-" <> Base.url_encode64(:crypto.strong_rand_bytes(12))
    )

  File.mkdir!(root)
  System.put_env("PLUG_TMPDIR", root)
  ExUnit.after_suite(fn _ -> File.rm_rf!(root) end)
end

for app <- [:plug, :cowboy, :cowboy_telemetry] do
  {:ok, _} = Application.ensure_all_started(app)
end

unless Application.spec(:plug_cowboy), do: {:ok, _} = Plug.Cowboy.start(:normal, [])

case System.argv() do
  ["replacement"] ->
    Code.require_file("cowboy_replacement.exs", __DIR__)

  ["reference"] ->
    Code.require_file("reference_offers.exs", __DIR__)

    defmodule EchoOffers do
      defdelegate limit_upload(initial, limit, pending, advance, size), to: Consumer.ReferenceOffers
      defdelegate catalog_replace(headers, tag, current, proposed), to: Consumer.ReferenceOffers
      defdelegate catalog_not_modified(headers, tag), to: Consumer.ReferenceOffers
      defdelegate offer_quality(headers, major, minor), to: Consumer.ReferenceOffers
    end

    defmodule EchoRelease do
      @tag ~r/\A([a-z]+)@([0-9]+\.[0-9]+\.[0-9]+)(?:-([a-z]+))?(?:\+([0-9]+))?\z/
      def release_fields(tag) do
        case Regex.run(@tag, tag, capture: :all_but_first) do
          nil -> nil
          parts ->
            for {key, value} <- Enum.zip(~w(service version channel build), parts),
                value != "", do: [key, value]
        end
      end
    end

    defmodule EchoRange do
      def measure(conn, limit, read), do: count(read.(conn), 0, limit, read)

      defp count({:more, length, conn}, size, limit, read),
        do: count(read.(conn), size + length, limit, read)

      defp count({_, length, _} = cursor, size, limit, _) do
        total = size + length
        %{cursor: cursor, size: total, too_large: total > limit}
      end

      def upload_window(header, size) do
        with [_, first, last, total] <-
               Regex.run(~r/\Abytes ([0-9]+)-([0-9]+)\/([0-9]+|\*)\z/, header),
             first = String.to_integer(first),
             last = String.to_integer(last),
             total = if(total != "*", do: String.to_integer(total)),
             true <- size > 0 and last - first + 1 == size and last <= 2_147_483_647,
             true <- is_nil(total) or (total > last and total <= 2_147_483_647) do
          %{first: first, last: last, total: total}
        else
          _ -> nil
        end
      end
    end

    defmodule EchoCalendar do
      def anniversary(start, as_of) do
        with {:ok, first} <- Date.from_iso8601(start),
             {:ok, last} <- Date.from_iso8601(as_of),
             true <- byte_size(start) == 10 and byte_size(as_of) == 10 do
          years = last.year - first.year
          before = {last.month, last.day} < {first.month, first.day}
          %{start: first, as_of: last, weekday: Date.day_of_week(first),
            years: if(before, do: years - 1, else: years)}
        else
          _ -> nil
        end
      end
    end

    defmodule EchoSubscription do
      def decode!(body) do
        # The Temper schema reads the final occurrence of each property.
        # JSON.decode/3 passes object entries to the callback in reverse order.
        finish = fn entries, acc -> {Map.new(Enum.reverse(entries)), acc} end
        {decoded, nil, ""} = JSON.decode(body, nil, object_finish: finish)

        case decoded do
          %{"topics" => topics, "alerts" => alerts, "aliases" => aliases} = params
          when is_list(topics) and is_list(aliases) and (is_boolean(alerts) or is_nil(alerts)) ->
            if Enum.all?(topics, &is_binary/1) and Enum.all?(aliases, &(is_nil(&1) or is_binary(&1))) do
              JSON.encode!(Map.take(params, ["topics", "alerts", "aliases"]))
            end

          _ ->
            nil
        end
      end
    end

    defmodule EchoProfile do
      def edit_status(text, current) do
        case JSON.decode!(text) do
          nil -> 303
          ^current -> 303
          n when is_integer(n) and abs(n) <= 9_223_372_036_854_775_807 -> 409
          _ -> 422
        end
      rescue
        JSON.DecodeError -> 422
      end

      def valid?(text) do
        JSON.decode!(text)
        true
      rescue
        JSON.DecodeError -> false
      end

      def encode(name, token, revision),
        do: JSON.encode!(%{"name" => name, "token" => token, "revision" => revision})
    end

    defmodule EchoStream do
      def relay(conn, read, write) do
        with {:more, _, _} = part <- read.({:ok, conn}),
             {:ok, next} <- write.(part) do
          relay(next, read, write)
        else
          {:ok, _, _} = last -> write.(last)
          {:error, _} = error -> error
        end
      end

      def run(conn, produce, write) do
        Enum.reduce_while(0..2, {:ok, conn}, fn index, acc ->
          case write.(acc, produce.(index)) do
            {:ok, _} = next -> {:cont, next}
            {:error, _} = error -> {:halt, error}
          end
        end)
      end
    end

    Code.require_file("cowboy_router.ex", __DIR__)

  _ ->
    {:ok, _} = Application.ensure_all_started(:temper_middleware)
    Code.require_file("reference_offers.exs", __DIR__)

    defmodule EchoRouter do
      use Temper.Plug.Router, copy_opts_to_assign: :listener
      # Search owns its query limit. A preceding parser would cache the query.
      plug(:search)
      plug(:preview_note)
      plug(:submit)
      plug(:book)
      plug(:attachment)
      plug(:job)
      plug(Temper.Plug.Parsers, parsers: [:urlencoded])
      plug(:match)
      plug(:dispatch)

      defp services("upstream"), do: {Plug, Plug.Conn, Consumer.OrderReference}
      defp services("generated"), do: {Temper.Plug, Temper.Plug.Conn, Temper.Orders}

      defp job(%{path_info: ["jobs", implementation, label], method: method} = conn, _)
           when method in ["GET", "POST"] do
        {_, api, orders} = services(implementation)
        pending = orders.audit_order(conn, label)
        opts = conn.assigns.listener
        key = {implementation, label}

        handle_form(pending, api, fn ->
          if method == "POST" do
            Consumer.OrderQueue.submit(pending, opts[:jobs], key, orders, api, opts[:observer])
          else
            Consumer.OrderQueue.collect(pending, opts[:jobs], key, api)
          end
        end)
      end

      defp job(conn, _), do: conn

      defp attachment(%{path_info: ["attachment", implementation, label]} = conn, _) do
        {_, api, orders} = services(implementation)
        pending = orders.audit_order(conn, label)
        handle_form(pending, api, fn -> orders.attachment(pending) end)
      end

      defp attachment(conn, _), do: conn

      defp book(%{path_info: ["book", implementation, label, id]} = conn, _) do
        {_, api, orders} = services(implementation)
        pending = orders.audit_order(conn, label)
        table = Keyword.fetch!(conn.assigns.listener, :book)
        matcher = if implementation == "upstream", do: Consumer.ReferenceOffers, else: Temper.Middleware
        handle_form(pending, api, fn ->
          Consumer.OrderBook.call(pending, table, id, orders, api, matcher)
        end)
      end

      defp book(conn, _), do: conn

      defp submit(%{path_info: ["submit", implementation, label, _id]} = conn, _) do
        {_, api, orders} = services(implementation)
        pending = orders.audit_order(conn, label)

        router =
          case implementation do
            "upstream" -> Consumer.ReferenceSubmissions
            "generated" -> Consumer.GeneratedSubmissions
          end

        handle_form(pending, api, fn ->
          pending |> orders.prepare_submission() |> router.call(router.init([]))
        end)
      end

      defp submit(conn, _), do: conn

      defp preview_note(%{path_info: ["notes", implementation, label, id]} = conn, _) do
        preview(conn, implementation, label, id, nil)
      end

      defp preview_note(%{path_info: ["notes", implementation, label, id, stage]} = conn, _) do
        preview(conn, implementation, label, id, stage)
      end

      defp preview_note(conn, _), do: conn

      defp preview(conn, implementation, label, id, stage) do
        {_, api, orders} = services(implementation)
        pending = orders.audit_order(%{conn | path_params: %{"id" => id}}, label)

        handle_form(pending, api, fn ->
          observed = if stage, do: observe_body(pending, api), else: pending
          Consumer.OrderFormInputs.preview(orders, observed, stage)
        end)
      end

      defp handle_form(pending, api, run) do
        sent =
          try do
            run.()
          rescue
            error ->
              query_error = Module.concat(pending.__struct__, InvalidQueryError)
              root = pending.__struct__ |> Module.split() |> Enum.drop(-1)
              size_error = Module.concat(root ++ [Parsers, RequestTooLargeError])
              media_error = Module.concat(root ++ [Parsers, UnsupportedMediaTypeError])
              encoding_error = Module.concat(root ++ [Parsers, BadEncodingError])

              case {error.__struct__, Map.get(error, :plug_status)} do
                {^query_error, 400} -> api.send_resp(pending, 400, "invalid query")
                {^query_error, 414} -> api.send_resp(pending, 414, "query too long")
                {^size_error, 413} -> api.send_resp(pending, 413, "form too large")
                {^media_error, 415} -> api.send_resp(pending, 415, "unsupported media type")
                {^encoding_error, 400} -> api.send_resp(pending, 400, "invalid form")
                _ -> reraise(error, __STACKTRACE__)
              end
          end

        api.halt(sent)
      end

      # Only measure bytes after parsing succeeds. The rescue path uses
      # the original connection and must not try to read a failed body again.
      defp observe_body(conn, api) do
        api.register_before_send(conn, fn current ->
          {:ok, remaining, updated} = api.read_body(current)
          api.put_resp_header(updated, "x-unread-bytes", Integer.to_string(byte_size(remaining)))
        end)
      end

      defp search(%{path_info: ["search", implementation, label]} = conn, _) do
        {_, api, orders} = services(implementation)
        pending = orders.audit_order(conn, label)

        sent =
          try do
            orders.search_orders(pending)
          rescue
            error ->
              if error.__struct__ != Module.concat(conn.__struct__, InvalidQueryError),
                do: reraise(error, __STACKTRACE__)

              case Map.fetch!(error, :plug_status) do
                400 -> api.send_resp(pending, 400, "invalid query")
                414 -> api.send_resp(pending, 414, "query too long")
              end
          end

        api.halt(sent)
      end

      defp search(conn, _), do: conn

      post "/echo/:id" do
        Temper.Plug.Conn.send_resp(conn, 201, id <> ":" <> conn.params["message"])
      end

      match "/export/:implementation/:mode/:failure" do
        {plug, api, orders} = services(implementation)
        path = Keyword.fetch!(conn.assigns.listener, :export_path)

        case failure do
          sample when sample in ["source", "pause"] ->
            observer = Keyword.fetch!(conn.assigns.listener, :observer)

            File.open!(path, [:read, :binary], fn file ->
              produce = fn index ->
                if sample == "pause" and index == 1 do
                  send(observer, {:export_paused, self(), file})

                  receive do
                    :resume_export -> :ok
                  after
                    10_000 -> raise "export cancellation timed out"
                  end
                end

                if sample == "pause", do: send(observer, {:export_read, self(), index})
                IO.binread(file, 2)
              end

              conn
              |> orders.audit_order("corrected")
              |> Consumer.OrderDeliveryInputs.stream(orders, api, mode, path, 3, produce)
            end)

          sample when sample in ["empty", "mixed"] ->
            chunks =
              case sample do
                "empty" -> []
                "mixed" -> [[], [<<0>>, [255, 1]], [[], ""], [128 | <<2>>], <<3>>]
              end

            conn
            |> orders.audit_order("corrected")
            |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path, chunks)

          "direct" ->
            conn
            |> orders.audit_order("corrected")
            |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path)

          "swap" ->
            # A callback cannot redirect Cowboy's response to the test adapter.
            client = Module.concat(plug, Test)
            replacement = client.conn(:get, "/other")
            status = if mode == "range", do: 206, else: 201

            conn
            |> orders.audit_order("corrected")
            |> api.register_before_send(&Consumer.OrderDeliveryInputs.swap(&1, replacement, api, status))
            |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path)

          "repair" ->
            conn
            |> orders.audit_order("corrected")
            |> Consumer.OrderDeliveryInputs.repair(api, mode)
            |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path)

          _ ->
            export_retry(conn, api, orders, mode, failure, path)
        end
      end

      # Keep the adapter and original request. Only a failed attempt may
      # take the recovery path, so its marker must appear on the wire.
      defp export_retry(conn, api, orders, mode, failure, path) do
        invalid = Module.concat(conn.__struct__, InvalidHeaderError)
        overflow = Module.concat(conn.__struct__, CookieOverflowError)

        try do
          case failure do
            "header" ->
              conn
              |> orders.audit_order("bad\nvalue")
              |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path)

            reason when reason in ["state", "cookie"] ->
              oversized = api.put_resp_cookie(conn, "overflow", String.duplicate("a", 4097))

              pending =
                if reason == "state",
                  do: api.register_before_send(oversized, &api.resp(&1, 409, "replacement")),
                  else: oversized

              Consumer.OrderDeliveryInputs.deliver(pending, orders, api, mode, path)

            "missing" ->
              conn
              |> orders.audit_order("original")
              |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path <> ".missing")
          end
        rescue
          error ->
            case {failure, error} do
              {"header", %{__struct__: ^invalid}} -> :ok
              {"cookie", %{__struct__: ^overflow}} -> :ok
              {"state", %ArgumentError{message: "cannot send/change response from run_before_send callback"}} -> :ok
              {"missing", %File.Error{reason: :enoent}} -> :ok
              _ -> reraise(error, __STACKTRACE__)
            end

            conn
            |> api.put_resp_header("x-recovered", failure)
            |> orders.audit_order("corrected")
            |> Consumer.OrderDeliveryInputs.deliver(orders, api, mode, path)
        end
      end

      match "/orders/:implementation/:label" do
        {plug, api, orders} = services(implementation)

        finish = fn current ->
          current |> api.put_resp_header("x-finished", "yes") |> api.send_resp(202, "accepted")
        end

        pending = orders.audit_order(conn, label)

        current =
          if label == "held" do
            waiting = api.inform!(pending, 103, [{"x-order-pending", label}])
            {:ok, "ready", next} = api.read_body(waiting)
            next
          else
            pending
          end

        plug.run(current, [&orders.require_order/1, finish])
      end

      match _ do
        Temper.Plug.Conn.send_resp(conn, 404, "missing")
      end
    end
end

defmodule CowboyHTTPTest do
  use ExUnit.Case
  @canonical System.argv() in [["replacement"], ["reference"]]
  @adapters (if @canonical do
               [Plug.Adapters.Cowboy]
             else
               [Temper.Plug.Adapters.Cowboy, Plug.Adapters.Cowboy]
             end)
  @localhost {127, 0, 0, 1}

  if @canonical do
    defmodule InterruptedUpload do
      def read_req_body({:start, reason}, _) do
        {:more, <<255, 0>>, {:partial, reason}}
      end

      def read_req_body({:partial, reason}, _), do: {:error, reason}

      def send_resp({:partial, reason}, status, _headers, body) do
        {:ok, body, {:sent, reason, status}}
      end
    end

    test "an interrupted upload replies using the last successful adapter state" do
      opts = asset_options(asset_dir())

      for {reason, status} <- [timeout: 408, closed: 400] do
        conn =
          Plug.Test.conn(:post, "/ranges")
          |> Plug.Conn.put_req_header("content-type", "application/octet-stream")
          |> Plug.Conn.put_req_header("content-range", "bytes 0-1/2")

        result = EchoRouter.call(%{conn | adapter: {InterruptedUpload, {:start, reason}}}, opts)
        assert result.status == status
        assert JSON.decode!(result.resp_body) == %{"error" => status}
        assert result.adapter == {InterruptedUpload, {:sent, reason, status}}
      end
    end
  end

  test "modern child specs and removed legacy calls match Plug with plug_cowboy 2.7" do
    opts = [scheme: :http, plug: EchoRouter, options: [ip: @localhost, port: 0]]

    for adapter <- @adapters do
      assert apply(adapter, :child_spec, [opts]) == Plug.Cowboy.child_spec(opts)
    end

    for adapter <- @adapters,
        args <- [[:http, EchoRouter, []], [:http, EchoRouter, [], []]] do
      assert %UndefinedFunctionError{module: Plug.Cowboy, function: :child_spec, arity: 4} =
               assert_raise(UndefinedFunctionError, fn -> apply(adapter, :child_spec, args) end)
    end
  end

  @tag capture_log: true
  test "an HTTP listener dispatches form posts and shuts down" do
    exercise(:http, [], :gen_tcp, [])
  end

  @tag capture_log: true
  test "HTTPS verifies a temporary localhost certificate and dispatches form posts" do
    localhost = {:Extension, {2, 5, 29, 17}, false, [dNSName: ~c"localhost"]}

    certs =
      :public_key.pkix_test_data(%{
        root: [key: {:rsa, 2048, 65537}, digest: :sha256],
        intermediates: [],
        peer: [key: {:rsa, 2048, 65537}, digest: :sha256, extensions: [localhost]]
      })

    server = Keyword.take(certs, [:cert, :key])

    client = [
      verify: :verify_peer,
      cacerts: certs[:cacerts],
      server_name_indication: ~c"localhost"
    ]

    exercise(:https, server, :ssl, client)
  end

  defp exercise(scheme, server, transport, client) do
    for adapter <- @adapters do
      ref = make_ref()
      opts = [ref: ref, ip: @localhost, port: 0, transport_options: [num_acceptors: 2]]
      dir = if @canonical, do: asset_dir()
      router_opts =
        if @canonical do
          [upload_observer: self()] ++ asset_options(dir) ++ profile_options() ++ item_options()
        else
          name = "order-" <> Base.url_encode64(:crypto.strong_rand_bytes(12))
          file = Path.join(System.tmp_dir!(), name)
          File.write!(file, <<0, 255, 1, 128, 2, 3>>, [:exclusive])
          on_exit(fn -> File.rm!(file) end)
          [
            book: Consumer.OrderBook.new(),
            jobs: Consumer.OrderQueue.new(),
            observer: self(),
            export_path: file
          ]
        end
      {:ok, _} = apply(adapter, scheme, [EchoRouter, router_opts, opts ++ server])

      try do
        port = :ranch.get_port(ref)

        assert post(transport, client, port, "/echo/42") ==
                 {"HTTP/1.1 201 Created", "42:hello world"}

        assert post(transport, client, port, "/missing") == {"HTTP/1.1 404 Not Found", "missing"}

        if @canonical do
          carts(scheme, transport, client, port)
          observe_parser()

          assert post(transport, client, port, "/echo/42", "_method=pAtCh&message=edited") ==
                   {"HTTP/1.1 200 OK", "PATCH:42:edited"}

          # Every byte value, spanning multiple TLS records and request chunks.
          large = :binary.copy(:erlang.list_to_binary(Enum.to_list(0..255)), 512)

          for framing <- [:fixed, :chunked], payload <- [<<0, 13, 10, 128>>, large] do
            stream(transport, client, port, framing, payload)
          end

          for framing <- [:fixed, :chunked] do
            for last <- ["", <<255>>], do: relay_http1(transport, client, port, framing, last)
            for count <- [2, 4], do: cancel_relay_http1(transport, client, port, framing, count)
            parser_http1(transport, client, port, framing)
            prefix_http1(transport, client, port, framing)
            consume_http1(transport, client, port, framing, false)
            consume_http1(transport, client, port, framing, true)
            disconnect(transport, client, port, framing)
            failed_producer_http1(transport, client, port, framing)
            cancel_multipart_http1(transport, client, port, framing)

            assert post(transport, client, port, "/echo/42") ==
                     {"HTTP/1.1 201 Created", "42:hello world"}
          end

          for last <- ["", <<255>>] do
            http2_connection(scheme, transport, client, port, &relay_http2(&1, &2, last))
          end

          for count <- [2, 4] do
            http2_connection(scheme, transport, client, port, &cancel_relay_http2(&1, &2, count))
          end

          http1 = fn run -> client_http1(transport, client, port, run) end
          http2 = fn run ->
            http2_connection(scheme, transport, client, port, &client_http2(&1, &2, run))
          end

          http1.(&replay_uploads(&1, &2, http1))
          http2.(&replay_uploads(&1, &2, nil))

          for {key, connect} <- [{"one", http1}, {"two", http2}] do
            connect.(&profiles(scheme, &1, &2))
            competing_writes(connect, "/items/" <> key)
          end

          protected_updates(http1, "/items/abort1", fn path, tag, observe ->
            abort_item_http1(transport, client, port, path, tag, observe)
          end)

          protected_updates(http2, "/items/abort2", fn path, tag, observe ->
            http2_connection(scheme, transport, client, port, fn conn, base ->
              abort_item_http2(conn, base, path, tag, observe)
            end)
          end)

          for cases <- [
                proxy_cases(scheme) ++ ssl_policy_cases(scheme),
                asset_cases(),
                Consumer.StaticRangeInputs.validators(:wire),
                Consumer.StaticRangeInputs.deployments(dir),
                byte_cases(),
                catalog_cases(),
                conditional_cases()
              ] do
            downloads_http1(transport, client, port, cases)
            http2_connection(scheme, transport, client, port, &downloads_http2(&1, &2, cases))
          end

          http2_connection(scheme, transport, client, port, &parser_http2/2)
          http2_connection(scheme, transport, client, port, &prefix_http2/2)
          http2_connection(scheme, transport, client, port, &cancel_multipart_http2/2)
          http2_connection(scheme, transport, client, port, &http2_reset/2)
          http2_connection(scheme, transport, client, port, &failed_producer_http2/2)
          http2_connection(scheme, transport, client, port, &http2_drain/2)

          assert post(transport, client, port, "/bad-query") ==
                   {"HTTP/1.1 400 Bad Request", "bad query"}

          http2_connection(scheme, transport, client, port, fn first, headers ->
            http2_connection(scheme, transport, client, port, fn second, ^headers ->
              shutdown_with_uploads(
                first,
                second,
                headers,
                adapter,
                ref,
                {transport, client, port}
              )
            end)
          end)
        else
          order_requests(scheme, adapter, :book, fn implementation ->
            client_http1(transport, client, port, fn one, first ->
              http2_connection(scheme, transport, client, port, fn conn, base ->
                client_http2(conn, base, fn two, second ->
                  book_trace(implementation, {one, two}, {first, second})
                end)
              end)
            end)
          end)

          order_requests(scheme, adapter, :cancel_export, fn implementation ->
            cancel_export_http1(transport, client, port, implementation)

            http2_connection(scheme, transport, client, port, fn conn, base ->
              client_http2(conn, base, fn initial, request ->
                cancel_export_http2(conn, base, implementation, initial, request)
              end)
            end)
          end)

          order_requests(scheme, adapter, :http1, fn implementation ->
            client_http1(transport, client, port, &order_trace(implementation, &1, &2))
          end)

          order_requests(scheme, adapter, :http2, fn implementation ->
            http2_connection(scheme, transport, client, port, fn conn, base ->
              client_http2(conn, base, &overlapping_orders(conn, base, implementation, &1, &2))
            end)
          end)

          assert :ok = apply(adapter, :shutdown, [ref])
        end
      catch
        kind, reason ->
          apply(adapter, :shutdown, [ref])
          :erlang.raise(kind, reason, __STACKTRACE__)
      end

      if @canonical do
        shutdown_timeout(adapter, scheme, server, transport, client, router_opts)
      end
    end
  end

  @initial_item <<255, 0, 13, 10>>
  defp item_options do
    table = :ets.new(:items, [:public])
    :ets.insert(table, for(key <- ~w(one two abort1 abort2), do: {key, @initial_item}))
    [items: table]
  end

  defp read_item(exchange, state, path, expected) do
    {fields, ^expected, state} = exchange.("GET", path, [], "", 200, state)
    assert {"content-type", "application/octet-stream"} in fields
    [tag] = for {"etag", value} <- fields, do: value
    {tag, state}
  end

  defp put_item(exchange, state, path, tags, bytes, status, wait \\ nil) do
    headers =
      [
        {"content-type", "application/octet-stream"},
        {"content-length", to_string(byte_size(bytes))}
      ] ++
        Enum.map(tags, &{"if-match", &1})

    {headers, body} =
      if wait do
        {[{"expect", "100-continue"} | headers],
         fn ->
           wait.()
           bytes
         end}
      else
        {headers, bytes}
      end

    {fields, body, state} = exchange.("PUT", path, headers, body, status, state)
    assert body == Map.fetch!(%{204 => "", 412 => "stale", 413 => "too large", 428 => "if-match required"}, status)
    tags = for {"etag", value} <- fields, do: value

    if status == 204 do
      [tag] = tags
      refute List.keymember?(fields, "content-length", 0)
      {tag, state}
    else
      assert tags == []
      {nil, state}
    end
  end

  # Hold the second client's body until Cowboy has requested it and the
  # first client's replacement has already been read back on its socket.
  defp competing_writes(connect, path) do
    parent = self()
    first = "茶"
    second = :binary.copy(:erlang.list_to_binary(Enum.to_list(0..255)), 80)

    connect.(fn state, exchange ->
      {tag, state} = read_item(exchange, state, path, @initial_item)
      {nil, state} = put_item(exchange, state, path, [], "missing", 428)
      {nil, state} = put_item(exchange, state, path, ["W/" <> tag], "weak", 412)
      {^tag, state} = read_item(exchange, state, path, @initial_item)

      writer =
        Task.async(fn ->
          connect.(fn state, exchange ->
            {^tag, state} = read_item(exchange, state, path, @initial_item)

            pause = fn ->
              send(parent, {:waiting, self()})
              assert_receive :continue_put, 5000
            end

            {nil, state} = put_item(exchange, state, path, [tag], second, 412, pause)
            {fresh, state} = read_item(exchange, state, path, first)
            refute fresh == tag
            {final, state} = put_item(exchange, state, path, [tag, fresh], second, 204)
            refute final in [tag, fresh]
            {^final, _} = read_item(exchange, state, path, second)
            {fresh, final}
          end)
        end)

      pid = writer.pid
      assert_receive {:waiting, ^pid}, 5000
      {fresh, state} = put_item(exchange, state, path, [tag], first, 204)
      {^fresh, state} = read_item(exchange, state, path, first)
      send(pid, :continue_put)
      {^fresh, final} = Task.await(writer, 10_000)
      {^final, _} = read_item(exchange, state, path, second)
    end)
  end

  @item_prefix :binary.copy(<<255, 0, 13, 10>>, 2048)
  @item_hint {"link", "</items>; rel=preconnect"}

  defp protected_updates(connect, path, abort) do
    connect.(fn state, reader ->
      {tag, state} = read_item(reader, state, path, @initial_item)

      state =
        abort.(path, tag, fn ->
          {^tag, next} = read_item(reader, state, path, @initial_item)
          next
        end)

      {^tag, state} = read_item(reader, state, path, @initial_item)

      exact = :binary.copy(@item_prefix, 3)

      connect.(fn writer_state, writer ->
        {nil, writer_state} = put_item(writer, writer_state, path, [tag], exact <> <<1>>, 413)
        {^tag, state} = read_item(reader, state, path, @initial_item)
        {fresh, writer_state} = put_item(writer, writer_state, path, [tag], exact, 204)
        refute fresh == tag
        {^fresh, _} = read_item(writer, writer_state, path, exact)
        {^fresh, _} = read_item(reader, state, path, exact)
      end)
    end)
  end

  defp pending_item(path, hints) do
    assert @item_hint in hints
    assert_receive {:parser_event, :start, worker, ^path, nil, id, id}, 5000
    monitor_worker(worker)
  end

  defp item_stopped({worker, monitor}) do
    assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 5000
    refute_received {:parser_event, :stop, ^worker, _, _, _, _}
  end

  defp abort_item_http1(transport, client, port, path, tag, observe) do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    {worker, state} =
      try do
        :ok =
          transport.send(socket, [
            "PUT #{path}?pause=yes HTTP/1.1\r\nhost: localhost\r\n",
            "content-type: application/octet-stream\r\nif-match: #{tag}\r\n",
            "content-length: 24576\r\n\r\n",
            @item_prefix
          ])

        {hints, ""} = http1_response(transport, socket, "PUT", 103)
        {pending_item(path, hints), observe.()}
      after
        transport.close(socket)
      end

    item_stopped(worker)
    state
  end

  defp abort_item_http2({transport, socket} = conn, base, path, tag, observe) do
    headers =
      List.keyreplace(base, ":method", 0, {":method", "PUT"}) ++
        [
          {":path", path <> "?pause=yes"},
          {"content-type", "application/octet-stream"},
          {"if-match", tag},
          {"content-length", "24576"}
        ]

    {request, encoder} = :cow_hpack.encode(headers)

    :ok =
      transport.send(socket, [
        "PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n",
        :cow_http2.settings(%{}),
        :cow_http2.headers(1, :nofin, request),
        :cow_http2.data(1, :nofin, @item_prefix)
      ])

    {hints, decoder} = response_headers(conn, 1, :cow_hpack.init(), 103)
    worker = pending_item(path, hints)
    state = observe.()
    :ok = transport.send(socket, :cow_http2.rst_stream(1, :cancel))
    item_stopped(worker)

    # A later stream on the same socket sees the last committed bytes.
    headers = List.keyreplace(base, ":method", 0, {":method", "GET"}) ++ [{":path", path}]
    {request, _} = :cow_hpack.encode(headers, encoder)
    :ok = transport.send(socket, :cow_http2.headers(3, :fin, request))
    {fields, _} = response_headers(conn, 3, decoder, 200)
    assert {"etag", tag} in fields
    assert response_data(conn, 3, "") == @initial_item
    state
  end

  defp profile_options do
    stores = %{
      "ets" => [store: :ets, table: :ets.new(:profiles, [:public])],
      "signed" => [store: :cookie, signing_salt: "profile"],
      "encrypted" => [store: :cookie, signing_salt: "profile", encryption_salt: "form"]
    }

    sessions =
      Map.new(stores, fn {name, options} ->
        {name, Plug.Session.init([key: "profile", path: "/account", same_site: "Lax"] ++ options)}
      end)

    carts =
      Map.new([:ets, :signed, :encrypted], fn kind ->
        {Atom.to_string(kind), Consumer.Cart.config(Plug.Session, kind, :public)}
      end)

    [sessions: sessions, carts: carts, secret: :crypto.strong_rand_bytes(64)]
  end

  # Exercise the same generated order client as the downstream Mix tests.
  # Run a second pass against upstream Plug when its connection type is
  # available, then replay that comparison in the native connection VM.
  defp order_requests(scheme, adapter, version, connect) do
    actual = connect.("generated")
    directory = System.get_env("ORDER_WIRE_TRACES")
    path = directory && Path.join(directory, "#{scheme}-#{adapter}-#{version}")

    if System.argv() == [] do
      expected = connect.("upstream")
      assert actual == expected
      if path, do: File.write!(path, :erlang.term_to_binary(expected))
    else
      if path, do: assert(actual == :erlang.binary_to_term(File.read!(path), [:safe]))
    end
  end

  # Keep both clients connected. Read committed revisions from
  # the other protocol, including after parser and validation failures.
  defp book_trace(implementation, states, clients) do
    rows = Enum.with_index(Consumer.OrderBookInputs.steps())

    {trace, next} =
      Enum.map_reduce(rows, states, fn {{client, method, id, body, status, message}, i}, states ->
        label = "book-#{i}"
        path = "/book/#{implementation}/#{label}/#{id}"
        headers = book_headers(body)

        send = elem(clients, client)
        {fields, bytes, next} = send.(method, path, headers, body, status, elem(states, client))
        response = order_response(fields, bytes, method, label, status, message, [])
        {response, put_elem(states, client, next)}
      end)

    {cache, {next, _}} =
      conditional_trace(implementation, next, clients, "D", Consumer.OrderBookInputs.cache())

    {retries, {next, _}} =
      conditional_trace(implementation, next, clients, "E", Consumer.OrderBookInputs.retries())

    {errors, {next, _}} =
      conditional_trace(implementation, next, clients, "F", Consumer.OrderBookInputs.precedence())

    {edits, {next, tags}} =
      conditional_trace(implementation, next, clients, "C", Consumer.OrderBookInputs.conditional())

    trace ++ cache ++ retries ++ errors ++ edits ++ competing_notes(implementation, next, clients, tags)
  end

  defp conditional_trace(implementation, states, clients, id, requests) do
    rows = Enum.with_index(requests)

    Enum.map_reduce(rows, {states, %{}}, fn {row, i}, {states, tags} ->
      {client, method, body, condition, status, message, name} = row
      label = "conditional-#{id}-#{i}"
      path = "/book/#{implementation}/#{label}/#{id}"
      headers = book_headers(body) ++ Consumer.OrderBookInputs.condition(condition, tags)
      send = elem(clients, client)
      {fields, bytes, next} = send.(method, path, headers, body, status, elem(states, client))
      tags = Consumer.OrderBookInputs.remember(tags, name, fields)
      effective = for {"x-effective-method", value} <- fields, do: value
      assert effective == Consumer.OrderBookInputs.effective_methods(method, body)
      response = order_response(fields, bytes, method, label, status, message, [])
      {response, {put_elem(states, client, next), tags}}
    end)
  end

  defp book_headers(body) do
    [
      {"content-length", Integer.to_string(byte_size(body))},
      {"content-type", "application/x-www-form-urlencoded"}
    ]
  end

  # Wait for HTTP/2 100 Continue before writing over HTTP/1.1. Both requests
  # use the same strong tag, but the first body arrives after the other commit.
  defp competing_notes(implementation, {one, two}, {http1, http2}, tags) do
    path = "/book/#{implementation}/"
    condition = Consumer.OrderBookInputs.condition(:final, tags)
    ref = make_ref()
    late = "note=late"
    headers = [{"expect", "100-continue"} | book_headers(late)] ++ condition

    release = fn ->
      body = "note=winner"
      fields = book_headers(body) ++ condition
      {reply, bytes, _} = http1.("PATCH", path <> "winner/C", fields, body, 200, one)
      result = order_response(reply, bytes, "PATCH", "winner", 200, "3: start\nfresh\nwinner", [])
      send(self(), {ref, result})
      late
    end

    {fields, bytes, next} = http2.("PATCH", path <> "late/C", headers, release, 412, two)
    assert_received {^ref, winner}
    stale = order_response(fields, bytes, "PATCH", "late", 412, "stale", [])
    {fields, bytes, _} = http2.("GET", path <> "read/C", [], "", 200, next)
    Consumer.OrderBookInputs.remember(tags, :winner, fields)
    read = order_response(fields, bytes, "GET", "read", 200, "3: start\nfresh\nwinner", [])
    [winner, stale, read]
  end

  defp order_trace(implementation, state, send) do
    # Cowboy combines repeated field lines into a single value before Plug.
    cases = [
      {[], 400, "missing order", []},
      {["A-42"], 202, "accepted", ["A-42"]},
      {[""], 400, "empty order", []},
      {["A", "B"], 202, "accepted", ["A, B"]},
      {["A, B"], 202, "accepted", ["A, B"]},
      {["A", "A"], 202, "accepted", ["A, A"]},
      {["", "B"], 202, "accepted", [", B"]},
      {["0"], 202, "accepted", ["0"]}
    ]

    requests =
      for {row, index} <- Enum.with_index(cases),
          method <- ["HEAD", "POST"],
          do: {method, index, row}

    {trace, next} =
      Enum.map_reduce(requests, state, fn {method, index, {ids, status, message, echo}}, state ->
        label = "#{method}-#{index}"
        headers = [{"content-length", "0"} | Enum.map(ids, &{"x-order-id", &1})]
        path = "/orders/#{implementation}/#{label}"
        {fields, body, next} = send.(method, path, headers, "", status, state)
        {order_response(fields, body, method, label, status, message, echo), next}
      end)

    {exports, next} = export_trace(implementation, next, send)
    trace ++ exports ++ submission_trace(implementation, next, send)
  end

  # Pause before the second file read. Monitor both processes before
  # cancelling so even a fast shutdown cannot escape the assertions.
  defp paused_export do
    assert_receive {:export_paused, worker, file}, 5000
    assert_received {:export_read, ^worker, 0}
    {monitor_worker(worker), monitor_worker(file)}
  end

  defp assert_export_stopped({{worker, monitor}, {file, reader}}) do
    assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 5000
    assert_receive {:DOWN, ^reader, :process, ^file, _}, 5000
    refute_received {:export_read, ^worker, _}
  end

  defp cancel_export_http1(transport, client, port, implementation) do
    path = "/export/#{implementation}/chunks/pause"
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    pending =
      try do
        :ok = transport.send(socket, "GET #{path} HTTP/1.1\r\nhost: localhost\r\n\r\n")
        {headers, prefix} = read_headers(transport, socket, "")
        ["HTTP/1.1 200 OK" | fields] = :binary.split(headers, "\r\n", [:global])
        assert "x-order-audit: corrected" in fields
        assert "transfer-encoding: chunked" in fields
        assert read_prefix(transport, socket, prefix, 7) == <<"2\r\n", 0, 255, "\r\n">>
        paused_export()
      after
        transport.close(socket)
      end

    assert_export_stopped(pending)
  end

  defp cancel_export_http2({transport, socket} = conn, base, implementation,
                          {id, encoder, decoder}, request) do
    path = "/export/#{implementation}/chunks/"
    fields = List.keyreplace(base, ":method", 0, {":method", "GET"})
    {block, encoder} = :cow_hpack.encode(fields ++ [{":path", path <> "pause"}], encoder)
    :ok = transport.send(socket, :cow_http2.headers(id, :fin, block))
    {headers, decoder} = response_headers(conn, id, decoder, 200)
    assert {"x-order-audit", "corrected"} in headers
    assert {:data, ^id, :nofin, <<0, 255>>} = next_frame(conn)
    pending = paused_export()
    :ok = transport.send(socket, :cow_http2.rst_stream(id, :cancel))
    assert_export_stopped(pending)

    # Reuse the socket and both HPACK tables for a complete file export.
    {headers, body, _} = request.("GET", path <> "source", [], "", 200, {id + 2, encoder, decoder})
    assert body == <<0, 255, 1, 128, 2, 3>>
    assert {"x-order-audit", "corrected"} in headers
    {Enum.sort(List.keydelete(headers, "date", 0)), body}
  end

  defp export_trace(implementation, state, send) do
    rows =
      for mode <- ["response", "chunks", "file", "range"],
          failure <- ["header", "state", "cookie", "missing", "repair", "swap"],
          mode != "response" or failure in ["repair", "swap"],
          mode != "chunks" or failure != "missing",
          method <- ["HEAD", "GET"],
          do: {mode, failure, method}

    direct =
      for mode <- ["response", "tail", "unknown"], method <- ["HEAD", "GET"],
        do: {mode, "direct", method}

    streams =
      for sample <- ["empty", "mixed", "source"], method <- ["HEAD", "GET"],
        do: {"chunks", sample, method}

    Enum.map_reduce(direct ++ streams ++ rows, state, fn {mode, failure, method}, state ->
      path = "/export/#{implementation}/#{mode}/#{failure}"

      {status, expected} =
        case {mode, failure} do
          {"chunks", "empty"} -> {200, ""}
          {"response", "direct"} -> {200, "initial"}
          {"tail", "direct"} -> {206, <<128, 2, 3>>}
          {"unknown", "direct"} -> {404, "unknown export"}
          {"response", "swap"} -> {201, "callback"}
          {"response", "repair"} -> {202, "repaired"}
          {"range", _} -> {206, <<255, 1, 128>>}
          {_, "swap"} -> {201, <<0, 255, 1, 128, 2, 3>>}
          {_, "repair"} -> {202, <<0, 255, 1, 128, 2, 3>>}
          _ -> {200, <<0, 255, 1, 128, 2, 3>>}
        end

      {fields, body, next} = send.(method, path, [], "", status, state)
      assert body == if(method == "HEAD", do: "", else: expected)

      {source, repairs, cookies, retries} =
        case failure do
          sample when sample in ["direct", "empty", "mixed", "source"] -> {[], [], [], []}
          "swap" -> {["callback"], [], [], []}
          "repair" -> {[], [mode], ["export=ready; path=/; HttpOnly"], []}
          _ -> {[], [], [], [failure]}
        end

      assert (for {"x-source", value} <- fields, do: value) == source
      assert (for {"x-repaired", value} <- fields, do: value) == repairs
      assert (for {"set-cookie", value} <- fields, do: value) == cookies
      assert (for {"x-recovered", value} <- fields, do: value) == retries
      assert (for {"x-order-audit", value} <- fields, do: value) == ["corrected"]
      assert [<<_::binary-size(29)>>] = for {"date", date} <- fields, do: date

      lengths = for {"content-length", value} <- fields, do: value
      encodings = for {"transfer-encoding", value} <- fields, do: value
      http2 = List.keymember?(fields, ":status", 0)
      assert lengths == if(mode == "chunks", do: [], else: [Integer.to_string(byte_size(expected))])
      assert encodings == if(mode == "chunks" and not http2, do: ["chunked"], else: [])

      {{status, Enum.sort(List.keydelete(fields, "date", 0)), body}, next}
    end)
  end

  defp submission_trace(implementation, state, send) do
    rows = Enum.with_index(Consumer.OrderSubmissions.cases())

    {trace, next} =
      Enum.map_reduce(rows, state, fn {{method, media, query, body, verb}, index}, state ->
        label = "submit-#{index}"
        path = "/submit/#{implementation}/#{label}/42?" <> query
        length = Integer.to_string(byte_size(body))
        headers = [{"content-length", length} | Consumer.OrderFormInputs.headers(media)]
        {status, message} = Consumer.OrderSubmissions.response(verb)
        {fields, bytes, next} = send.(method, path, headers, body, status, state)

        for {key, expected} <- Consumer.OrderSubmissions.headers(verb) do
          assert (for {^key, value} <- fields, do: value) == expected
        end

        {order_response(fields, bytes, method, label, status, message, []), next}
      end)

    trace ++ attachment_trace(implementation, next, send)
  end

  defp attachment_trace(implementation, state, send) do
    rows = Enum.with_index(Consumer.OrderAttachments.cases())
    previous = upload_files()

    {trace, next} =
      Enum.map_reduce(rows, state, fn {row, index}, state ->
        {media, body, status, expected, name, _files} = row
        label = "attachment-#{index}"
        path = "/attachment/#{implementation}/#{label}?file=query"
        headers = [{"content-type", media}, {"content-length", Integer.to_string(byte_size(body))}]
        {fields, bytes, next} = send.("POST", path, headers, body, status, state)

        names = for {"x-upload-name", v} <- fields, do: Base.url_decode64!(v, padding: false)
        assert names == List.wrap(name)
        if name, do: assert({"content-type", "application/octet-stream"} in fields)
        response = order_response(fields, bytes, "POST", label, status, expected, [])
        {response, next}
      end)

    await_files(fn -> if upload_files() -- previous == [], do: :ok, else: :wait end)
    trace ++ job_trace(implementation, next, send)
  end

  defp job_trace(implementation, state, send) do
    rows = Enum.with_index(Consumer.OrderAttachments.jobs())

    {trace, next} =
      Enum.map_reduce(rows, state, fn {row, index}, state ->
        {media, body, status, expected, outcome} = row
        label = "job-#{index}"
        path = "/jobs/#{implementation}/#{label}"
        headers = [{"content-type", media}, {"content-length", Integer.to_string(byte_size(body))}]
        previous = upload_files()
        {fields, bytes, state} = send.("POST", path, headers, body, status, state)
        posted = order_response(fields, bytes, "POST", label, status, expected, [])
        key = {implementation, label}

        {code, payload} =
          case outcome do
            :reject ->
              refute_received {:ready, ^key, _, _}
              {404, "missing"}

            _ ->
              assert_receive {:ready, ^key, worker, file}, 5000
              assert File.regular?(file)
              await_files(fn -> if (upload_files() -- previous) == [file], do: :ok, else: :wait end)

              case outcome do
                :kill ->
                  ref = Process.monitor(worker)
                  Process.exit(worker, :kill)
                  assert_receive {:DOWN, ^ref, :process, ^worker, :killed}, 5000
                  {410, "gone"}

                {:read, data} ->
                  {200, data}
              end
          end

        {fields, bytes, state} = send.("GET", path, [], "", code, state)
        if code == 200, do: assert({"content-type", "application/octet-stream"} in fields)
        fetched = order_response(fields, bytes, "GET", label, code, payload, [])
        await_files(fn -> if upload_files() -- previous == [], do: :ok, else: :wait end)

        {fields, bytes, state} = send.("GET", path, [], "", 404, state)
        missing = order_response(fields, bytes, "GET", label, 404, "missing", [])
        {[posted, fetched, missing], state}
      end)

    List.flatten(trace) ++ search_trace(implementation, next, send)
  end

  defp search_trace(implementation, state, send) do
    # Keep each method's failure/recovery pairs together on one connection.
    requests =
      for method <- ["GET", "HEAD"],
          {row, index} <- Enum.with_index(Consumer.OrderSearchInputs.cases()),
          do: {method, index, row}

    {trace, next} =
      Enum.map_reduce(requests, state, fn {method, index, {query, status, message}}, state ->
        label = "search-#{method}-#{index}"
        path = "/search/#{implementation}/#{label}?" <> query
        {fields, body, next} = send.(method, path, [], "", status, state)
        {order_response(fields, body, method, label, status, message, []), next}
      end)

    trace ++ form_trace(implementation, next, send)
  end

  defp form_trace(implementation, state, send) do
    rows = Enum.with_index(Consumer.OrderFormInputs.cases())

    {trace, next} =
      Enum.map_reduce(rows, state, fn {{{method, media, query, body}, status, message}, index}, state ->
        label = "form-#{index}"
        path = "/notes/#{implementation}/#{label}/42?" <> query

        headers = [
          {"content-length", Integer.to_string(byte_size(body))}
          | Consumer.OrderFormInputs.headers(media)
        ]

        {fields, bytes, next} = send.(method, path, headers, body, status, state)
        {order_response(fields, bytes, method, label, status, message, []), next}
      end)

    trace ++ cached_form_trace(implementation, next, send)
  end

  defp cached_form_trace(implementation, state, send) do
    rows = Enum.with_index(Consumer.OrderFormInputs.cached_cases())

    {trace, next} =
      Enum.map_reduce(rows, state, fn {row, index}, state ->
        {stage, media, query, body, status, message, read} = row
        label = "cached-#{index}"
        path = "/notes/#{implementation}/#{label}/42/#{stage}?" <> query
        length = Integer.to_string(byte_size(body))
        headers = [{"content-length", length} | Consumer.OrderFormInputs.headers(media)]
        {fields, bytes, next} = send.("POST", path, headers, body, status, state)

        expected =
          case read do
            :unread -> [length]
            :consumed -> ["0"]
            :error -> []
          end

        assert (for {"x-unread-bytes", value} <- fields, do: value) == expected
        {order_response(fields, bytes, "POST", label, status, message, []), next}
      end)

    trace ++ form_limit_trace(implementation, next, send)
  end

  # Withhold the tail until the server has replied. An open request without
  # a declared length comes last because Cowboy closes that HTTP/1.1 socket.
  defp form_limit_trace(implementation, state, send) do
    note = String.duplicate("n", 60)
    prefix = "note=" <> note

    rows = [
      {"complete", prefix, 65, 200, "42: " <> note},
      {"held", {:partial, prefix, "x"}, 66, 413, "form too large"},
      {"reused", "note=ok", 7, 200, "42: ok"},
      {"open", {:partial, prefix, :unknown}, nil, 413, "form too large"}
    ]

    {trace, _} =
      Enum.map_reduce(rows, state, fn {label, body, length, status, message}, state ->
        path = "/notes/#{implementation}/#{label}/42"
        headers = [{"content-type", "application/x-www-form-urlencoded"}]
        headers = if length, do: [{"content-length", to_string(length)} | headers], else: headers
        {fields, bytes, next} = send.("POST", path, headers, body, status, state)
        {order_response(fields, bytes, "POST", label, status, message, []), next}
      end)

    trace
  end

  # Start an order but withhold its body until the other stream has finished.
  # The 103 proves the first callback was registered before stream 3 started.
  defp overlapping_orders(
         {transport, socket} = conn,
         base,
         implementation,
         {id, encoder, decoder},
         send
       ) do
    path = "/orders/#{implementation}"
    headers = [{":path", path <> "/held"}, {"content-length", "5"}, {"x-order-id", "A-42"}]
    {block, encoder} = :cow_hpack.encode(base ++ headers, encoder)
    :ok = transport.send(socket, :cow_http2.headers(id, :nofin, block))
    {early, decoder} = response_headers(conn, id, decoder, 103)
    assert {"x-order-pending", "held"} in early

    {rejected, error, {next, encoder, decoder}} =
      send.("POST", path <> "/second", [], "", 400, {id + 2, encoder, decoder})

    second = order_response(rejected, error, "POST", "second", 400, "missing order", [])
    :ok = transport.send(socket, :cow_http2.data(id, :fin, "ready"))
    {accepted, decoder} = response_headers(conn, id, decoder, 202)
    body = response_data(conn, id, "")
    first = order_response(accepted, body, "POST", "held", 202, "accepted", ["A-42"])
    rest = order_trace(implementation, {next, encoder, decoder}, send)
    [second, first | rest]
  end

  defp order_response(fields, body, method, label, status, message, echo) do
    assert body == if(method == "HEAD", do: "", else: message)
    values = fn key -> for {^key, value} <- fields, do: value end
    if status == 304 do
      assert body == ""
      assert values.("content-length") == []
      assert values.("transfer-encoding") == []
    else
      assert values.("content-length") == [Integer.to_string(byte_size(message))]
    end

    assert values.("x-order-id") == echo
    assert values.("x-order-audit") == [label]
    assert values.("x-finished") == if(status == 202 and message == "accepted", do: ["yes"], else: [])
    assert values.("x-order-pending") == []
    assert [<<_::binary-size(29)>>] = values.("date")
    stable = List.keydelete(fields, "date", 0)
    {status, Enum.sort(stable), body}
  end

  defp client_http1(transport, client, port, run) do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      run.(nil, fn method, path, headers, body, status, nil ->
        {headers, initial} =
          case body do
            {:partial, prefix, :unknown} ->
              {[{"transfer-encoding", "chunked"} | headers], request_chunks(prefix, false)}

            {:partial, prefix, _} -> {headers, prefix}
            deferred when is_function(deferred, 0) -> {headers, ""}
            bytes -> {headers, bytes}
          end

        :ok =
          transport.send(socket, [
            "#{method} #{path} HTTP/1.1\r\nhost: localhost\r\n",
            for({key, value} <- headers, do: [key, ": ", value, "\r\n"]),
            "\r\n",
            initial
          ])

        if is_function(body, 0) do
          {_, ""} = http1_response(transport, socket, method, 100)
          :ok = transport.send(socket, body.())
        end

        {fields, bytes} = http1_response(transport, socket, method, status)

        case body do
          {:partial, _, :unknown} -> assert {:error, :closed} = transport.recv(socket, 0, 5000)
          {:partial, _, tail} -> :ok = transport.send(socket, tail)
          _ -> :ok
        end

        {fields, bytes, nil}
      end)
    after
      transport.close(socket)
    end
  end

  defp client_http2({transport, socket} = conn, base, run) do
    :ok = transport.send(socket, ["PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", :cow_http2.settings(%{})])

    run.({1, :cow_hpack.init(), :cow_hpack.init()}, fn method,
                                                       path,
                                                       headers,
                                                       body,
                                                       status,
                                                       state ->
      {id, encoder, decoder, redirected} =
        case state do
          {id, encoder, decoder} when is_integer(id) -> {id, encoder, decoder, nil}
          {:redirect, previous, {id, encoder, decoder}} when is_integer(previous) -> {id, encoder, decoder, previous}
        end

      fields =
        List.keyreplace(base, ":method", 0, {":method", method}) ++ [{":path", path} | headers]

      {block, encoder} = :cow_hpack.encode(fields, encoder)

      decoder =
        if is_function(body, 0) do
          :ok = transport.send(socket, :cow_http2.headers(id, :nofin, block))
          {_, decoder} = response_headers(conn, id, decoder, 100)
          :ok = transport.send(socket, data_frames(id, body.()))
          decoder
        else
          frames =
            case body do
              :withheld -> :cow_http2.headers(id, :nofin, block)
              "" -> :cow_http2.headers(id, :fin, block)
              {:partial, prefix, _} ->
                [:cow_http2.headers(id, :nofin, block), :cow_http2.data(id, :nofin, prefix)]

              bytes -> [:cow_http2.headers(id, :nofin, block), data_frames(id, bytes)]
            end

          :ok = transport.send(socket, frames)
          decoder
        end

      # A complete upload can still be in flight when Cowboy issues the 307.
      # Only that stream may finish with a late NO_ERROR before the replay.
      frame =
        case next_frame(conn) do
          {:rst_stream, ^redirected, :no_error} when is_integer(redirected) -> next_frame(conn)
          other -> other
        end

      assert {:headers, ^id, fin, :head_fin, reply} = frame
      {fields, decoder} = :cow_hpack.decode(reply, decoder)
      assert {":status", Integer.to_string(status)} in fields
      bytes = if fin == :fin, do: "", else: response_data(conn, id, "")
      # Completed streams still consume connection credit. Long sequences of
      # echoes can exceed the initial 65,535-byte window across requests.
      if bytes != "", do: :ok = transport.send(socket, :cow_http2.window_update(byte_size(bytes)))

      # Cowboy 2.12 follows final streamed HEAD headers with empty DATA.
      if method == "HEAD" and fin == :fin and String.starts_with?(path, "/export/") and
           String.contains?(path, "/chunks/") do
        assert {:data, ^id, :fin, ""} = next_frame(conn)
      end
      if body == :withheld or match?({:partial, _, _}, body) do
        assert {:rst_stream, ^id, :no_error} = next_frame(conn)
      end
      next = {id + 2, encoder, decoder}
      if status == 307 and is_binary(body) and body != "" do
        {fields, bytes, {:redirect, id, next}}
      else
        {fields, bytes, next}
      end
    end)
  end

  # Carry only each shopper's cookie across fresh connections. Start in
  # both protocols so every transition runs over HTTP/1.1 and HTTP/2.
  defp carts(scheme, transport, client, port) do
    for store <- ~w(ets signed encrypted), first <- [0, 1] do
      Consumer.Cart.steps()
      # Close the socket as soon as a response writes or expires a cookie.
      |> Enum.chunk_while(
        [],
        fn {_, _, _, effect, _} = step, acc ->
          if effect == :read,
            do: {:cont, [step | acc]},
            else: {:cont, Enum.reverse([step | acc]), []}
        end,
        fn
          [] -> {:cont, []}
          rest -> {:cont, Enum.reverse(rest), []}
        end
      )
      |> Enum.with_index()
      |> Enum.reduce(%{}, fn {steps, index}, jars ->
        run = fn initial, exchange ->
          {jars, _} =
            Enum.reduce(steps, {jars, initial}, fn {who, verb, path, effect, view}, {jars, state} ->
              method = String.upcase(Atom.to_string(verb))
              previous = jars[who]
              cookies = if previous, do: [{"cookie", "shop=" <> previous}], else: []
              headers = [{"content-length", "0"} | cookies]
              {fields, bytes, state} =
                exchange.(method, "/shop/" <> store <> path, headers, "", 200, state)

              assert JSON.decode!(bytes) === view
              token = session_cookie(fields, scheme, effect, previous, "shop", "/")
              {Map.put(jars, who, token), state}
            end)

          jars
        end

        if rem(first + index, 2) == 0 do
          client_http1(transport, client, port, run)
        else
          http2_connection(scheme, transport, client, port, fn conn, headers ->
            client_http2(conn, headers, run)
          end)
        end
      end)
    end
  end

  defp profiles(scheme, initial, exchange) do
    name = "Zoë + 李 & Co."

    steps = [
      {nil, 200, {nil, 0}, :set},
      {%{"name" => name}, 303, nil, :set},
      {nil, 200, {name, 1}, :keep},
      {%{"_method" => "PATCH", "name" => "  "}, 422, "name required", :keep},
      {nil, 200, {name, 1}, :keep},
      {%{"_method" => "PATCH", "name" => "Lost", "preferences" => ~s({"tags":["茶",]})},
       422, "invalid preferences", :keep},
      {nil, 200, {name, 1}, :keep},
      {%{"_method" => "PATCH", "name" => "Stale", "if_revision" => "0"},
       409, "stale revision", :keep},
      {nil, 200, {name, 1}, :keep},
      {%{"_method" => "PATCH", "name" => "Fraction", "if_revision" => "1.5"},
       422, "invalid revision", :keep},
      {nil, 200, {name, 1}, :keep},
      {%{"_method" => "PATCH", "name" => "Tea", "if_revision" => "1",
         "preferences" => ~s({"tags":["茶"]})},
       303, nil, :set},
      {nil, 200, {"Tea", 2}, :keep},
      {%{"_method" => "DELETE"}, 303, nil, :expire},
      {nil, 200, {nil, 0}, :set}
    ]

    Enum.reduce(["ets", "signed", "encrypted"], initial, fn store, state ->
      root = "/account/" <> store

      {state, _, _, _} =
        Enum.reduce(steps, {state, root, nil, nil}, fn {form, status, expected, effect},
                                                       {state, path, cookie, token} ->
          headers = if cookie, do: [{"cookie", "profile=" <> cookie}], else: []

          {method, headers, body} =
            if form do
              body = URI.encode_query(Map.put(form, "_csrf_token", token))

              {"POST",
               [
                 {"content-type", "application/x-www-form-urlencoded"},
                 {"content-length", Integer.to_string(byte_size(body))} | headers
               ], body}
            else
              {"GET", headers, ""}
            end

          {fields, bytes, state} = exchange.(method, path, headers, body, status, state)
          next = profile_cookie(fields, scheme, effect, cookie)
          locations = for {"location", url} <- fields, do: url

          case status do
            303 ->
              assert bytes == ""
              assert [^root] = locations
              {state, hd(locations), next, token}

            code when code in [409, 422] ->
              assert locations == []
              assert bytes == expected
              {state, root, next, token}

            200 ->
              assert locations == []
              {name, revision} = expected
              assert %{"name" => ^name, "token" => fresh, "revision" => ^revision} = JSON.decode!(bytes)
              if System.argv() == ["replacement"] do
                assert {^name, ^fresh} = apply(Temper.Middleware, :read_profile, [bytes])
                assert apply(Temper.Middleware, :profile_revision, [bytes]) === revision
              end
              assert is_binary(fresh) and fresh != ""
              {state, root, next, fresh}
          end
        end)

      state
    end)
  end

  defp profile_cookie(fields, scheme, effect, previous) do
    session_cookie(fields, scheme, effect, previous, "profile", "/account")
  end

  defp session_cookie(fields, scheme, effect, previous, key, path) do
    cookies = for {"set-cookie", value} <- fields, do: value

    if effect in [:keep, :read] do
      assert cookies == []
      previous
    else
      assert [cookie] = cookies
      assert [^key, value] = String.split(cookie, "=", parts: 2)
      [token | attrs] = String.split(value, "; ")
      assert "path=#{path}" in attrs
      assert "HttpOnly" in attrs
      assert "SameSite=Lax" in attrs
      assert "secure" in attrs == (scheme == :https)

      if effect == :expire do
        assert token == ""
        assert "max-age=0" in attrs
        nil
      else
        refute token == ""
        refute "max-age=0" in attrs
        token
      end
    end
  end

  @asset_path "/assets/sample.bin"
  @asset :binary.copy(:erlang.list_to_binary(Enum.to_list(0..255)), 72)
  @compressed :zlib.gzip(@asset)

  defp asset_dir do
    dir =
      Path.join(
        System.tmp_dir!(),
        "temper-assets-" <> Base.url_encode64(:crypto.strong_rand_bytes(12))
      )

    File.mkdir!(dir)
    on_exit(fn -> File.rm_rf!(dir) end)
    dir
  end

  defp asset_options(dir) do
    Consumer.StaticRangeInputs.install(dir)
    File.write!(Path.join(dir, "sample.bin"), @asset)
    File.write!(Path.join(dir, "sample.bin.gz"), @compressed)
    [assets: Plug.Static.init(at: "/assets", from: dir, gzip: true)]
  end

  # The HTTP/1.1 body is still outstanding. Close that socket without
  # writing it. HTTP/2 can continue on a new stream after the reset.
  defp withheld(nil, exchange, state, method, path, headers, status) do
    exchange.(method, path, headers, :withheld, status, state)
  end

  defp withheld(connect, _, state, method, path, headers, status) do
    {fields, body, _} = connect.(fn initial, send_request ->
      send_request.(method, path, headers, "", status, initial)
    end)
    {fields, body, state}
  end

  defp check_challenge(fields) do
    assert (for {"www-authenticate", value} <- fields, do: value) == [~s(Basic realm="Uploads")]
    assert {"strict-transport-security", "max-age=600; includeSubDomains"} in fields
    refute List.keymember?(fields, "location", 0)
    assert {"content-length", "12"} in fields
  end

  defp challenge_uploads(connect, exchange, initial, method, path, headers) do
    invalid = [
      [],
      [{"authorization", "Bearer fixture"}],
      [{"authorization", "Basic !!!"}],
      [{"authorization", "Basic " <> Base.encode64("fixture")}],
      [{"authorization", "Basic " <> Base.encode64("fixture:wrong")}]
    ]

    Enum.reduce(invalid, initial, fn auth, state ->
      {fields, "Unauthorized", next} =
        withheld(connect, exchange, state, method, path, auth ++ headers, 401)
      check_challenge(fields)
      refute_received {:upload_read, _}
      refute_received {:upload_delivered, _, _, _, _}
      next
    end)
  end

  # A 307 leaves replay to the client. For partial requests the HTTP/1.1
  # client finishes the declared body and the HTTP/2 client checks the reset.
  defp replay_uploads(initial, exchange, fresh_http1) do
    origin = "https://shop.example.org"
    edge = [{"x-forwarded-host", "shop.example.org"}]
    secure = [{"x-forwarded-proto", "https"} | edge]
    plain = [{"x-forwarded-proto", "http"} | edge]

    for method <- ["POST", "PATCH"],
        mode <- [:complete, :partial, :expect, :expect_stream, :protected],
        reduce: initial do
      state ->
        id = "#{method}-#{mode}"
        route = if mode == :protected, do: "protected", else: "upload"
        path = "/edge/#{route}/#{id}?name=a%2Fb&name=a+b"
        url = origin <> path
        bytes = id <> :binary.copy(:erlang.list_to_binary(Enum.to_list(0..255)), 32)
        expect = mode in [:expect, :expect_stream, :protected]
        framing =
          cond do
            mode != :expect_stream -> [{"content-length", Integer.to_string(byte_size(bytes))}]
            fresh_http1 != nil -> [{"transfer-encoding", "chunked"}]
            true -> []
          end

        headers = [{"content-type", "application/octet-stream"} | framing]
        headers = if expect, do: [{"expect", "100-continue"} | headers], else: headers

        {redirect, "", state} =
          case mode do
            :complete ->
              exchange.(method, path, plain ++ headers, bytes, 307, state)

            :partial ->
              <<prefix::binary-size(13), tail::binary>> = bytes
              exchange.(method, path, plain ++ headers, {:partial, prefix, tail}, 307, state)

            _ ->
              withheld(fresh_http1, exchange, state, method, path, plain ++ headers, 307)
          end

        assert (for {"location", value} <- redirect, do: value) == [url]
        refute List.keymember?(redirect, "strict-transport-security", 0)
        refute List.keymember?(redirect, "www-authenticate", 0)
        refute_received {:upload_read, _}
        refute_received {:upload_delivered, _, _, _, _}

        {headers, state} =
          if mode == :protected do
            state = challenge_uploads(fresh_http1, exchange, state, method, path, secure ++ headers)
            auth = {"authorization", "Basic " <> Base.encode64("fixture:test:upload")}
            {[auth | headers], state}
          else
            {headers, state}
          end

        replay =
          if expect do
            # The client calls this only after decoding 100 Continue.
            fn ->
              assert_received {:upload_read, ^id}
              refute_received {:upload_delivered, _, _, _, _}
              if mode == :expect_stream and fresh_http1 != nil, do: request_chunks(bytes), else: bytes
            end
          else
            bytes
          end

        {sent, ^bytes, state} = exchange.(method, path, secure ++ headers, replay, 201, state)
        assert {"strict-transport-security", "max-age=600; includeSubDomains"} in sent
        refute List.keymember?(sent, "location", 0)
        refute List.keymember?(sent, "www-authenticate", 0)
        unless expect, do: assert_received({:upload_read, ^id})
        assert_received {:upload_delivered, ^id, ^method, ^url, ^bytes}

        state =
          if mode == :protected do
            # A successful request must not authorize the next one on this socket.
            {fields, "Unauthorized", next} = exchange.("GET", path, secure, "", 401, state)
            check_challenge(fields)
            next
          else
            state
          end

        {_, "GET https://shop.example.org/edge/done", state} =
          exchange.("GET", "/edge/done", secure, "", 200, state)
        refute_received {:upload_read, _}
        refute_received {:upload_delivered, _, _, _, _}
        state
    end
  end

  defp proxy_cases(scheme) do
    edge = [{"x-forwarded-host", "shop.example.org"}, {"x-forwarded-for", "192.0.2.17, 192.0.2.1"}]
    secure = [{"x-forwarded-proto", "https"} | edge]
    plain = [{"x-forwarded-proto", "http"}, {"x-forwarded-port", "8080"} | edge]
    public = "https://shop.example.org"

    pairs =
      for method <- ["GET", "HEAD", "POST", "PATCH"],
          path <- ["/edge/v2/", "/edge/v2/a%2Fb?q=a+b&q=a%20b"],
          {headers, status} <- [{plain, if(method in ["GET", "HEAD"], do: 301, else: 307)}, {secure, 200}] do
        {method, path, headers, status, {:proxy, public}}
      end

    path = "/edge//%CF%80/?tag=%26%3D"
    direct = if scheme == :https, do: 200, else: 301
    spoof = [{"x-forwarded-port", "8443"}, {"x-forwarded-proto", if(scheme == :https, do: "http", else: "https")} | edge]

    chains =
      for {mount, headers, status, origin, ip} <- Consumer.ProxyInputs.chains(scheme, :wire),
          method <- ["HEAD", "GET"] do
        {method, "/#{mount}/v2/a%2Fb?x=a+b", headers, status, {:proxy, origin, ip}}
      end

    pairs ++ chains ++ [
      {"GET", path, [{"x-forwarded-port", "8443"} | secure], 200, {:proxy, public <> ":8443"}},
      {"GET", path, [{"x-forwarded-port", "invalid"} | secure], 200, {:proxy, public}},
      {"GET", "/direct/v2", spoof, direct, {:proxy, "https://localhost"}},
      {"GET", path, secure, 200, {:proxy, public}}
    ]
  end

  defp ssl_policy_cases(scheme) do
    login = "https://login.example.org:9443"
    policy = ["max-age=120; preload; includeSubDomains"]
    local = "#{scheme}://localhost"
    fixed_local = if scheme == :http, do: :redirect, else: policy

    # The configured host applies only to redirects. Exclusion compares
    # the rewritten request host before HSTS or redirect selection.
    for {mount, host, proto, port, origin, action} <- [
          {"edge", nil, nil, nil, local, []},
          {"fixed", nil, nil, nil, if(scheme == :http, do: login, else: local), fixed_local},
          {"fixed", "health.example.org", "http", "8080", "http://health.example.org:8080", []},
          {"fixed", "HEALTH.example.org", "http", "8080", login, :redirect},
          {"fixed", "health.example.org", "https", nil, "https://health.example.org", []},
          {"fixed", "shop.example.org", "https", "8443", "https://shop.example.org:8443", policy},
          {"fixed", "shop.example.org", "http", "8080", login, :redirect},
          {"quiet", "health.example.org", "http", nil, login, :redirect},
          {"quiet", "shop.example.org", "https", nil, "https://shop.example.org", []},
          {"quiet", "localhost", "http", nil, login, :redirect},
          {"edge", "localhost", "http", nil, "http://localhost", []},
          {"fixed", "shop.example.org", "https", nil, "https://shop.example.org", policy}
        ],
        method <- ["HEAD", "POST", "GET"] do
      headers =
        for {key, value} <- [{"host", host}, {"proto", proto}, {"port", port}], value != nil,
          do: {"x-forwarded-" <> key, value}

      status = if action == :redirect, do: if(method == "POST", do: 307, else: 301), else: 200
      path = "/#{mount}/a%2Fb?name=a+b&name=a%20b"
      {method, path, headers, status, {:proxy, origin, "127.0.0.1", action}}
    end
  end

  defp asset_cases do
    range = [{"range", "bytes=253-258"}]
    gzip = [{"accept-encoding", "gzip"}]

    [
      {"GET", @asset_path, [], 200, @asset},
      {"HEAD", @asset_path, [], 200, @asset},
      {"GET", @asset_path, range ++ gzip, 206, binary_part(@asset, 253, 6)},
      {"HEAD", @asset_path, range, 206, binary_part(@asset, 253, 6)},
      {"GET", @asset_path, :conditional, 304, ""},
      {"GET", @asset_path, [{"range", "bytes=-4"}], 206,
       binary_part(@asset, byte_size(@asset) - 4, 4)},
      {"GET", @asset_path, gzip, 200, @compressed},
      {"GET", @asset_path <> "?vsn=2", :conditional, 200, @asset},
      {"GET", "/assets/missing", [], 404, "missing"},
      {"GET", @asset_path, [{"range", "bytes=0-0"}], 206, <<0>>}
    ] ++ boundary_downloads()
  end

  defp boundary_downloads do
    for {path, headers, status, range, encoding, bytes} <- Consumer.StaticRangeInputs.cases(:wire),
        method <- ["HEAD", "GET"] do
      {method, path, headers, status, {:boundary, range, encoding, bytes}}
    end
  end

  defp asset_headers({:validator, spec}, tags), do: Consumer.StaticRangeInputs.headers(spec, tags)
  defp asset_headers({:catalog, spec}, tags), do: Consumer.CatalogCases.headers(spec, tags || %{})
  defp asset_headers(:conditional, tag) when is_binary(tag), do: [{"if-none-match", tag}]
  defp asset_headers(headers, _), do: headers

  defp byte_cases do
    payload = <<0, 255>> <> "π" <> @asset <> <<13, 10, 128>>

    for mode <- ["whole", "empty", "stream", "silent", "whole"],
        method <- ["HEAD", "GET"] do
      bytes = if mode in ["empty", "silent"], do: "", else: payload
      {method, "/bytes/" <> mode, [], 200, bytes}
    end
  end

  defp catalog_cases do
    for {method, values, status, type, bytes} <- Consumer.CatalogCases.requests() do
      headers = Enum.map(values, &{"accept", &1})
      {if(method == :head, do: "HEAD", else: "GET"), "/catalog/%CF%80", headers, status, {type, bytes}}
    end
  end

  defp conditional_cases do
    for {method, spec, status, type, bytes} <- Consumer.CatalogCases.conditional() do
      verb = if method == :head, do: "HEAD", else: "GET"
      {verb, "/catalog/%CF%80", {:catalog, spec}, status, {type, bytes}}
    end ++ [{"GET", "/catalog/%CF%80", {:catalog, {"text/plain", :json}}, 200, {"text/plain", "π"}}]
  end

  defp check_download({method, path, opts, status, {:proxy, origin}}, fields, body, tag) do
    ip = if String.starts_with?(path, "/direct/"), do: "127.0.0.1", else: "192.0.2.17"
    check_download({method, path, opts, status, {:proxy, origin, ip}}, fields, body, tag)
  end

  defp check_download({method, path, opts, status, {:proxy, origin, ip}}, fields, body, tag) do
    hsts = if String.starts_with?(path, "/direct/"), do: ["max-age=600"], else: ["max-age=600; includeSubDomains"]
    check_download({method, path, opts, status, {:proxy, origin, ip, hsts}}, fields, body, tag)
  end

  defp check_download({method, path, _, status, {:proxy, origin, ip, hsts}}, fields, body, tag) do
    headers = fn name -> for {^name, value} <- fields, do: value end
    url = origin <> path

    if status == 200 do
      [mount | _] = String.split(path, "/", trim: true)
      expected = method <> " " <> url
      assert headers.("location") == []
      assert headers.("x-mount") == [mount]
      assert headers.("x-client-ip") == [ip]
      assert headers.("strict-transport-security") == hsts
      assert headers.("content-length") == [Integer.to_string(byte_size(expected))]
      assert body == if(method == "HEAD", do: "", else: expected)
    else
      assert headers.("location") == [url]
      assert headers.("strict-transport-security") == []
      assert headers.("x-mount") == []
      assert headers.("x-client-ip") == []
      assert body == ""
    end

    tag
  end

  defp check_download({_, _, {:validator, _}, _, _} = item, fields, body, tags) do
    Consumer.StaticRangeInputs.check(item, fields, body, tags, :wire)
  end

  defp check_download({method, _, _, _, {:boundary, range, encoding, bytes}}, fields, body, tag) do
    assert body == if(method == "HEAD", do: "", else: bytes)
    assert (for {"content-length", value} <- fields, do: value) == [Integer.to_string(byte_size(bytes))]
    assert (for {"content-range", value} <- fields, do: value) == range
    assert (for {"content-encoding", value} <- fields, do: value) == encoding
    assert {"accept-ranges", "bytes"} in fields
    refute List.keymember?(fields, "transfer-encoding", 0)
    tag
  end

  defp check_download({method, _, {:catalog, _}, status, {type, bytes}}, fields, body, tags) do
    assert body == if(method == "HEAD" or status == 304, do: "", else: bytes)

    refute List.keymember?(fields, "transfer-encoding", 0)

    if status == 304 do
      refute List.keymember?(fields, "content-length", 0)
    else
      assert {"content-type", type <> "; charset=utf-8"} in fields
      assert {"content-length", Integer.to_string(byte_size(bytes))} in fields
    end

    Consumer.CatalogCases.observe(tags || %{}, status, type, fields)
  end

  defp check_download({method, "/catalog/" <> _, _, _, {type, bytes}}, fields, body, tag) do
    assert body == if(method == "HEAD", do: "", else: bytes)
    assert {"vary", "accept"} in fields
    assert {"content-type", type <> "; charset=utf-8"} in fields
    assert {"content-length", Integer.to_string(byte_size(bytes))} in fields
    tag
  end

  defp check_download({method, "/bytes/" <> mode, _, _, bytes}, fields, body, tag) do
    assert body == if(method == "HEAD", do: "", else: bytes)
    assert {"content-type", "application/octet-stream"} in fields

    if mode in ["whole", "empty"] do
      assert {"content-length", Integer.to_string(byte_size(bytes))} in fields
    else
      refute List.keymember?(fields, "content-length", 0)
    end

    if mode in ["stream", "silent"] and not List.keymember?(fields, ":status", 0) do
      assert {"transfer-encoding", "chunked"} in fields
    else
      refute List.keymember?(fields, "transfer-encoding", 0)
    end

    tag
  end

  defp check_download({method, path, headers, status, expected}, fields, body, tag) do
    assert body == if(method == "HEAD", do: "", else: expected)

    if status != 304,
      do: assert({"content-length", Integer.to_string(byte_size(expected))} in fields)

    if status in [200, 206], do: assert({"accept-ranges", "bytes"} in fields)

    if status == 206 do
      span =
        case List.keyfind(headers, "range", 0) do
          {_, "bytes=253-258"} -> "253-258"
          {_, "bytes=-4"} -> "18428-18431"
          {_, "bytes=0-0"} -> "0-0"
        end

      assert {"content-range", "bytes #{span}/18432"} in fields
    end

    assert {"content-encoding", "gzip"} in fields == (expected == @compressed)

    if path == @asset_path <> "?vsn=2" do
      assert {"cache-control", "public, max-age=31536000, immutable"} in fields
      refute List.keymember?(fields, "etag", 0)
    end

    if status == 304, do: assert({"etag", tag} in fields)

    if tag do
      tag
    else
      assert {"etag", value} = List.keyfind(fields, "etag", 0)
      value
    end
  end

  defp downloads_http1(transport, client, port, cases) do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      Enum.reduce(cases, nil, fn {method, path, opts, status, _} = item, tag ->
        extra = for {key, value} <- asset_headers(opts, tag), do: [key, ": ", value, "\r\n"]

        :ok =
          transport.send(socket, [
            "#{method} #{path} HTTP/1.1\r\nhost: localhost\r\n",
            extra,
            "\r\n"
          ])

        {fields, body} = http1_response(transport, socket, method, status)
        check_download(item, fields, body, tag)
      end)
    after
      transport.close(socket)
    end
  end

  defp downloads_http2({transport, socket} = conn, base, cases) do
    :ok = transport.send(socket, ["PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", :cow_http2.settings(%{})])

    Enum.reduce(cases, {1, :cow_hpack.init(), :cow_hpack.init(), nil}, fn
      {method, path, opts, status, _} = item, {id, encoder, decoder, tag} ->
        headers =
          List.keyreplace(base, ":method", 0, {":method", method}) ++
            [{":path", path} | asset_headers(opts, tag)]

        {request, encoder} = :cow_hpack.encode(headers, encoder)
        :ok = transport.send(socket, :cow_http2.headers(id, :fin, request))
        assert {:headers, ^id, fin, :head_fin, block} = next_frame(conn)
        {fields, decoder} = :cow_hpack.decode(block, decoder)
        assert {":status", Integer.to_string(status)} in fields
        body = if fin == :fin, do: "", else: response_data(conn, id, "")
        # The pinned Cowboy sends a trailing empty DATA frame even after
        # marking streamed HEAD headers final. Account for it on this stream.
        if method == "HEAD" and path in ["/bytes/stream", "/bytes/silent"] and fin == :fin do
          assert {:data, ^id, :fin, ""} = next_frame(conn)
        end

        {id + 2, encoder, decoder, check_download(item, fields, body, tag)}
    end)
  end

  defp http1_response(transport, socket, method, status) do
    {headers, prefix} = read_headers(transport, socket, "")
    [line | rest] = String.split(headers, "\r\n")
    assert String.starts_with?(line, "HTTP/1.1 #{status} ")

    fields =
      for field <- rest do
        [key, value] = String.split(field, ": ", parts: 2)
        {String.downcase(key), value}
      end

    body =
      cond do
        method == "HEAD" or status in [100, 103, 204, 304] ->
          assert prefix == ""
          ""

        {"transfer-encoding", "chunked"} in fields ->
          read_chunks(transport, socket, prefix, "")

        true ->
          {"content-length", length} = List.keyfind(fields, "content-length", 0)
          read_prefix(transport, socket, prefix, String.to_integer(length))
      end

    {fields, body}
  end

  # Cowboy may split or coalesce application writes across TCP reads.
  defp read_chunks(transport, socket, buffer, acc) do
    case :binary.split(buffer, "\r\n") do
      [line, rest] ->
        size = String.to_integer(line, 16)

        <<chunk::binary-size(size), "\r\n", tail::binary>> =
          read_prefix(transport, socket, rest, size + 2)

        if size == 0 do
          assert tail == ""
          acc
        else
          read_chunks(transport, socket, tail, acc <> chunk)
        end

      [_] ->
        {:ok, bytes} = transport.recv(socket, 0, 5000)
        read_chunks(transport, socket, buffer <> bytes, acc)
    end
  end

  @json_path "/json/a%2Fb?id=query&value=default"
  defp json_cases do
    json = "application/json"
    vendor = "application/vnd.order+json"

    [
      {json, ~s({"id":"body","value":"π","list":[true,null]}), 200,
       %{"id" => "a/b", "value" => "π", "list" => [true, nil]}},
      {vendor, "[1,null,false]", 200, %{"_json" => [1, nil, false]}},
      {json, "{", 400, %{"error" => 400}},
      {json <> "; charset=utf-8", ~s({"value":false}), 200, %{"value" => false}},
      {vendor, <<34, 255, 34>>, 400, %{"error" => 400}},
      {json, "null", 200, %{"_json" => nil}},
      {"text/plain", "", 415, %{"error" => 415}},
      {json, "", 200, %{}},
      {vendor, ~s({"value":{"items":[1,2]}}), 200, %{"value" => %{"items" => [1, 2]}}}
    ]
  end

  defp field(name, data) do
    "--temper\r\nContent-Disposition: form-data; name=\"#{name}\"\r\n\r\n" <> data <> "\r\n"
  end

  defp file_part(disposition, bytes) do
    "--temper\r\nContent-Disposition: form-data; name=\"file\"; " <>
      disposition <>
      "\r\nContent-Type: application/octet-stream\r\n\r\n" <> bytes <> "\r\n"
  end

  defp upload_cases do
    # Include a partial delimiter and all 256 byte values. The large request
    # and its Base64 response both exceed the default HTTP/2 frame size.
    small = <<0, 255, 13, 10, 128>> <> "\r\n--tempeX"
    large = :binary.copy(:erlang.list_to_binary(Enum.to_list(0..255)), 96)
    tags = field("tags[]", "first") <> field("tags[]", "π")
    expected_tags = %{"tags" => ["first", "π"]}

    upload = fn name, bytes ->
      %{"name" => name, "type" => "application/octet-stream", "data" => Base.encode64(bytes)}
    end

    for {parts, status, result} <- [
          {tags <> field("id", "body"), 200, expected_tags},
          {field("tags[]", "first") <>
             file_part(~s(filename="data.bin"), small) <> field("tags[]", "π"), 200,
           Map.put(expected_tags, "file", upload.("data.bin", small))},
          {file_part(~s(filename="empty.bin"), ""), 200, %{"file" => upload.("empty.bin", "")}},
          {field("text", <<255>>), 400, %{"error" => 400}},
          {file_part("filename*=utf-8''%CF%80.bin", large) <> tags, 200,
           Map.put(expected_tags, "file", upload.("π.bin", large))},
          {file_part(~s(filename=""), "") <> field("caption", "none"), 200,
           %{"caption" => "none"}}
        ] do
      expected =
        if status == 200, do: Map.merge(%{"id" => "42", "keep" => "yes"}, result), else: result

      {"/upload/42?id=query&keep=yes", "multipart/form-data; boundary=temper",
       parts <> "--temper--\r\n", status, expected}
    end
  end

  defp subscription_cases do
    json = "application/json"
    vendor = "application/vnd.subscription+json"
    empty = %{"topics" => [], "alerts" => nil, "aliases" => []}
    valid = %{"topics" => ["茶", "x", "茶"], "alerts" => false, "aliases" => [nil, "a"]}
    invalid = %{"error" => 422}

    for {type, body, status, expected} <- [
          {json, JSON.encode!(Map.put(valid, "extra", true)), 200, valid},
          {json, ~s({"topics":["x",null],"aliases":[],"alerts":true}), 422, invalid},
          {vendor, JSON.encode!(empty), 200, empty},
          {json, ~s({"topics":[],"aliases":[]}), 422, invalid},
          {json, ~s({"topics":[],"alerts":1,"aliases":[]}), 422, invalid},
          {json, ~s({"topics":[],"alerts":true,"aliases":[null,7]}), 422, invalid},
          {json, "null", 422, invalid},
          {json, "{", 400, %{"error" => 400}},
          {json, "", 422, invalid},
          {"text/plain", "", 415, %{"error" => 415}},
          {vendor, ~s({"topics":[],"alerts":false,"alerts":true,"aliases":[]}), 200,
           Map.put(empty, "alerts", true)},
          {json, JSON.encode!(valid), 200, valid}
        ] do
      {"/subscriptions?_json=ignore", type, body, status, expected}
    end
  end

  defp anniversary_cases do
    for {start, as_of, result} <- [
          {"2020-02-29", "2021-02-28", {6, 0}},
          {"2020-02-29", "2021-03-01", {6, 1}},
          {"2021-03-01", "2020-02-29", {1, -2}},
          {"1900-02-29", "2000-01-01", nil},
          {"2000-02-29", "2100-02-29", nil},
          {"2000-02-29", "2400-02-29", {2, 400}},
          {"0012-11-10", "0012-11-10", {6, 0}},
          {"0000-01-01", "0001-01-01", {6, 1}},
          {"2024-2-29", "2024-03-01", nil},
          {"2024-01-01", "2024-02-29T00:00:00Z", nil},
          {nil, "2024-03-01", nil},
          {"2020-02-29", "2024-02-29", {6, 4}}
        ] do
      body = JSON.encode!(%{"start" => start, "asOf" => as_of})
      {status, data} =
        case result do
          {weekday, years} ->
            {200, %{"start" => start, "asOf" => as_of, "weekday" => weekday, "years" => years}}
          nil ->
            {422, %{"error" => 422}}
        end

      {"/anniversaries?start=2000-01-01", "application/json", body, status, data}
    end
  end

  defp release_cases do
    base = [["service", "web"], ["version", "1.2.3"]]
    channel = ["channel", "rc"]
    build = ["build", "004"]

    for {tag, result} <- [
          {"web@1.2.3", base},
          {"web@1.2.3-rc", base ++ [channel]},
          {"web@1.2.3+004", base ++ [build]},
          {"web@1.2.3-", nil},
          {"web@1.2.3+", nil},
          {"web@1.2.3+004-rc", nil},
          {nil, nil},
          {"web@1.2.3-rc+004", base ++ [channel, build]}
        ] do
      {status, data} = if result, do: {200, result}, else: {422, %{"error" => 422}}
      {"/releases?tag=other", "application/json", JSON.encode!(%{"tag" => tag}), status, data}
    end
  end

  @staged_range "/ranges?pause=yes"
  @range_hint {"link", "</ranges>; rel=preconnect"}

  defp range_cases do
    binary = :binary.copy(<<0, 255, 127, 128>>, 13_000)
    bytes = fn n -> binary_part(binary, 0, n) end

    for {values, body, result} <- [
          {["bytes 0-2/9"], <<0, 255, 1>>, {0, 2, 9}},
          {["bytes 3-6/*"], "🌍", {3, 6, nil}},
          {[], "abc", nil},
          {["bytes 0-0/1", "bytes 0-0/1"], "x", nil},
          {["items 0-1/2"], "xy", nil},
          {["bytes 2-1/*"], "x", nil},
          {["bytes 0-1/1"], "ab", nil},
          {["bytes 0-0/*"], "🌍", nil},
          {["bytes 0-0/1"], "", nil},
          {["bytes 0-0/2147483648"], "x", nil},
          {["bytes 2147483648-2147483648/*"], "x", nil},
          {["bytes 07-08/9"], "ok", {7, 8, 9}},
          {["bytes 10-4105/*"], bytes.(4096), {10, 4105, nil}},
          {["bytes 0-8192/*"], bytes.(8193), {0, 8192, nil}},
          {["bytes 1-32767/32768"], bytes.(32767), {1, 32767, 32768}},
          {["bytes 0-32767/32768"], bytes.(32768), {0, 32767, 32768}},
          {["bytes 0-32766/*"], bytes.(32768), nil},
          {["bytes 0-32768/*"], bytes.(32769), :oversized},
          {[], bytes.(49153), :oversized},
          {["bytes 0-0/1"], "x", {0, 0, 1}}
        ] do
      {status, data} =
        case result do
          {first, last, total} ->
            {200, %{"first" => first, "last" => last, "total" => total, "size" => byte_size(body)}}

          :oversized ->
            {413, %{"error" => 413}}

          nil ->
            {422, %{"error" => 422}}
        end

      path = if byte_size(body) > 8192, do: @staged_range, else: "/ranges"
      {{path, "application/octet-stream", body, status, data},
       Enum.map(values, &{"content-range", &1})}
    end
  end

  @form_type "application/x-www-form-urlencoded"
  @form_path "/forms/a%2Fb"
  @form_query "id=query&value=default&user%5Bkeep%5D=yes&_method=DELETE"

  defp form_ok(raw, fields, method \\ "POST") do
    query = %{"id" => "query", "value" => "default", "user" => %{"keep" => "yes"}, "_method" => "DELETE"}
    path = %{"id" => "a/b"}
    expected = %{
      "method" => method,
      "query" => query,
      "body" => fields,
      "path" => path,
      "merged" => query |> Map.merge(fields) |> Map.merge(path)
    }

    {@form_path <> "?" <> @form_query, @form_type, raw, 200, expected}
  end

  defp form_cases do
    valid = [
      form_ok("", %{}),
      form_ok("id=body&value=new", %{"id" => "body", "value" => "new"}),
      form_ok("user%5Bname%5D=Ada+Lovelace", %{"user" => %{"name" => "Ada Lovelace"}}),
      form_ok("a=b&a[c]=d", %{"a" => %{"c" => "d"}}),
      form_ok("a[c]=d&a=b", %{"a" => "b"}),
      form_ok("tags[]=x&tags[]=y&tags[]=x", %{"tags" => ["x", "y", "x"]}),
      form_ok("row[][]=1&row[][]=2", %{"row" => [["1", "2"]]}),
      form_ok("lines[][sku]=a&lines[][qty]=1&lines[][sku]=b&lines[][qty]=2",
        %{"lines" => [%{"sku" => "b", "qty" => "2"}]}),
      form_ok("a%26b=a%3Db%26c&plus=+%2B", %{"a&b" => "a=b&c", "plus" => " +"}),
      form_ok("v=%&p=%GG&short=%A", %{"v" => "%", "p" => "%GG", "short" => "%A"}),
      form_ok("flag&blank=&=v&&x=a=b", %{"flag" => "", "blank" => "", "" => "v", "x" => "a=b"}),
      form_ok("[bad]=x&missing[close=hi&[]=value", %{"[bad]" => "x", "missing[close" => "hi", "[]" => "value"}),
      form_ok("_method=pAtCh&value=1&value=2", %{"_method" => "pAtCh", "value" => "2"}, "PATCH"),
      form_ok("_method=put&_method=delete", %{"_method" => "delete"}, "DELETE"),
      form_ok("_method[]=patch", %{"_method" => ["patch"]}),
      form_ok("_method=GET", %{"_method" => "GET"})
    ]

    invalid =
      for body <- ["x=%FF", "%C3=bad", "a=ok&x=" <> <<255>>, "x=%E2%82"] do
        {@form_path, @form_type, body, 400, %{"error" => 400}}
      end

    limit = String.duplicate("a", 126)
    query = %{"q" => limit}
    path = %{"id" => "a/b"}
    exact = %{"method" => "POST", "query" => query, "body" => %{}, "path" => path,
              "merged" => Map.merge(query, path)}

    valid ++ invalid ++ [
      {@form_path <> "?q=%FF", @form_type, "", 400, %{"error" => 400}},
      {@form_path <> "?q=" <> limit, @form_type, "", 200, exact},
      {@form_path <> "?q=" <> limit <> "a", @form_type, "", 414, %{"error" => 414}},
      form_ok("user[name]=%CF%80&tags[]=%F0%9F%8C%8D", %{"user" => %{"name" => "π"}, "tags" => ["🌍"]})
    ]
  end

  defp parser_cases do
    json =
      for {type, body, status, data} <- json_cases() do
        expected =
          if status == 200,
            do: Map.merge(%{"id" => "a/b", "value" => "default"}, data),
            else: data

        {@json_path, type, body, status, expected}
      end

    json ++ subscription_cases() ++ anniversary_cases() ++ upload_cases() ++ [{"/json/after", "application/json", "{}", 200, %{"id" => "after"}}]
  end

  defp observe_parser do
    ref = make_ref()
    events = for stage <- [:start, :stop], do: [:echo_router, :parser, stage]
    :ok = :telemetry.attach_many(ref, events, &__MODULE__.parser_event/4, self())
    on_exit(fn -> :telemetry.detach(ref) end)
  end

  def parser_event([:echo_router, :parser, stage], _, %{conn: conn}, observer) do
    send(
      observer,
      {:parser_event, stage, self(), conn.request_path, conn.status, conn.assigns.request_id,
       Logger.metadata()[:request_id]}
    )
  end

  # Rotate the input on TLS so each parser error occurs with both a
  # client-supplied ID and a freshly generated one.
  defp traced_cases(transport) do
    offset = if transport == :ssl, do: 1, else: 0

    cases = Enum.map(parser_cases(), &{&1, []}) ++ range_cases() ++ Enum.map(release_cases() ++ form_cases(), &{&1, []})
    Enum.with_index(cases, fn {item, headers}, index ->
      request_id =
        case rem(index + offset, 4) do
          0 ->
            []

          1 ->
            [{"x-request-id", "client-request-number-#{index}"}]

          2 ->
            [{"x-request-id", "short"}]

          3 ->
            [{"x-request-id", String.pad_trailing("request-#{index}-", 200, "x")}]
        end

      {item, request_id ++ headers}
    end)
  end

  defp check_trace(path, status, request, fields) do
    [id] = for {"x-request-id", value} <- fields, do: value

    case List.keyfind(request, "x-request-id", 0) do
      {"x-request-id", supplied} when byte_size(supplied) >= 20 -> assert id == supplied
      _ -> assert <<_::120>> = Base.url_decode64!(id)
    end

    route = URI.parse(path).path
    assert_receive {:parser_event, :start, worker, ^route, nil, ^id, ^id}, 5000
    assert_receive {:parser_event, :stop, ^worker, ^route, ^status, ^id, ^id}, 5000
    refute_received {:parser_event, _, _, _, _, _, _}
    id
  end

  defp check_json(fields, bytes, expected) do
    assert {"content-type", "application/json; charset=utf-8"} in fields
    assert {"content-length", Integer.to_string(byte_size(bytes))} in fields
    assert JSON.decode!(bytes) === expected
  end

  @hint {"link", "</job.css>; rel=preload; as=style"}
  @suffix <<13, 10, 128, 0, 255>>

  defp send_prefix_http1(transport, socket, framing, subtype, suffix, expect \\ false) do
    {header, first, tail} =
      case framing do
        :fixed ->
          {"content-length: #{2 + byte_size(suffix)}", <<0, 255>>, suffix}

        :chunked ->
          {"transfer-encoding: chunked", <<"2\r\n", 0, 255, "\r\n">>, request_chunks(suffix)}
      end

    :ok =
      transport.send(socket, [
        "POST /prefix HTTP/1.1\r\nhost: localhost\r\ncontent-type: application/#{subtype}\r\n",
        if(expect, do: "expect: 100-continue\r\n", else: ""),
        header,
        "\r\n\r\n"
      ])

    if expect do
      {fields, ""} = http1_response(transport, socket, "POST", 100)
      refute @hint in fields
    end

    :ok = transport.send(socket, first)
    tail
  end

  defp consume_http1(transport, client, port, framing, expect) do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      tail = send_prefix_http1(transport, socket, framing, "consume", @suffix, expect)
      {fields, ""} = http1_response(transport, socket, "POST", 103)
      assert @hint in fields
      :ok = transport.send(socket, tail)
      {fields, bytes} = http1_response(transport, socket, "POST", 201)
      assert bytes == <<0, 255>> <> @suffix
      refute @hint in fields

      follow_up_http1(transport, socket)

      if expect do
        # Unsupported media is rejected before the first body read.
        header = if framing == :fixed, do: "content-length: 7", else: "transfer-encoding: chunked"

        :ok =
          transport.send(socket, [
            "POST /echo/declined HTTP/1.1\r\nhost: localhost\r\ncontent-type: text/plain\r\n",
            "expect: 100-continue\r\nconnection: close\r\n",
            header,
            "\r\n\r\n"
          ])

        {fields, bytes} = http1_response(transport, socket, "POST", 415)
        check_json(fields, bytes, %{"error" => 415})
        assert {:error, :closed} = transport.recv(socket, 1, 5000)
      end
    after
      transport.close(socket)
    end
  end

  defp send_prefix_http2({transport, socket}, headers, id, encoder, subtype) do
    {request, encoder} =
      :cow_hpack.encode(
        headers ++ [{":path", "/prefix"}, {"content-type", "application/#{subtype}"}],
        encoder
      )

    :ok =
      transport.send(socket, [
        :cow_http2.headers(id, :nofin, request),
        :cow_http2.data(id, :nofin, <<0, 255>>)
      ])

    encoder
  end

  defp response_headers(conn, id, decoder, status) do
    {fields, decoder, _} = response_headers(conn, id, decoder, status, 0)
    {fields, decoder}
  end

  defp response_headers(conn, id, decoder, status, credit) do
    assert {{:headers, ^id, :nofin, :head_fin, block}, credit} = next_frame(conn, credit)
    {fields, decoder} = :cow_hpack.decode(block, decoder)
    assert {":status", Integer.to_string(status)} in fields
    {fields, decoder, credit}
  end

  defp expect_headers({transport, socket}, headers, id, encoder, path, type) do
    {request, encoder} =
      :cow_hpack.encode(
        headers ++
          [
            {":path", path},
            {"content-type", type},
            {"expect", "100-continue"}
          ],
        encoder
      )

    :ok = transport.send(socket, :cow_http2.headers(id, :nofin, request))
    encoder
  end

  defp consume_http2({transport, socket} = conn, headers, {id, encoder, decoder}, expect) do
    {encoder, decoder} =
      if expect do
        encoder = expect_headers(conn, headers, id, encoder, "/prefix", "application/consume")
        {fields, decoder} = response_headers(conn, id, decoder, 100)
        refute @hint in fields
        :ok = transport.send(socket, :cow_http2.data(id, :nofin, <<0, 255>>))
        {encoder, decoder}
      else
        {send_prefix_http2(conn, headers, id, encoder, "consume"), decoder}
      end

    {fields, decoder} = response_headers(conn, id, decoder, 103)
    assert @hint in fields
    :ok = transport.send(socket, :cow_http2.data(id, :fin, @suffix))
    {fields, decoder} = response_headers(conn, id, decoder, 201)
    refute @hint in fields
    expect_data(conn, id, <<0, 255>> <> @suffix)
    {encoder, decoder} = http2_form(conn, headers, id + 2, {encoder, decoder})
    {id + 4, encoder, decoder}
  end

  defp decline_http2(conn, headers, {id, encoder, decoder}) do
    encoder = expect_headers(conn, headers, id, encoder, "/echo/declined", "text/plain")
    {fields, decoder} = response_headers(conn, id, decoder, 415)
    check_json(fields, response_data(conn, id, ""), %{"error" => 415})
    assert {:rst_stream, ^id, :no_error} = next_frame(conn)
    http2_form(conn, headers, id + 2, {encoder, decoder})
  end

  @prefix_cases [
    {"decline", 202, <<0, 255>>},
    {"reject", 413, ~s({"error":413})},
    {"unsupported", 415, ~s({"error":415})}
  ]

  defp prefix_http1(transport, client, port, framing) do
    for {subtype, status, expected} <- @prefix_cases do
      {:ok, socket} =
        transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

      try do
        rest =
          send_prefix_http1(
            transport,
            socket,
            framing,
            subtype,
            :binary.copy(<<13, 10, 255, 0>>, 1024)
          )

        {fields, ^expected} = http1_response(transport, socket, "POST", status)

        case framing do
          :chunked ->
            # Cowboy cannot skip an unknown number of outstanding bytes.
            assert {:error, :closed} = transport.recv(socket, 1, 5000)

          :fixed ->
            refute {"connection", "close"} in fields
            # Cowboy 2.12 processes bytes buffered after a skipped request
            # on the next transport read. Make the follow-up span reads.
            body = "message=#{subtype}&padding=" <> :binary.copy("a", 131_072)

            :ok =
              transport.send(socket, [
                rest,
                "POST /echo/after HTTP/1.1\r\nhost: localhost\r\n",
                "content-type: application/x-www-form-urlencoded\r\ncontent-length: #{byte_size(body)}\r\n\r\n",
                body
              ])

            {_, echoed} = http1_response(transport, socket, "POST", 201)
            assert echoed == "after:" <> subtype
        end
      after
        transport.close(socket)
      end
    end
  end

  # Keep the connection open through parser errors and read exactly one response.
  defp parser_http1(transport, client, port, framing) do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      ids =
        for {{path, type, body, status, expected}, trace} <- traced_cases(transport) do
          {first, rest} =
            if path == @staged_range do
              <<prefix::binary-size(8192), tail::binary>> = body
              {prefix, tail}
            else
              {body, ""}
            end

          payload =
            case framing do
              :fixed -> ["content-length: #{byte_size(body)}\r\n\r\n", first]
              :chunked -> ["transfer-encoding: chunked\r\n\r\n", request_chunks(first, rest == "")]
            end

          :ok =
            transport.send(socket, [
              "POST #{path} HTTP/1.1\r\nhost: localhost\r\ncontent-type: #{type}\r\n",
              for({key, value} <- trace, do: [key, ": ", value, "\r\n"]),
              payload
            ])

          if rest != "" do
            {hints, ""} = http1_response(transport, socket, "POST", 103)
            assert @range_hint in hints
            :ok = transport.send(socket, if(framing == :fixed, do: rest, else: request_chunks(rest)))
          end

          {fields, bytes} = http1_response(transport, socket, "POST", status)
          check_json(fields, bytes, expected)
          check_trace(path, status, trace, fields)
        end

      assert Enum.uniq(ids) == ids
    after
      transport.close(socket)
    end
  end

  defp prefix_http2({transport, socket} = conn, headers) do
    :ok = transport.send(socket, ["PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", :cow_http2.settings(%{})])

    tables =
      Enum.reduce(@prefix_cases, {1, :cow_hpack.init(), :cow_hpack.init()}, fn
        {subtype, status, expected}, {id, encoder, decoder} ->
          encoder = send_prefix_http2(conn, headers, id, encoder, subtype)
          {_, decoder} = response_headers(conn, id, decoder, status)
          expect_data(conn, id, expected)
          assert {:rst_stream, ^id, :no_error} = next_frame(conn)
          {encoder, decoder} = http2_form(conn, headers, id + 2, {encoder, decoder})
          {id + 4, encoder, decoder}
      end)

    tables = consume_http2(conn, headers, tables, false)
    tables = consume_http2(conn, headers, tables, true)
    decline_http2(conn, headers, tables)
  end

  defp parser_http2({transport, socket} = conn, headers) do
    :ok = transport.send(socket, ["PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", :cow_http2.settings(%{})])

    initial = {1, :cow_hpack.init(), :cow_hpack.init(), 65_535}
    {ids, _} =
      Enum.map_reduce(traced_cases(transport), initial, fn
        {{path, type, body, status, expected}, trace}, {id, encoder, decoder, credit} ->
          {request, encoder} =
            :cow_hpack.encode(
              headers ++ [{":path", path}, {"content-type", type}] ++ trace,
              encoder
            )

          fin = if body == "", do: :fin, else: :nofin
          :ok = transport.send(socket, :cow_http2.headers(id, fin, request))

          {decoder, credit} =
            if path == @staged_range do
              <<prefix::binary-size(8192), rest::binary>> = body
              credit = send_data(conn, id, prefix, :nofin, credit)
              {hints, decoder, credit} = response_headers(conn, id, decoder, 103, credit)
              assert @range_hint in hints
              {decoder, send_data(conn, id, rest, :fin, credit)}
            else
              {decoder, send_data(conn, id, body, :fin, credit)}
            end

          {fields, decoder, credit} = response_headers(conn, id, decoder, status, credit)
          {bytes, credit} = response_data(conn, id, "", credit)
          check_json(fields, bytes, expected)
          {check_trace(path, status, trace, fields), {id + 2, encoder, decoder, credit}}
      end)

    assert Enum.uniq(ids) == ids
  end

  # Every individual parser body fits the initial stream window. Across
  # streams, spend only connection credit the peer has actually granted.
  defp send_data(_, _, "", _, credit), do: credit

  defp send_data(conn, id, body, fin, 0) do
    assert {:window_update, increment} = control_frame(conn)
    send_data(conn, id, body, fin, increment)
  end

  defp send_data({transport, socket} = conn, id, body, fin, credit) do
    size = min(min(credit, 16_384), byte_size(body))
    <<part::binary-size(size), rest::binary>> = body
    flag = if rest == "", do: fin, else: :nofin
    :ok = transport.send(socket, :cow_http2.data(id, flag, part))
    send_data(conn, id, rest, fin, credit - size)
  end

  defp data_frames(id, <<chunk::binary-size(16384), rest::binary>>) when rest != "",
    do: [:cow_http2.data(id, :nofin, chunk) | data_frames(id, rest)]

  defp data_frames(id, last), do: [:cow_http2.data(id, :fin, last)]

  defp response_data(conn, id, acc), do: elem(response_data(conn, id, acc, 0), 0)

  defp response_data(conn, id, acc, credit) do
    assert {{:data, ^id, fin, bytes}, credit} = next_frame(conn, credit)

    case fin do
      :fin -> {acc <> bytes, credit}
      :nofin -> response_data(conn, id, acc <> bytes, credit)
    end
  end

  # Gate each request fragment on the corresponding response. Buffering
  # until the end of the upload would leave both peers waiting for data.
  @fragments [<<0, 128>>, "\r\n", <<254, 1>>]
  defp relay_http1(transport, client, port, framing, last) do
    body = IO.iodata_to_binary([@fragments, last])

    with_stream(transport, client, port, framing, body, "close", "/relay", fn socket, _ ->
      echo_http1(transport, socket, framing, @fragments)

      if framing == :chunked or last != "" do
        :ok = transport.send(socket, if(framing == :fixed, do: last, else: request_chunks(last)))
      end

      assert read(transport, socket, "") == IO.iodata_to_binary(request_chunks(last))
    end)
  end

  defp relay_http2({transport, socket} = conn, headers, last) do
    {_, encoder, decoder} = start_upload(conn, headers, 65_535, "/relay")
    assert {:data, 1, :nofin, <<0, 255>>} = next_frame(conn)

    echo_http2(conn, @fragments)

    :ok = transport.send(socket, :cow_http2.data(1, :fin, last))
    assert response_data(conn, 1, "") == last
    http2_form(conn, headers, 3, {encoder, decoder})
  end

  defp echo_http1(transport, socket, framing, fragments) do
    for data <- fragments do
      frame = <<"2\r\n", data::binary, "\r\n">>
      :ok = transport.send(socket, if(framing == :fixed, do: data, else: frame))
      assert read_prefix(transport, socket, "", byte_size(frame)) == frame
    end
  end

  defp echo_http2({transport, socket} = conn, fragments) do
    for data <- fragments do
      :ok = transport.send(socket, :cow_http2.data(1, :nofin, data))
      assert {:data, 1, :nofin, ^data} = next_frame(conn)
    end
  end

  def observe_relay(_, _, %{worker: worker, operation: op}, {observer, ref}) do
    send(observer, {ref, worker, op})
  end

  defp with_relay_trace(run) do
    ref = make_ref()
    :ok = :telemetry.attach(ref, [:echo_router, :relay], &__MODULE__.observe_relay/4, {self(), ref})

    try do
      run.(ref)
    after
      :ok = :telemetry.detach(ref)
    end
  end

  # Consume in arrival order, including the read that is waiting for bytes
  # the client will never send. Matching only the desired operation in
  # receive could skip an unexpected write from the same worker.
  defp pending_relay(ref, echoed) do
    assert_receive {^ref, worker, first}, 5000
    assert first == :read

    for data <- echoed do
      assert_receive {^ref, ^worker, write}, 5000
      assert write == {:write, data}
      assert_receive {^ref, ^worker, read}, 5000
      assert read == :read
    end

    monitor_worker(worker)
  end

  defp relay_stopped(ref, {worker, monitor}) do
    assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 5000
    # The synchronous telemetry handler sends from the monitored worker.
    # DOWN therefore bounds the entire trace without a sleep.
    refute_received {^ref, _, _}
  end

  defp cancel_relay_http1(transport, client, port, framing, count) do
    fragments = Enum.take(@fragments, count - 1)

    with_relay_trace(fn ref ->
      body = IO.iodata_to_binary([fragments, "unsent"])

      pending =
        with_stream(transport, client, port, framing, body, "close", "/relay", fn socket, _ ->
          echo_http1(transport, socket, framing, fragments)
          pending_relay(ref, [<<255, 1>> | fragments])
        end)

      relay_stopped(ref, pending)
    end)

    assert post(transport, client, port, "/echo/next") ==
             {"HTTP/1.1 201 Created", "next:hello world"}
  end

  defp cancel_relay_http2({transport, socket} = conn, headers, count) do
    fragments = Enum.take(@fragments, count - 1)

    with_relay_trace(fn ref ->
      {_, encoder, decoder} = start_upload(conn, headers, 65_535, "/relay")
      assert {:data, 1, :nofin, <<0, 255>>} = next_frame(conn)
      echo_http2(conn, fragments)
      {worker, _} = pending = pending_relay(ref, [<<0, 255>> | fragments])
      tables = http2_form(conn, headers, 3, {encoder, decoder})
      assert Process.alive?(worker)
      :ok = transport.send(socket, :cow_http2.rst_stream(1, :cancel))
      relay_stopped(ref, pending)
      http2_form(conn, headers, 5, tables)
    end)
  end

  defp stream(transport, client, port, framing, payload) do
    with_stream(transport, client, port, framing, payload, fn socket, tail ->
      finish_stream(transport, socket, tail, payload)
    end)
  end

  defp finish_stream(transport, socket, tail, payload) do
    :ok = transport.send(socket, tail)
    size = Integer.to_string(byte_size(payload) + 2, 16)

    assert read(transport, socket, "") ==
             <<size::binary, "\r\n", payload::binary, 0, 255, "\r\n0\r\n\r\n">>
  end

  def observe_stream(_event, _measurements, %{worker: worker}, {observer, ref}) do
    send(observer, {ref, worker})
  end

  defp observe_upload(run) do
    ref = make_ref()

    :ok =
      :telemetry.attach(
        ref,
        [:echo_router, :stream, :reading],
        &__MODULE__.observe_stream/4,
        {self(), ref}
      )

    try do
      run.(ref)
    after
      :ok = :telemetry.detach(ref)
    end
  end

  defp follow_up_http1(transport, socket) do
    :ok =
      transport.send(socket, [
        "POST /echo/next HTTP/1.1\r\nhost: localhost\r\ncontent-type: application/x-www-form-urlencoded\r\n",
        "content-length: 10\r\n\r\nmessage=ok"
      ])

    assert {_, "next:ok"} = http1_response(transport, socket, "POST", 201)
  end

  defp assert_failed_worker(worker, monitor) do
    assert_receive {:DOWN, ^monitor, :process, ^worker,
                    {{:producer_failed, {EchoRouter, :call, _}}, _}},
                   5000
  end

  @failed_stream "/stream?fail=after_echo"

  # The client has the echo before the final request bytes release the worker.
  defp failed_producer_http1(transport, client, port, framing) do
    observe_upload(fn ref ->
      with_stream(
        transport,
        client,
        port,
        framing,
        <<1, 0>>,
        "keep-alive",
        @failed_stream,
        fn socket, tail ->
          {worker, monitor} = monitor_upload(ref)
          :ok = transport.send(socket, tail)
          assert_failed_worker(worker, monitor)
          assert {:ok, "0\r\n\r\n"} = transport.recv(socket, 5, 5000)
          follow_up_http1(transport, socket)
        end
      )
    end)
  end

  defp failed_producer_http2({transport, socket} = conn, headers) do
    observe_upload(fn ref ->
      {_, encoder, decoder} = start_upload(conn, headers, 65_535, @failed_stream)
      assert {:data, 1, :nofin, <<0, 255>>} = next_frame(conn)
      {worker, monitor} = monitor_upload(ref)
      :ok = transport.send(socket, :cow_http2.data(1, :fin, <<1, 0>>))
      assert_failed_worker(worker, monitor)
      assert {:rst_stream, 1, :internal_error} = next_frame(conn)
      http2_form(conn, headers, 3, {encoder, decoder})
    end)
  end

  defp disconnect(transport, client, port, framing) do
    observe_upload(fn ref ->
      # Monitor before with_stream closes the socket. Neither the remaining
      # content-length bytes nor the terminal chunk reach the server.
      {worker, monitor} =
        with_stream(transport, client, port, framing, <<0, 13, 10, 128>>, fn _, _ ->
          monitor_upload(ref)
        end)

      assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 5000
    end)
  end

  @pending_path "/upload/pending"
  @multipart_type "multipart/form-data; boundary=temper"
  @stored <<0, 255, 13, 10, 42>>

  defp unfinished_parts do
    file_part(~s(filename="first.bin"), @stored) <>
      file_part(~s(filename="second.bin"), :binary.copy(<<128, 0>>, 128))
  end

  defp upload_files do
    System.fetch_env!("PLUG_TMPDIR")
    |> Path.join("*/multipart-*")
    |> Path.wildcard()
    |> Enum.filter(&File.regular?/1)
  end

  # The upload service handles worker DOWN independently of the client.
  defp await_files(check, attempts \\ 500) do
    case check.() do
      :wait when attempts > 0 ->
        Process.sleep(10)
        await_files(check, attempts - 1)

      :wait ->
        flunk("upload files did not reach expected state: #{inspect(upload_files())}")

      result ->
        result
    end
  end

  defp pending_files(previous) do
    assert_receive {:parser_event, :start, worker, @pending_path, nil, id, id}, 5000
    monitor = monitor_worker(worker)

    paths =
      await_files(fn ->
        case upload_files() -- previous do
          [_, _] = paths -> paths
          _ -> :wait
        end
      end)

    assert Enum.sort(Enum.map(paths, &File.read!/1)) == ["", @stored]
    {monitor, paths}
  end

  defp assert_cancelled({{worker, monitor}, paths}) do
    assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 5000
    refute_received {:parser_event, :stop, ^worker, _, _, _, _}

    await_files(fn ->
      if Enum.all?(paths, &(File.stat(&1) == {:error, :enoent})), do: :ok, else: :wait
    end)
  end

  defp cancel_multipart_http1(transport, client, port, framing) do
    bytes = unfinished_parts()

    payload =
      case framing do
        :fixed ->
          ["content-length: #{byte_size(bytes) + 12}\r\n\r\n", bytes]

        :chunked ->
          [
            "transfer-encoding: chunked\r\n\r\n",
            Integer.to_string(byte_size(bytes), 16),
            "\r\n",
            bytes,
            "\r\n"
          ]
      end

    previous = upload_files()
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    pending =
      try do
        :ok =
          transport.send(socket, [
            "POST #{@pending_path} HTTP/1.1\r\nhost: localhost\r\n",
            "content-type: #{@multipart_type}\r\n",
            payload
          ])

        pending_files(previous)
      after
        transport.close(socket)
      end

    assert_cancelled(pending)
  end

  defp cancel_multipart_http2({transport, socket} = conn, headers) do
    previous = upload_files()
    request = headers ++ [{":path", @pending_path}, {"content-type", @multipart_type}]
    {block, encoder} = :cow_hpack.encode(request)

    :ok =
      transport.send(socket, [
        "PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n",
        :cow_http2.settings(%{}),
        :cow_http2.headers(1, :nofin, block),
        :cow_http2.data(1, :nofin, unfinished_parts())
      ])

    {{worker, _}, paths} = pending = pending_files(previous)
    tables = http2_form(conn, headers, 3, {encoder, :cow_hpack.init()})
    assert Process.alive?(worker)
    assert Enum.all?(paths, &File.regular?/1)
    :ok = transport.send(socket, :cow_http2.rst_stream(1, :cancel))
    assert_cancelled(pending)
    http2_form(conn, headers, 5, tables)
  end

  defp monitor_upload(ref) do
    assert_receive {^ref, worker}, 5000
    monitor_worker(worker)
  end

  defp monitor_worker(worker) do
    monitor = Process.monitor(worker)
    # The monitor signal is asynchronous. Confirm registration on the
    # worker before closing the socket or sending RST_STREAM. An alive?
    # check alone can race with shutdown and yield a :noproc notification.
    assert {:monitored_by, observers} = Process.info(worker, :monitored_by)
    assert self() in observers
    {worker, monitor}
  end

  defp http2_connection(scheme, transport, client, port, run) do
    opts = if scheme == :https, do: [alpn_advertised_protocols: ["h2"]], else: []

    {:ok, socket} =
      transport.connect(@localhost, port, [:binary, active: false] ++ client ++ opts, 5000)

    try do
      if scheme == :https, do: assert({:ok, "h2"} = :ssl.negotiated_protocol(socket))
      conn = {transport, socket}

      headers = [
        {":method", "POST"},
        {":scheme", Atom.to_string(scheme)},
        {":authority", "localhost"}
      ]

      run.(conn, headers)
    after
      transport.close(socket)
    end
  end

  defp start_upload({transport, socket} = conn, headers, stream_window, path \\ "/stream") do
    request = headers ++ [{":path", path}, {"content-type", "application/octet-stream"}]
    {first, encoder} = :cow_hpack.encode(request)

    :ok =
      transport.send(socket, [
        "PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n",
        :cow_http2.settings(%{initial_window_size: stream_window}),
        :cow_http2.headers(1, :nofin, first),
        :cow_http2.data(1, :nofin, <<0, 255>>)
      ])

    assert {:headers, 1, :nofin, :head_fin, block} = next_frame(conn)
    {fields, decoder} = :cow_hpack.decode(block)
    assert {":status", "200"} in fields
    {request, encoder, decoder}
  end

  defp http2_reset({transport, socket} = conn, headers) do
    tables =
      observe_upload(fn ref ->
        {_, encoder, decoder} = start_upload(conn, headers, 0)
        {worker, monitor} = monitor_upload(ref)

        # The router has queued its echo. Synchronize with Cowboy without
        # relying on a sleep or a negative socket timeout.
        :ok = transport.send(socket, :cow_http2.ping(42))
        assert {:ping_ack, 42} = next_frame(conn)
        # A stalled response must not block an independent stream.
        tables = http2_form(conn, headers, 3, {encoder, decoder})
        assert Process.alive?(worker)
        :ok = transport.send(socket, :cow_http2.window_update(1, 2))
        assert {:data, 1, :nofin, <<0, 255>>} = next_frame(conn)

        :ok = transport.send(socket, :cow_http2.rst_stream(1, :cancel))
        assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 5000
        tables
      end)

    # Keep both HPACK tables and the socket across the stream reset.
    http2_form(conn, headers, 5, tables)
  end

  # Stream 1 consumes 65,534 bytes of connection credit. Leave one byte
  # for stream 3 so Cowboy can first flush stream 1's empty END_STREAM.
  defp http2_drain({transport, socket} = conn, headers) do
    {request, encoder, decoder} = start_upload(conn, headers, 2 * 65_535)
    assert {:data, 1, :nofin, <<0, 255>>} = next_frame(conn)

    # Two bytes already echoed, two more appended by the router.
    tail = binary_part(:binary.copy(<<1, 2, 3, 4>>, 16_384), 0, 65_534 - 4)
    <<chunks::binary-size(3 * 16_384), last::binary>> = tail

    :ok =
      transport.send(socket, [
        for(<<part::binary-size(16_384) <- chunks>>, do: :cow_http2.data(1, :nofin, part)),
        :cow_http2.data(1, :fin, last)
      ])

    expect_data(conn, 1, tail <> <<0, 255>>)

    observe_upload(fn ref ->
      {second, _} = :cow_hpack.encode(request, encoder)

      :ok =
        transport.send(socket, [
          :cow_http2.headers(3, :nofin, second),
          :cow_http2.data(3, :nofin, "ok")
        ])

      assert {:headers, 3, :nofin, :head_fin, block} = next_frame(conn)
      {fields, _} = :cow_hpack.decode(block, decoder)
      assert {":status", "200"} in fields
      {worker, monitor} = monitor_upload(ref)
      assert {:data, 3, :nofin, "o"} = next_frame(conn)
      # Extra stream credit cannot release "k". Synchronize on the PING
      # before granting exactly one byte to the connection.
      :ok = transport.send(socket, [:cow_http2.window_update(3, 1), :cow_http2.ping(43)])
      assert {:ping_ack, 43} = next_frame(conn)
      :ok = transport.send(socket, :cow_http2.window_update(1))
      assert {:data, 3, :nofin, "k"} = next_frame(conn)

      # No server-initiated streams were accepted. Cowboy acknowledges
      # client stream 3 and must let its pending upload finish.
      :ok = transport.send(socket, :cow_http2.goaway(0, :no_error, ""))
      assert {:goaway, 3, :no_error, ""} = next_frame(conn)
      assert Process.alive?(worker)

      :ok =
        transport.send(socket, [
          # Three payload bytes plus room to flush the empty END_STREAM.
          :cow_http2.window_update(4),
          :cow_http2.data(3, :fin, "!")
        ])

      expect_data(conn, 3, <<?!, 0, 255>>)
      assert_receive {:DOWN, ^monitor, :process, ^worker, :normal}, 5000
      assert {:error, :closed} = transport.recv(socket, 1, 5000)
    end)
  end

  defp pending_upload(conn, headers) do
    observe_upload(fn ref ->
      start_upload(conn, headers, 65_535)
      assert {:data, 1, :nofin, <<0, 255>>} = next_frame(conn)
      monitor_upload(ref)
    end)
  end

  defp expect_shutdown(conn) do
    assert {:goaway, 0x7FFF_FFFF, :no_error, ""} = next_frame(conn)
    assert {:goaway, 1, :no_error, ""} = next_frame(conn)
  end

  defp finish_upload({transport, socket} = conn, {worker, monitor}, tail) do
    :ok = transport.send(socket, :cow_http2.data(1, :fin, tail))
    expect_data(conn, 1, tail <> <<0, 255>>)
    assert_receive {:DOWN, ^monitor, :process, ^worker, :normal}, 5000
    assert {:error, :closed} = transport.recv(socket, 1, 5000)
  end

  defp shutdown_with_uploads(first, second, headers, adapter, listener, {transport, client, port}) do
    {a, _} = upload_a = pending_upload(first, headers)
    {b, _} = upload_b = pending_upload(second, headers)
    refute a == b

    observe_upload(fn ref ->
      payload = "third"

      with_stream(transport, client, port, :chunked, payload, "keep-alive", fn socket, tail ->
        {worker, monitor} = monitor_upload(ref)
        shutdown = Task.async(fn -> apply(adapter, :shutdown, [listener]) end)
        expect_shutdown(first)
        expect_shutdown(second)
        assert Process.alive?(a) and Process.alive?(b)

        finish_upload(first, upload_a, "first")
        assert Process.alive?(b)
        assert Task.yield(shutdown, 0) == nil
        finish_upload(second, upload_b, "second")

        # HTTP/1.1 keeps the listener busy after both HTTP/2 sockets close.
        assert Process.alive?(worker)
        assert Task.yield(shutdown, 0) == nil
        finish_stream(transport, socket, tail, payload)
        assert_receive {:DOWN, ^monitor, :process, ^worker, :normal}, 5000
        assert :ok = Task.await(shutdown, 5000)
      end)
    end)
  end

  # Use a separate listener so the short grace period never affects a
  # successful drain. Leave the upload open after the second GOAWAY.
  defp shutdown_timeout(adapter, scheme, server, transport, client, router_opts) do
    listener = make_ref()
    grace = 250

    opts = [
      ref: listener,
      ip: @localhost,
      port: 0,
      transport_options: [num_acceptors: 1],
      protocol_options: [goaway_initial_timeout: 50, goaway_complete_timeout: grace]
    ]

    {:ok, _} = apply(adapter, scheme, [EchoRouter, router_opts, opts ++ server])

    try do
      http2_connection(scheme, transport, client, :ranch.get_port(listener), fn
        {_, socket} = conn, headers ->
          {worker, monitor} = pending_upload(conn, headers)
          started = System.monotonic_time(:millisecond)
          shutdown = Task.async(fn -> apply(adapter, :shutdown, [listener]) end)
          expect_shutdown(conn)
          # Allow scheduler slack while still detecting Cowboy's default
          # three-second completion timeout if the option is lost.
          assert_receive {:DOWN, ^monitor, :process, ^worker, :shutdown}, 2000
          assert System.monotonic_time(:millisecond) - started >= grace
          assert {:error, :closed} = transport.recv(socket, 1, 5000)
          assert :ok = Task.await(shutdown, 5000)
      end)
    catch
      kind, reason ->
        apply(adapter, :shutdown, [listener])
        :erlang.raise(kind, reason, __STACKTRACE__)
    end
  end

  # Cowboy may end the response with a separate empty DATA frame.
  defp expect_data(conn, id, expected) do
    assert {:data, ^id, fin, bytes} = next_frame(conn)
    size = byte_size(bytes)
    assert <<^bytes::binary-size(size), rest::binary>> = expected

    case fin do
      :fin -> assert rest == ""
      :nofin -> expect_data(conn, id, rest)
    end
  end

  defp http2_form({transport, socket} = conn, headers, id, {encoder, decoder}) do
    {form, encoder} =
      :cow_hpack.encode(
        headers ++
          [{":path", "/echo/#{id}"}, {"content-type", "application/x-www-form-urlencoded"}],
        encoder
      )

    :ok =
      transport.send(socket, [
        :cow_http2.headers(id, :nofin, form),
        :cow_http2.window_update(id, 1024),
        :cow_http2.data(id, :fin, "message=hello+world")
      ])

    assert {:headers, ^id, :nofin, :head_fin, block} = next_frame(conn)
    {fields, decoder} = :cow_hpack.decode(block, decoder)
    assert {":status", "201"} in fields
    assert {:data, ^id, :fin, body} = next_frame(conn)
    assert body == "#{id}:hello world"
    {encoder, decoder}
  end

  defp next_frame(conn), do: elem(next_frame(conn, 0), 0)

  defp next_frame(conn, credit) do
    case control_frame(conn) do
      {:window_update, increment} -> next_frame(conn, credit + increment)
      frame -> {frame, credit}
    end
  end

  # Read one complete frame regardless of TCP or TLS record boundaries.
  defp control_frame({transport, socket} = conn) do
    assert {:ok, <<length::24, _::48>> = header} = transport.recv(socket, 9, 5000)

    payload =
      if length == 0 do
        ""
      else
        assert {:ok, bytes} = transport.recv(socket, length, 5000)
        bytes
      end

    assert {:ok, frame, ""} = :cow_http2.parse(header <> payload)

    case frame do
      {:settings, _} ->
        :ok = transport.send(socket, :cow_http2.settings_ack())
        control_frame(conn)

      :settings_ack ->
        control_frame(conn)

      {:window_update, _, _} ->
        control_frame(conn)

      other ->
        other
    end
  end

  defp with_stream(
         transport,
         client,
         port,
         framing,
         payload,
         connection \\ "close",
         path \\ "/stream",
         on_echo
       ) do
    {header, head, tail} =
      case framing do
        :fixed ->
          {"content-length: #{2 + byte_size(payload)}", <<255, 1>>, payload}

        :chunked ->
          {"transfer-encoding: chunked", <<"2\r\n", 255, 1, "\r\n">>, request_chunks(payload)}
      end

    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      :ok =
        transport.send(socket, [
          "POST #{path} HTTP/1.1\r\nhost: localhost\r\nconnection: #{connection}\r\n",
          "content-type: application/octet-stream\r\n#{header}\r\n\r\n",
          head
        ])

      {headers, prefix} = read_headers(transport, socket, "")
      ["HTTP/1.1 200 OK" | fields] = :binary.split(headers, "\r\n", [:global])
      assert "transfer-encoding: chunked" in fields
      if connection == "keep-alive", do: refute("connection: close" in fields)
      assert "content-type: application/octet-stream" in fields
      refute Enum.any?(fields, &String.starts_with?(&1, "content-length:"))

      # Neither TCP nor TLS preserves write boundaries.
      first = <<"2\r\n", 255, 1, "\r\n">>
      assert read_prefix(transport, socket, prefix, byte_size(first)) == first
      on_echo.(socket, tail)
    after
      transport.close(socket)
    end
  end

  defp request_chunks(data), do: request_chunks(data, true)
  defp request_chunks("", false), do: ""
  defp request_chunks("", true), do: "0\r\n\r\n"

  defp request_chunks(data, finish) do
    size = min(16_384, byte_size(data))
    <<chunk::binary-size(size), rest::binary>> = data
    [Integer.to_string(size, 16), "\r\n", chunk, "\r\n" | request_chunks(rest, finish)]
  end

  defp read_headers(transport, socket, data) do
    case :binary.split(data, "\r\n\r\n") do
      [headers, prefix] ->
        {headers, prefix}

      [_] ->
        {:ok, bytes} = transport.recv(socket, 0, 5000)
        read_headers(transport, socket, data <> bytes)
    end
  end

  defp read_prefix(transport, socket, data, size) when byte_size(data) < size do
    {:ok, bytes} = transport.recv(socket, size - byte_size(data), 5000)
    data <> bytes
  end

  defp read_prefix(_, _, data, _), do: data

  defp post(transport, client, port, path, form \\ "message=hello+world") do
    {:ok, socket} = transport.connect(@localhost, port, [:binary, active: false] ++ client, 5000)

    try do
      :ok =
        transport.send(socket, [
          "POST #{path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n",
          "content-type: application/x-www-form-urlencoded\r\n",
          "content-length: #{byte_size(form)}\r\n\r\n",
          form
        ])

      [headers, body] = :binary.split(read(transport, socket, ""), "\r\n\r\n")
      [status | _] = :binary.split(headers, "\r\n")
      {status, body}
    after
      transport.close(socket)
    end
  end

  defp read(transport, socket, data) do
    case transport.recv(socket, 0, 5000) do
      {:ok, chunk} -> read(transport, socket, data <> chunk)
      {:error, :closed} -> data
    end
  end
end
