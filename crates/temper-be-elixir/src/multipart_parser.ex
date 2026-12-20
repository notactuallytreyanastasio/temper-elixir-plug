@behaviour Plug.Parsers

@impl true
def init(opts) do
  {limit, opts} = Keyword.pop(opts, :length, 8_000_000)
  {chunk, opts} = Keyword.pop(opts, :read_length, 1_000_000)
  {headers, opts} = Keyword.pop(opts, :headers, [])

  unless is_integer(limit),
    do: raise(":length option for Plug.Parsers.MULTIPART must be an integer")

  opts = [length: chunk, read_length: chunk] ++ opts
  convert = opts[:multipart_to_params] || {__MODULE__, :multipart_to_params, [opts]}
  {convert, limit, headers, opts}
end

@impl true
def parse(conn, type, subtype, _headers, config) do
  if Temper.Portable.accepts_multipart(type, subtype) do
    parse_parts(conn, config)
  else
    {:next, conn}
  end
rescue
  error ->
    if error.__struct__ in [:temper_passthrough] do
      reraise error, __STACKTRACE__
    else
      reraise :temper_parse_error.exception(exception: error), __STACKTRACE__
    end
end

def multipart_to_params(parts, conn, _) do
  decoder =
    Temper.Portable.multipart_params(
      parts,
      Temper.Decoder.decode_init(),
      fn {name, _, _} -> name end,
      fn acc, name, {_, _, body} -> Temper.Decoder.decode_each({name, body}, acc) end
    )

  {:ok, Temper.Decoder.decode_done(decoder), conn}
end

# Keep exact BEAM integers for accounting. Only the predicate needs
# a bounded Int64, including when callers configure very large limits.
defp within_budget?(left, finishing) do
  bounded = left |> max(-9_223_372_036_854_775_808) |> min(9_223_372_036_854_775_807)
  Temper.Portable.multipart_budget(bounded, finishing)
end

defp parse_parts(conn, {convert, limit, headers, opts}) do
  limit =
    case limit do
      {mod, fun, args} -> apply(mod, fun, args)
      size -> size
    end

  first = Temper.Connection.read_part_headers(conn, headers)

  {result, left, parts} =
    Temper.Portable.read_while(
      {first, limit, []},
      fn {reply, left, _} -> within_budget?(left, false) and match?({:ok, _, _}, reply) end,
      fn {{:ok, fields, conn}, left, parts} ->
        {conn, left, parts} = read_field(fields, conn, left, parts, opts)
        {Temper.Connection.read_part_headers(conn, headers), left, parts}
      end
    )

  conn =
    case result do
      {:done, conn} -> conn
      {:ok, _, conn} -> conn
    end

  if within_budget?(left, true) do
    {mod, fun, args} = convert
    apply(mod, fun, [parts, conn | args])
  else
    {:error, :too_large, conn}
  end
end

defp read_field(headers, conn, left, parts, opts) do
  raw = header(headers, "content-disposition")

  case Temper.Portable.multipart_field(raw, &{:field, &1}, :skip, &{:file, &1, &2, &3}) do
    :skip ->
      {conn, left, parts}

    {:field, name} ->
      {chunks, left, conn} = consume(conn, left, opts, [], &[&2 | &1])
      body = chunks |> Enum.reverse() |> IO.iodata_to_binary()

      case Keyword.get(opts, :validate_utf8, true) do
        false -> :ok
        true -> Temper.Utils.validate_utf8!(body, :temper_bad_encoding, "multipart body")
        exception -> Temper.Utils.validate_utf8!(body, exception, "multipart body")
      end

      {conn, left, [{name, headers, body} | parts]}

    {:file, name, filename, encoded} ->
      filename =
        if encoded do
          decoded = URI.decode(filename)

          Temper.Utils.validate_utf8!(
            decoded,
            :temper_bad_encoding,
            "multipart filename"
          )

          decoded
        else
          filename
        end

      path = Plug.Upload.random_file!("multipart")

      upload = %Plug.Upload{
        filename: filename,
        path: path,
        content_type: header(headers, "content-type")
      }

      {:ok, file} = File.open(path, [:write, :binary, :delayed_write, :raw])

      try do
        {_, left, conn} = consume(conn, left, opts, file, &write_chunk/2)
        {conn, left, [{name, headers, upload} | parts]}
      after
        :ok = File.close(file)
      end
  end
end

defp header(headers, key) do
  case List.keyfind(headers, key, 0) do
    nil -> nil
    {_, value} -> value
  end
end

defp consume(conn, limit, opts, initial, append) do
  {_, body, left, conn} =
    Temper.Portable.read_while(
      {:more, initial, limit, conn},
      &match?({:more, _, _, _}, &1),
      fn {:more, acc, left, current} ->
        {status, bytes, next} = Temper.Connection.read_part_body(current, opts)
        remaining = left - byte_size(bytes)

        if within_budget?(remaining, false) do
          {status, append.(acc, bytes), remaining, next}
        else
          {:ok, acc, remaining, next}
        end
      end
    )

  {body, left, conn}
end

defp write_chunk(file, bytes) do
  case IO.binwrite(file, bytes) do
    :ok ->
      file

    {:error, reason} ->
      raise :temper_upload_error,
            "could not write to file #{inspect(file)} during upload due to reason: #{inspect(reason)}"
  end
end
