defmodule EchoPrefixParser do
  @behaviour Plug.Parsers

  @impl true
  def init(step: step), do: step

  @impl true
  def parse(conn, _, _, _, :prefix) do
    {:more, prefix, next} = Plug.Conn.read_body(conn, length: 1, read_length: 2)
    {:next, Plug.Conn.assign(next, :prefix, prefix)}
  end

  def parse(conn, _, "consume", _, :decide) do
    conn = Plug.Conn.inform!(conn, 103, [{"link", "</job.css>; rel=preload; as=style"}])
    {:ok, tail, next} = Plug.Conn.read_body(conn)
    {:ok, %{"bytes" => conn.assigns.prefix <> tail}, next}
  end

  def parse(%{assigns: %{prefix: <<0, 255>>}} = conn, _, "reject", _, :decide),
    do: {:error, :too_large, conn}

  def parse(%{assigns: %{prefix: <<0, 255>>}} = conn, _, _, _, :decide),
    do: {:next, conn}
end

defmodule EchoRouter do
  use Plug.Router, copy_opts_to_assign: :router_opts

  @forms Plug.Parsers.init(parsers: [:urlencoded], query_string_length: 128)
  @subscriptions Plug.Parsers.init(parsers: [:json], json_decoder: EchoSubscription)
  @parsers Plug.Parsers.init(
             parsers: [:urlencoded, :json, :multipart],
             json_decoder: JSON,
             pass: ["application/octet-stream"]
           )
  # Read small headers before the client supplies the closing boundary.
  @pending Plug.Parsers.init(
             parsers: [:multipart],
             headers: [length: 16, read_length: 16],
             read_length: 16
           )
  @prefix Plug.Parsers.init(
            parsers: [{EchoPrefixParser, step: :prefix}, {EchoPrefixParser, step: :decide}],
            pass: ["application/decline"]
          )
  @identify Plug.RequestId.init(assign_as: :request_id)
  @measure Plug.Telemetry.init(event_prefix: [:echo_router, :parser])
  # The loopback fixture models trusted forwarding on selected mounts only.
  @edge Plug.SSL.init(
          rewrite_on: [:x_forwarded_host, :x_forwarded_proto, :x_forwarded_port, :x_forwarded_for],
          expires: 600,
          subdomains: true,
          log: false
        )
  @direct Plug.SSL.init(exclude: [], expires: 600, log: false)
  @policy [rewrite_on: [:x_forwarded_host, :x_forwarded_proto, :x_forwarded_port],
           host: "login.example.org:9443", log: false]
  @proxies %{
    "edge" => @edge,
    "direct" => @direct,
    "fixed" => Plug.SSL.init(@policy ++ [exclude: [:localhost, "health.example.org"],
                                       expires: 120, preload: true, subdomains: true]),
    "quiet" => Plug.SSL.init(@policy ++ [exclude: [], hsts: false])
  }
  plug(:proxy)
  plug(:trace_parser)
  plug(:serve_asset)
  plug(:parse_request)
  plug(Plug.MethodOverride)
  plug(:catalog_head)
  plug(:match)
  plug(:dispatch)

  defp proxy(%{path_info: [mount | rest]} = conn, _) when is_map_key(@proxies, mount) do
    case Plug.SSL.call(conn, Map.fetch!(@proxies, mount)) do
      %{halted: true} = redirect -> redirect
      forwarded -> Plug.forward(forwarded, rest, {__MODULE__, :report_origin}, [])
    end
  end

  defp proxy(conn, _), do: conn

  def report_origin(%{script_name: ["edge"], path_info: ["protected", id]} = conn, _) do
    # Fixed loopback fixture credentials. SSL has already run before forwarding.
    case Plug.BasicAuth.basic_auth(conn, username: "fixture", password: "test:upload", realm: "Uploads") do
      %{halted: true} = challenge -> challenge
      authorized -> receive_upload(authorized, id)
    end
  end

  def report_origin(%{script_name: ["edge"], path_info: ["upload", id]} = conn, _) do
    receive_upload(conn, id)
  end

  def report_origin(conn, _) do
    conn
    |> put_resp_header("x-client-ip", List.to_string(:inet.ntoa(conn.remote_ip)))
    |> put_resp_header("x-mount", Enum.join(conn.script_name, "/"))
    |> send_resp(200, [conn.method, " ", Plug.Conn.request_url(conn)])
    |> halt()
  end

  defp receive_upload(conn, id) do
    observer = Keyword.fetch!(conn.assigns.router_opts, :upload_observer)
    send(observer, {:upload_read, id})
    {:ok, bytes, conn} = read_body(conn)
    send(observer, {:upload_delivered, id, conn.method, Plug.Conn.request_url(conn), bytes})
    conn |> send_resp(201, bytes) |> halt()
  end

  defp trace_parser(%{path_info: ["items", _], query_string: "pause=yes"} = conn, _) do
    conn |> Plug.RequestId.call(@identify) |> Plug.Telemetry.call(@measure)
  end

  defp trace_parser(%{path_info: [route | _]} = conn, _) when route in ["json", "subscriptions", "anniversaries", "upload", "ranges", "releases", "forms"] do
    conn |> Plug.RequestId.call(@identify) |> Plug.Telemetry.call(@measure)
  end

  defp trace_parser(conn, _), do: conn

  defp catalog_head(%{path_info: ["catalog", _]} = conn, _), do: Plug.Head.call(conn, [])
  defp catalog_head(conn, _), do: conn

  defp serve_asset(conn, _) do
    Plug.Static.call(conn, Keyword.fetch!(conn.assigns.router_opts, :assets))
  end

  defp parse_request(conn, _) do
    options =
      case conn.path_info do
        ["forms", _] -> @forms
        ["subscriptions"] -> @subscriptions
        ["prefix"] -> @prefix
        ["upload", "pending"] -> @pending
        _ -> @parsers
      end

    Plug.Parsers.call(conn, options)
  rescue
    error in [
      Plug.Conn.InvalidQueryError,
      Plug.Parsers.BadEncodingError,
      Plug.Parsers.ParseError,
      Plug.Parsers.RequestTooLargeError,
      Plug.Parsers.UnsupportedMediaTypeError
    ] ->
      status = Plug.Exception.status(error)
      conn |> json_response(status, %{"error" => status}) |> Plug.Conn.halt()
  end

  defp json_response(conn, status, data) do
    conn
    |> Plug.Conn.put_resp_content_type("application/json")
    |> Plug.Conn.send_resp(status, JSON.encode!(data))
  end

  match "/shop/:store/*path" do
    opts = conn.assigns.router_opts

    %{conn | secret_key_base: opts[:secret]}
    |> Plug.Session.call(Map.fetch!(opts[:carts], store))
    |> Plug.Conn.fetch_session()
    |> Consumer.Cart.respond(Plug.Conn, path)
  end

  match "/account/:store" do
    opts = conn.assigns.router_opts
    config = Map.fetch!(opts[:sessions], store)

    loaded =
      %{conn | secret_key_base: opts[:secret]}
      |> Plug.Session.call(config)
      |> Plug.Conn.fetch_session()

    checked = Plug.CSRFProtection.call(loaded, Plug.CSRFProtection.init([]))
    profile(checked)
  end

  defp profile(%{method: "GET"} = conn) do
    body = EchoProfile.encode(
      Plug.Conn.get_session(conn, :name),
      Plug.CSRFProtection.get_csrf_token(),
      Plug.Conn.get_session(conn, :revision, 0)
    )
    conn |> Plug.Conn.put_resp_content_type("application/json") |> Plug.Conn.send_resp(200, body)
  end

  defp profile(%{method: "DELETE"} = conn) do
    conn |> Plug.Conn.configure_session(drop: true) |> profile_redirect()
  end

  defp profile(%{method: method, body_params: %{"name" => name}} = conn)
       when method in ["POST", "PATCH"] do
    revision = Plug.Conn.get_session(conn, :revision, 0)
    status = EchoProfile.edit_status(Map.get(conn.body_params, "if_revision", "null"), revision)

    cond do
      String.trim(name) == "" ->
        Plug.Conn.send_resp(conn, 422, "name required")

      not EchoProfile.valid?(Map.get(conn.body_params, "preferences", "{}")) ->
        Plug.Conn.send_resp(conn, 422, "invalid preferences")

      status == 409 ->
        Plug.Conn.send_resp(conn, 409, "stale revision")

      status == 422 ->
        Plug.Conn.send_resp(conn, 422, "invalid revision")

      true ->
        conn
        |> Plug.Conn.put_session(:name, name)
        |> Plug.Conn.put_session(:revision, revision + 1)
        |> profile_redirect()
    end
  end

  defp profile_redirect(conn) do
    conn
    |> Plug.Conn.put_resp_header("location", conn.request_path)
    |> Plug.Conn.send_resp(303, "")
  end

  post "/releases" do
    with %{"tag" => tag} when is_binary(tag) <- conn.body_params,
         fields when is_list(fields) <- EchoRelease.release_fields(tag) do
      json_response(conn, 200, fields)
    else
      _ -> json_response(conn, 422, %{"error" => 422})
    end
  end

  # Discard each chunk immediately. A staged client waits for the first
  # partial read before sending the rest of the body.
  defp range_read(conn) do
    case Plug.Conn.read_body(conn, length: 4095, read_length: 4096) do
      {status, bytes, next} ->
        next =
          if status == :more and next.query_string == "pause=yes" and
               !next.assigns[:range_hint] do
            next
            |> Plug.Conn.inform!(103, [{"link", "</ranges>; rel=preconnect"}])
            |> Plug.Conn.assign(:range_hint, true)
          else
            next
          end

        {status, byte_size(bytes), next}

      {:error, reason} ->
        {{:error, reason}, 0, conn}
    end
  end

  post "/ranges" do
    case EchoRange.measure(conn, 32_768, &range_read/1) do
      %{cursor: {{:error, reason}, _, current}} ->
        status = if reason == :timeout, do: 408, else: 400
        json_response(current, status, %{"error" => status})

      %{cursor: {:ok, _, current}, too_large: true} ->
        json_response(current, 413, %{"error" => 413})

      %{cursor: {:ok, _, current}, size: size} ->
        with [header] <- Plug.Conn.get_req_header(current, "content-range"),
             %{first: first, last: last, total: total} <- EchoRange.upload_window(header, size) do
          json_response(current, 200, %{first: first, last: last, total: total, size: size})
        else
          _ -> json_response(current, 422, %{"error" => 422})
        end
    end
  end

  post "/anniversaries" do
    with %{"start" => start, "asOf" => as_of} when is_binary(start) and is_binary(as_of) <-
           conn.body_params,
         %{start: %Date{} = first, as_of: %Date{} = last, years: years, weekday: weekday} <-
           EchoCalendar.anniversary(start, as_of) do
      json_response(conn, 200, %{start: first, asOf: last, years: years, weekday: weekday})
    else
      _ -> json_response(conn, 422, %{"error" => 422})
    end
  end

  post "/subscriptions" do
    # Only a decoded request body may supply the response, even if a
    # client sends a query parameter with Plug's reserved wrapper name.
    case conn.body_params do
      %{"_json" => text} when is_binary(text) ->
        conn |> Plug.Conn.put_resp_content_type("application/json") |> Plug.Conn.send_resp(200, text)

      _ ->
        json_response(conn, 422, %{"error" => 422})
    end
  end

  match "/forms/:id" do
    json_response(conn, 200, %{
      method: conn.method,
      query: conn.query_params,
      body: conn.body_params,
      path: conn.path_params,
      merged: conn.params
    })
  end

  post "/json/:id" do
    json_response(conn, 200, conn.params)
  end

  post "/upload/:id" do
    data =
      Map.new(conn.params, fn
        {key, %Plug.Upload{} = file} ->
          {key,
           %{
             "name" => file.filename,
             "type" => file.content_type,
             "data" => Base.encode64(File.read!(file.path))
           }}

        field ->
          field
      end)

    json_response(conn, 200, data)
  end

  post "/echo/:id" do
    %Plug.Conn{adapter: {Plug.Cowboy.Conn, _}} = conn
    # Leave the response in :set for the unmodified Cowboy handler to send.
    Plug.Conn.resp(conn, 201, id <> ":" <> conn.params["message"])
  end

  patch "/echo/:id" do
    Plug.Conn.send_resp(conn, 200, conn.method <> ":" <> id <> ":" <> conn.params["message"])
  end

  post "/prefix" do
    case conn.params do
      %{"bytes" => bytes} -> Plug.Conn.send_resp(conn, 201, bytes)
      _ -> Plug.Conn.send_resp(conn, 202, conn.assigns.prefix)
    end
  end

  match "/items/:sku", via: [:get, :put] do
    items = Keyword.fetch!(conn.assigns.router_opts, :items)
    Consumer.Catalog.item(Plug.Conn, EchoOffers, assign(conn, :items, items), sku)
  end

  get "/catalog/:sku" do
    Consumer.Catalog.respond(Plug.Conn, EchoOffers, conn, sku)
  end

  match "/bytes/:mode" do
    conn = Plug.Conn.put_resp_header(conn, "content-type", "application/octet-stream")
    prefix = [[], [0, 255 | "π"]]
    empty = [[], [""] | <<>>]
    tail = [List.duplicate(Enum.to_list(0..255), 72) | <<13, 10, 128>>]

    case mode do
      "whole" ->
        Plug.Conn.send_resp(conn, 200, [prefix, empty, tail])

      "empty" ->
        Plug.Conn.send_resp(conn, 200, empty)

      stream when stream in ["stream", "silent"] ->
        ready = Plug.Conn.send_chunked(conn, 200)
        parts = if stream == "stream", do: {prefix, empty, tail}, else: {empty, empty, empty}
        produce = fn index -> elem(parts, index) end
        write = fn {:ok, current}, data -> Plug.Conn.chunk(current, data) end
        {:ok, conn} = EchoStream.run(ready, produce, write)
        conn
    end
  end

  post "/relay" do
    ready =
      conn
      |> Plug.Conn.put_resp_header("content-type", "application/octet-stream")
      |> Plug.Conn.send_chunked(200)

    observe = fn operation ->
      :telemetry.execute([:echo_router, :relay], %{}, %{worker: self(), operation: operation})
    end

    read = fn {:ok, current} ->
      observe.(:read)
      Plug.Conn.read_body(current, length: 1, read_length: 2)
    end

    write = fn {_, data, current} ->
      observe.({:write, data})
      Plug.Conn.chunk(current, data)
    end

    {:ok, conn} = EchoStream.relay(ready, read, write)
    conn
  end

  post "/stream" do
    # The client waits for the first echo before sending the rest of the body.
    {:more, first, conn} = Plug.Conn.read_body(conn, length: 1, read_length: 2)
    conn = Plug.Conn.put_resp_header(conn, "content-type", "application/octet-stream")
    %Plug.Conn{state: :chunked} = conn = Plug.Conn.send_chunked(conn, 200)
    produce = fn
      0 -> first
      1 -> [[], ""]
      2 -> :tail
    end

    write = fn
      {:ok, current}, :tail ->
        # Start the remaining read only once the earlier writes succeeded.
        :telemetry.execute([:echo_router, :stream, :reading], %{}, %{worker: self()})
        {:ok, last, next} = Plug.Conn.read_body(current)
        if next.query_string == "fail=after_echo", do: exit(:producer_failed)
        Plug.Conn.chunk(next, [last, [0, 255]])

      {:ok, current}, [[], ""] = empty ->
        {:ok, ^current} = Plug.Conn.chunk(current, empty)

      {:ok, current}, data ->
        Plug.Conn.chunk(current, data)
    end

    {:ok, conn} = EchoStream.run(conn, produce, write)
    conn
  end

  post "/bad-query" do
    try do
      Plug.Conn.Query.decode("x=%FF")
      raise "accepted invalid UTF-8"
    rescue
      error in Plug.Conn.InvalidQueryError ->
        Plug.Conn.send_resp(conn, Plug.Exception.status(error), "bad query")
    end
  end

  match _ do
    Plug.Conn.send_resp(conn, 404, "missing")
  end
end
