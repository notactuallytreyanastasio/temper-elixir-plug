@behaviour Plug
alias Temper.Connection, as: Conn
alias Temper.Utils, as: Utils

@impl true
def init(opts) do
  from =
    case Keyword.fetch!(opts, :from) do
      app when is_atom(app) -> {app, "priv/static"}
      value when is_binary(value) or tuple_size(value) in [2, 3] -> value
      _ -> raise ArgumentError, ":from must be an atom, a binary or a tuple"
    end

  defaults =
    for {flag, encoding} <- [brotli: {"br", ".br"}, gzip: {"gzip", ".gz"}],
        opts[flag] == true,
        do: encoding

  %{
    at: Temper.RouterUtils.split(Keyword.fetch!(opts, :at)),
    from: from,
    only_rules: {Keyword.get(opts, :only, []), Keyword.get(opts, :only_matching, [])},
    encodings: Keyword.get(opts, :encodings, []) ++ defaults,
    qs_cache:
      Keyword.get(opts, :cache_control_for_vsn_requests, "public, max-age=31536000, immutable"),
    et_cache: Keyword.get(opts, :cache_control_for_etags, "public"),
    et_generation: opts[:etag_generation],
    headers: Keyword.get(opts, :headers, %{}),
    content_types: Keyword.get(opts, :content_types, %{})
  }
end

@impl true
def call(%Plug.Conn{} = conn, opts) do
  {only, prefixes} = opts.only_rules

  case Temper.Portable.static_path(conn.method, conn.path_info, opts.at, only, prefixes) do
    [] ->
      conn

    parts ->
      parts = Enum.map(parts, &URI.decode/1)

      if Enum.any?(
           parts,
           &(Temper.Portable.invalid_static_segment(&1) or Temper.Portable.static_delimiter(&1))
         ) do
        raise Plug.Static.InvalidPathError, "invalid path for static asset: #{conn.request_path}"
      end

      path = Enum.join([root(opts.from) | parts], "/")
      ranges = Conn.get_req_header(conn, "range")

      case select_file(path, ranges, opts.encodings, conn) do
        nil ->
          conn

        {file, stat, encoding} ->
          serve(conn, opts, file, stat, encoding, List.last(parts), ranges)
      end
  end
end

defp root({module, function, args}), do: apply(module, function, args)
defp root({app, dir}), do: Application.app_dir(app) <> "/" <> dir
defp root(dir), do: dir

defp regular(path, encoding) do
  case File.stat(path) do
    {:ok, %File.Stat{type: :regular} = stat} -> {path, stat, encoding}
    _ -> nil
  end
end

defp select_file(path, [_], _, _), do: regular(path, nil)
defp select_file(path, _, [], _), do: regular(path, nil)

defp select_file(path, _, encodings, conn) do
  accepted = Conn.get_req_header(conn, "accept-encoding") |> Enum.flat_map(&Utils.list/1)

  Enum.find_value(encodings, fn {coding, ext} ->
    if Enum.any?(accepted, &String.contains?(&1, [coding, "*"])), do: regular(path <> ext, coding)
  end) || regular(path, nil)
end

defp serve(conn, opts, path, stat, encoding, filename, ranges) do
  case cache(conn, opts, path, stat) do
    {conn, true} ->
      conn |> vary(opts) |> Conn.send_resp(304, "") |> Conn.halt()

    {conn, false} ->
      conn =
        if opts.content_types == false do
          conn
        else
          type = Map.get(opts.content_types, filename) || MIME.from_path(filename)
          Conn.put_resp_header(conn, "content-type", type)
        end

      conn = Conn.put_resp_header(conn, "accept-ranges", "bytes")
      conn = if encoding, do: Conn.put_resp_header(conn, "content-encoding", encoding), else: conn

      conn = merge_static_headers(conn, opts.headers)

      case interval(ranges, stat.size) do
        :whole ->
          conn |> vary(opts) |> Conn.send_file(200, path) |> Conn.halt()

        {first, last} ->
          conn
          |> Conn.put_resp_header("content-range", "bytes #{first}-#{last}/#{stat.size}")
          |> Conn.send_file(206, path, first, last - first + 1)
          |> Conn.halt()
      end
  end
end

defp merge_static_headers(conn, {mod, fun, args}) do
  merge_static_headers(conn, apply(mod, fun, [conn | args]))
end

defp merge_static_headers(conn, headers), do: Conn.merge_resp_headers(conn, headers)

defp vary(conn, %{encodings: []}), do: conn
defp vary(conn, _), do: Conn.prepend_resp_headers(conn, [{"vary", "Accept-Encoding"}])

defp cache(conn, opts, path, stat) do
  case Temper.Portable.static_cache(
         conn.query_string,
         is_binary(opts.qs_cache),
         is_binary(opts.et_cache),
         :versioned,
         :etag,
         :none
       ) do
    :none ->
      {conn, false}

    :versioned ->
      {Conn.put_resp_header(conn, "cache-control", opts.qs_cache), false}

    :etag ->
      tag =
        case opts.et_generation do
          nil -> "\"" <> Integer.to_string(:erlang.phash2({stat.size, stat.mtime}), 16) <> "\""
          {mod, fun, args} -> apply(mod, fun, [path | args])
        end

      conn =
        conn
        |> Conn.put_resp_header("cache-control", opts.et_cache)
        |> Conn.put_resp_header("etag", tag)

      {conn, tag in Conn.get_req_header(conn, "if-none-match")}
  end
end

defp interval([header], size) do
  with %{"bytes" => bytes} <- Utils.params(header),
       {first, last, suffix} <- bounds(bytes) do
    Temper.Portable.static_range(size, first, last, suffix, :whole, &{&1, &2})
  else
    _ -> :whole
  end
end

defp interval(_, _), do: :whole

defp bounds("-" <> tail) do
  case Integer.parse(tail) do
    {count, ""} -> {count, nil, true}
    _ -> :invalid
  end
end

defp bounds(bytes) do
  case Integer.parse(bytes) do
    {first, "-"} ->
      {first, nil, false}

    {first, "-" <> rest} ->
      case Integer.parse(rest) do
        {last, ""} -> {first, last, false}
        _ -> :invalid
      end

    _ ->
      :invalid
  end
end
