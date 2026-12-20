defmacro __using__(options) do
  quote do
    import unquote(__MODULE__)
    @before_compile unquote(__MODULE__)
    use Plug.Builder, unquote(options)

    def match(conn, _options) do
      do_match(conn, conn.method, Temper.Utils.decode_path_info!(conn), conn.host)
    end

    def dispatch(conn, options), do: unquote(__MODULE__).__dispatch__(conn, options, __MODULE__)
    defoverridable match: 2, dispatch: 2
  end
end

defmacro __before_compile__(env) do
  unless Module.defines?(env.module, {:do_match, 4}) do
    raise "no routes defined in module #{inspect(env.module)} using Plug.Router"
  end

  quote do
    import unquote(__MODULE__), only: []
  end
end

def match_path(%Plug.Conn{private: private}), do: elem(Map.fetch!(private, :plug_route), 0)

def __dispatch__(conn, options, router) do
  {path, callback} = Map.fetch!(conn.private, :plug_route)
  metadata = %{conn: conn, route: path, router: router}

  try do
    :telemetry.span([:plug, :router_dispatch], metadata, fn ->
      result = callback.(conn, options)
      {result, %{metadata | conn: result}}
    end)
  catch
    kind, reason -> Temper.Wrapper.reraise(conn, kind, reason, __STACKTRACE__)
  end
end

def __prepare__(conn, path, params, private, assigns, callback) do
  conn = if private, do: Temper.Connection.merge_private(conn, private), else: conn
  conn = if assigns, do: Temper.Connection.merge_assigns(conn, assigns), else: conn

  base =
    case conn.private do
      %{plug_route: {previous, _}} -> previous
      _ -> nil
    end

  route = Temper.Portable.nested_route(base, path)

  merge = fn
    %kind{} when kind in :temper_unfetched_types -> params
    fetched -> Map.merge(fetched, params)
  end

  conn = %{conn | params: merge.(conn.params), path_params: merge.(conn.path_params)}
  Temper.Connection.put_private(conn, :plug_route, {route, callback})
end

for verb <- [:match, :get, :head, :post, :put, :patch, :delete, :options] do
  defmacro unquote(verb)(path, options, block \\ []) do
    declare(unquote(verb), path, options, block)
  end
end

defmacro forward(path, options), do: declare(:forward, path, options, [])

# Keep the route expression in the caller's module scope. Options may refer to
# module attributes or earlier bindings. The body only runs at dispatch.
defp declare(verb, expr, options, block) do
  {path, guard} =
    case expr do
      {:when, _, [path, guard]} -> {path, guard}
      _ -> {expr, true}
    end

  path =
    case path do
      {:_, _, context} when is_atom(context) -> "/*_path"
      _ -> path
    end

  {body, options} =
    cond do
      verb == :forward ->
        {nil, options}

      Keyword.has_key?(block, :do) ->
        {handler(block[:do]), options}

      Keyword.has_key?(options, :do) ->
        {body, opts} = Keyword.pop(options, :do)
        {handler(body), opts}

      options[:to] ->
        {nil, options}

      true ->
        raise ArgumentError, "expected one of :to or :do to be given as option"
    end

  quote bind_quoted: [
          compiler: __MODULE__,
          verb: verb,
          path: path,
          options: options,
          guard: Macro.escape(guard, unquote: true),
          body: Macro.escape(body, unquote: true)
        ] do
    {path, method, pattern, host, condition, trims, params, callback} =
      compiler.__clause__(__MODULE__, verb, path, options, guard, body)

    defp do_match(conn, unquote(method), unquote(pattern), unquote(host))
         when unquote(condition) do
      unquote_splicing(trims)

      unquote(compiler).__prepare__(
        conn,
        unquote(path),
        unquote(params),
        unquote(Macro.escape(options[:private])),
        unquote(Macro.escape(options[:assigns])),
        unquote(callback)
      )
    end
  end
end

defp handler(body) do
  quote do
    fn var!(conn), var!(opts) ->
      _ = var!(opts)
      unquote(body)
    end
  end
end

def __clause__(module, verb, path, options, guard, body) do
  via = if verb in [:match, :forward], do: options[:via], else: verb
  methods = via |> List.wrap() |> Enum.map(&Temper.Utils.normalize_method/1)

  {method, guard} =
    Temper.Portable.route_methods(methods, {quote(do: _), guard}, &{&1, guard}, fn many ->
      check = quote do: method in unquote(many)
      combined = if guard == true, do: check, else: quote(do: unquote(check) and unquote(guard))
      {quote(do: method), combined}
    end)

  path = if verb == :forward, do: path <> "/*glob", else: path
  {names, pattern, condition, trims} = Temper.Utils.build_path_clause(path, guard)
  host = Temper.Utils.build_host_match(options[:host])
  params = {:%{}, [], Temper.Utils.build_path_params_match(names)}
  callback = body || target(module, verb, options)
  {path, method, pattern, host, condition, trims, params, callback}
end

defp target(module, :forward, options) do
  plug = options[:to]

  if is_nil(plug) or not is_atom(plug),
    do: raise(ArgumentError, "expected :to to be an alias or an atom")

  rest = Keyword.drop(options, [:to, :via, :host, :private, :assigns])
  opts = Keyword.get(rest, :init_opts, rest)

  {target, init} =
    if String.starts_with?(Atom.to_string(plug), "Elixir.") do
      {plug, plug.init(opts)}
    else
      {{module, plug}, opts}
    end

  quote do
    fn conn, _ ->
      Temper.Forward.forward(
        conn,
        var!(glob),
        unquote(Macro.escape(target)),
        unquote(Macro.escape(init))
      )
    end
  end
end

defp target(module, _, options) do
  plug = Keyword.fetch!(options, :to)
  opts = Keyword.get(options, :init_opts, [])

  if String.starts_with?(Atom.to_string(plug), "Elixir.") do
    init =
      if Module.get_attribute(module, :plug_builder_opts)[:init_mode] == :runtime do
        quote do: unquote(plug).init(unquote(Macro.escape(opts)))
      else
        Macro.escape(plug.init(opts))
      end

    quote do
      fn conn, _ -> unquote(plug).call(conn, unquote(init)) end
    end
  else
    quote do
      fn conn, _ -> unquote(plug)(conn, unquote(Macro.escape(opts))) end
    end
  end
end
