@callback init(opts :: Keyword.t()) :: Plug.opts()
@callback parse(conn :: Plug.Conn.t(), type :: binary(), subtype :: binary(),
                params :: Plug.Conn.Utils.params(), opts :: Plug.opts()) ::
            {:ok, Plug.Conn.params(), Plug.Conn.t()}
            | {:error, :too_large, Plug.Conn.t()}
            | {:next, Plug.Conn.t()}

@behaviour Plug

@impl true
def init(opts) do
  {parsers, opts} = Keyword.pop(opts, :parsers)
  {pass, opts} = Keyword.pop(opts, :pass, [])
  {limit, opts} = Keyword.pop(opts, :query_string_length, 1_000_000)

  unless parsers do
    raise ArgumentError, "Plug.Parsers expects a set of parsers to be given in :parsers"
  end

  configured =
    for entry <- parsers do
      {name, options} =
        case entry do
          {name, local} when is_atom(name) and is_list(local) ->
            {name, Keyword.merge(opts, local)}

          name when is_atom(name) ->
            {name, opts}
        end

      parser = parser_module(name)
      {parser, parser.init(options)}
    end

  {configured, pass, limit, Keyword.get(opts, :validate_utf8, true)}
end

defp parser_module(Plug.Parsers.JSON), do: :temper_json
defp parser_module(Plug.Parsers.MULTIPART), do: :temper_multipart
defp parser_module(Plug.Parsers.URLENCODED), do: :temper_form

defp parser_module(name) do
  case Atom.to_string(name) do
    "Elixir." <> _ ->
      name

    short ->
      case String.upcase(short) do
        "JSON" -> :temper_json
        "MULTIPART" -> :temper_multipart
        "URLENCODED" -> :temper_form
        other -> Module.concat(Plug.Parsers, other)
      end
  end
end

@impl true
def call(conn, {parsers, pass, limit, validate}) do
  query = [length: limit, validate_utf8: validate]

  if match?(%kind{} when kind in :temper_unfetched_types, conn.body_params) and Temper.Portable.parses_body(conn.method) do
    conn = Temper.Connection.fetch_query_params(conn, query)

    case List.keyfind(conn.req_headers, "content-type", 0) do
      nil ->
        finish(conn, %{}, query)

      {_, raw} ->
        media =
          case Temper.Media.content_type(raw) do
            {:ok, type, subtype, params} -> {type, subtype, params}
            :error -> {raw, "", %{}}
          end

        case try_parsers({:next, conn}, parsers, media) do
          {:ok, body, next} ->
            finish(next, body, query)

          {:next, next} ->
            {type, subtype, _} = media

            if Temper.Portable.accepts_media(type, subtype, pass) do
              merge_params(next, %{}, query)
            else
              raise :temper_unsupported_media, media_type: "#{type}/#{subtype}"
            end

          {:error, :too_large, _} ->
            raise :temper_too_large
        end
    end
  else
    finish(conn, fetched(conn.body_params), query)
  end
end

defp invoke_parser({:next, conn}, {parser, opts}, {type, subtype, params}),
  do: parser.parse(conn, type, subtype, params, opts)

defp finish(conn, body, query), do: %{merge_params(conn, body, query) | body_params: body}

defp merge_params(conn, body, query) do
  existing = fetched(conn.params)
  path = conn.path_params
  conn = Temper.Connection.fetch_query_params(conn, query)
  %{conn | params: Temper.Portable.parser_params(conn.query_params, existing, body, path)}
end

defp fetched(%kind{}) when kind in :temper_unfetched_types, do: %{}
defp fetched(params), do: params
