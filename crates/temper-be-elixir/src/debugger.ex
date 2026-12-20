require Logger

defmacro __using__(opts) do
  quote do
    @plug_debugger unquote(opts)
    @before_compile unquote(__MODULE__)
  end
end

defmacro __before_compile__(_env) do
  quote location: :keep do
    defoverridable call: 2

    def call(conn, opts) do
      case conn do
        %Plug.Conn{method: "POST", path_info: ["__plug__", "debugger", "action"]} ->
          unquote(__MODULE__).run_action(conn)

        %Plug.Conn{} ->
          super(conn, opts)
      end
    rescue
      wrapped in [Temper.Wrapper, Plug.Conn.WrapperError] ->
        unquote(__MODULE__).__catch__(
          wrapped.conn,
          wrapped.kind,
          wrapped.reason,
          wrapped.stack,
          @plug_debugger
        )
    catch
      kind, reason ->
        unquote(__MODULE__).__catch__(conn, kind, reason, __STACKTRACE__, @plug_debugger)
    end
  end
end

@doc false
def __catch__(conn, kind, reason, stack, opts) do
  normalized = Exception.normalize(kind, reason, stack)

  Temper.Portable.debugger_catch(
    kind == :error,
    fn -> Temper.Protocol.status(normalized) end,
    &sent?/0,
    fn status -> render(conn, status, kind, normalized, stack, opts) end,
    fn _ -> Logger.debug(Exception.format(kind, normalized, stack)) end
  )

  :erlang.raise(kind, normalized, stack)
end

defp sent? do
  receive do
    {:plug_conn, :sent} = message ->
      send(self(), message)
      true
  after
    0 -> false
  end
end

@doc false
def render(%Plug.Conn{} = conn, status, kind, reason, stack, opts) do
  session =
    if conn.private[:plug_session_fetch] do
      conn |> Temper.Connection.fetch_session() |> Temper.Connection.get_session()
    end

  params = query_params(conn)
  {title, message} = info(kind, reason)
  html = Temper.Portable.debugger_html(Temper.Connection.get_req_header(conn, "accept"))
  origin = "#{conn.scheme}://#{conn.host}:#{conn.port}"
  headers = Enum.sort(conn.req_headers)
  formatted = Exception.format(kind, reason, stack)

  markdown =
    Temper.Portable.debugger_markdown(
      title,
      conn.method,
      conn.request_path,
      formatted,
      inspect(params),
      origin,
      conn.query_string,
      headers,
      inspect(session),
      not html
    )

  if html do
    ready =
      conn
      |> Temper.Connection.put_resp_content_type("text/html")
      |> Temper.Connection.delete_resp_header("content-security-policy")

    actions = action_forms(reason, ready)
    heading = escape("#{title} at #{conn.method} #{conn.request_path}")

    banner =
      case Keyword.fetch(opts, :banner) do
        :error ->
          ""

        {:ok, {mod, fun, args}} ->
          apply(mod, fun, [ready, status, kind, reason, stack | args])

        {:ok, other} ->
          raise ArgumentError,
                "expected :banner to be an MFA ({module, func, args}), got: #{inspect(other)}"
      end

    primary = escape(get_in(opts, [:style, :primary]) || "#3f365f")

    body = [
      "<!doctype html><html><head><meta charset=\"utf-8\"><title>",
      heading,
      "</title><style>h1 {color: ",
      primary,
      "} .-highlight {background: #fff1a8;color: #242424} .ln {user-select:none;opacity:.7} details {margin:.6em 0} summary {cursor:pointer}</style></head><body>",
      banner || "",
      "<h1>",
      heading,
      "</h1><pre>",
      linked_message(message),
      "</pre><pre>",
      escape(formatted),
      "</pre>",
      actions,
      frames(stack, opts[:otp_app]),
      section("Params", inspect(params)),
      section("Request info", origin <> conn.request_path <> "\n" <> conn.query_string),
      section("Headers", Enum.map_join(headers, "\n", fn {k, v} -> k <> ": " <> v end)),
      section("Session", inspect(session)),
      "<button type=\"button\" onclick=\"navigator.clipboard.writeText(this.nextElementSibling.value)\">Copy markdown</button>",
      "<textarea hidden role=\"copy-contents\">",
      escape(markdown),
      "</textarea></body></html>"
    ]

    Temper.Connection.send_resp(ready, status, IO.iodata_to_binary(body))
  else
    conn
    |> Temper.Connection.put_resp_content_type("text/markdown")
    |> Temper.Connection.send_resp(status, markdown)
  end
