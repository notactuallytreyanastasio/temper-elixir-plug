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
      super(conn, opts)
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
      "}</style></head><body>",
      banner || "",
      "<h1>",
      heading,
      "</h1><pre>",
      escape(message),
      "</pre><pre>",
      escape(formatted),
      "</pre>",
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