end

defp escape(text), do: Temper.Escape.html_escape(text)

defp section(label, data),
  do: ["<details><summary>", label, "</summary><pre>", escape(data), "</pre></details>"]

defp info(:error, reason), do: {inspect(reason.__struct__), Exception.message(reason)}
defp info(:throw, reason), do: {"unhandled throw", inspect(reason)}
defp info(:exit, reason), do: {"unhandled exit", Exception.format_exit(reason)}

defp query_params(conn) do
  Temper.Connection.fetch_query_params(conn).params
rescue
  Plug.Conn.InvalidQueryError ->
    case conn.params do
      %kind{} when kind in :temper_unfetched_types -> %{}
      params -> params
    end
end

@spec get_mfa(term()) :: {:ok, module(), atom(), integer()} | :error
def get_mfa(capture) when is_binary(capture) do
  Temper.Portable.debugger_reference(capture, :error, &resolve_reference/3)
end

def get_mfa(_), do: :error

defp resolve_reference(parts, member, digits) do
  case Integer.parse(digits) do
    {arity, ""} -> {:ok, Module.safe_concat(parts), String.to_existing_atom(member), arity}
    _ -> :error
  end
rescue
  ArgumentError -> :error
end

@reference ~r/`[A-Z][A-Za-z0-9_.]+\.[a-z][A-Za-z0-9_!?]*\/\d+`/
defp linked_message(message) do
  @reference
  |> Regex.split(message, include_captures: true, trim: true)
  |> Enum.map(&link_fragment/1)
end

defp link_fragment("`" <> rest = text) do
  reference = String.trim_trailing(rest, "`")

  with {:ok, module, name, arity} <- get_mfa(reference),
       url when is_binary(url) <- documentation_url(module, name, arity) do
    ["<a href=\"", escape(url), "\" target=\"_blank\">`", escape(reference), "`</a>"]
  else
    _ -> escape(text)
  end
end

defp link_fragment(text), do: escape(text)

defp documentation_url(module, name, arity) do
  with app when not is_nil(app) <- Application.get_application(module),
       {:ok, version} <- :application.get_key(app, :vsn),
       {:docs_v1, _, _, _, visibility, _, entries} when visibility != :hidden <-
         Code.fetch_docs(module),
       true <-
         Enum.any?(entries, fn
           {{kind, ^name, ^arity}, _, _, doc, _}
           when kind in [:function, :macro] and doc not in [:hidden, :none] ->
             true

           _ ->
             false
         end) do
    release = version |> List.to_string() |> String.split("-", parts: 2) |> hd()
    member = URI.encode(Atom.to_string(name))
    "https://hexdocs.pm/#{app}/#{release}/#{inspect(module)}.html##{member}/#{arity}"
  else
    _ -> nil
  end
end

defp frames([], _), do: []

defp frames(stack, root) do
  editor = System.get_env("PLUG_EDITOR")
  ["<section><h2>Stack trace</h2>", Enum.map(stack, &frame(&1, root, editor)), "</section>"]
end

defp frame(entry, root, editor) do
  {module, label, location, doc} = frame_info(entry)
  app = if module, do: Application.get_application(module)
  file = to_string(location[:file] || "nofile")
  line = location[:line]
  source = source_path(module, app, file)
  context = if app && app == root, do: "-app", else: "-all"

  [
    "<details class=\"stack-trace-item ",
    context,
    "\"><summary>",
    if(app, do: ["<span class=\"app\">", escape(to_string(app)), "</span> "], else: []),
    "<span class=\"filename\">",
    escape(file),
    if(line, do: ["<span class=\"line\">:", escape(to_string(line)), "</span>"], else: []),
    "</span> <span class=\"info\">",
    escape(label),
    "</span></summary>",
    editor_link(editor, source, file, line),
    if(doc, do: [" <a href=\"", escape(doc), "\">Documentation</a>"], else: []),
    snippet(source, line),
    "</details>"
  ]
end

defp frame_info({module, :__MODULE__, 0, loc}),
  do: {module, inspect(module) <> " (module)", loc, nil}

defp frame_info({_, :__MODULE__, 1, loc}), do: {nil, "(module)", loc, nil}
defp frame_info({_, :__FILE__, 1, loc}), do: {nil, "(file)", loc, nil}

defp frame_info({module, fun, args, loc}) do
  arity = if is_list(args), do: length(args), else: args
  {module, Exception.format_mfa(module, fun, arity), loc, documentation_url(module, fun, arity)}
end

defp frame_info({fun, arity, loc}), do: {nil, Exception.format_fa(fun, arity), loc, nil}

defp source_path(module, app, file) do
  umbrella = "apps/#{app}/#{file}"

  cond do
    File.regular?(file) ->
      file

    app && File.regular?(umbrella) ->
      umbrella

    module && Code.ensure_loaded?(module) ->
      to_string(module.module_info(:compile)[:source] || file)

    true ->
      file
  end
end

defp editor_link(nil, _, _, _), do: []

defp editor_link(template, source, file, line) do
  href =
    template
    |> :binary.replace("__FILE__", URI.encode(Path.expand(source)))
    |> :binary.replace("__RELATIVEFILE__", URI.encode(file))
    |> :binary.replace("__LINE__", to_string(line))

  ["<a href=\"", escape(href), "\">Open in editor</a>"]
end

defp snippet(source, line) when is_integer(line) and line in 1..2_147_483_647 do
  if File.regular?(source) do
    {offset, count} = Temper.Portable.debugger_snippet(line)

    rows =
      source
      |> File.stream!()
      |> Stream.drop(offset)
      |> Stream.take(count)
      |> Stream.with_index(offset + 1)
      |> Enum.map(fn {text, number} ->
        [
          "<span class=\"line",
          if(number == line, do: " -highlight", else: ""),
          "\"><span class=\"ln\">",
          Integer.to_string(number),
          "</span> <span class=\"code\">",
          escape(String.trim_trailing(text)),
          "</span></span>\n"
        ]
      end)

    if rows == [], do: [], else: ["<pre>", rows, "</pre>"]
  else
    []
  end
rescue
  File.Error -> []
end

defp snippet(_, _), do: []

@action_salt "plug-debugger-actions"

@doc false
def encoded_actions_for_exception(exception, conn) do
  Temper.Portable.debugger_actions(
    !!conn.secret_key_base,
    fn -> Temper.Protocol.actions(exception) end,
    fn %{label: label, handler: handler} ->
      token = Plug.Crypto.sign(conn.secret_key_base, @action_salt, handler)
      %{label: label, encoded_handler: token}
    end
  )
end

defp action_forms(reason, conn) do
  actions = encoded_actions_for_exception(reason, conn)

  path =
    Temper.Portable.debugger_return_path(
      conn.method,
      conn.request_path,
      conn.query_string,
      fn ->
        case Temper.Connection.get_req_header(conn, "referer") do
          [referer] -> referer
          [] -> "/"
        end
      end
    )

  for %{label: label, encoded_handler: token} <- actions do
    [
      ~s(<form class="action-form" action="/__plug__/debugger/action" method="POST">),
      ~s(<input type="hidden" name="encoded_handler" value="#{escape(token)}">),
      ~s(<input type="hidden" name="last_path" value="#{escape(path)}">),
      ~s(<button class="action-button" type="submit">),
      escape(to_string(label)),
      "</button></form>"
    ]
  end
end

@doc false
def run_action(%Plug.Conn{} = conn) do
  opts = Temper.Parsers.init(parsers: [:urlencoded])
  parsed = Temper.Parsers.call(conn, opts)

  with %{body_params: %{"encoded_handler" => token}, secret_key_base: key}
       when is_binary(token) and is_binary(key) <- parsed,
       {:ok, {module, function, args}}
       when is_atom(module) and is_atom(function) and is_list(args) <-
         Plug.Crypto.verify(key, @action_salt, token) do
    apply(module, function, args)

    parsed
    |> Temper.Connection.put_resp_header("location", parsed.body_params["last_path"] || "/")
    |> Temper.Connection.send_resp(302, "")
    |> Temper.Connection.halt()
  else
    _ -> raise "could not run Plug.Debugger action"
  end
end
