defmacro __using__(options) do
  quote do
    import unquote(__MODULE__)
    @plug_router_to %{}
    @before_compile unquote(__MODULE__)
    use Plug.Builder, unquote(options)

    def match(conn, _options) do
      do_match(conn, conn.method, Temper.Utils.decode_path_info!(conn), conn.host)
    end

    def dispatch(%Plug.Conn{} = conn, options) do
      {path, callback} = Map.fetch!(conn.private, :plug_route)
      metadata = %{conn: conn, route: path, router: __MODULE__}

      try do
        :telemetry.span([:plug, :router_dispatch], metadata, fn ->
          result = callback.(conn, options)
          {result, %{metadata | conn: result}}
        end)
      catch
        kind, reason -> Temper.Wrapper.reraise(conn, kind, reason, __STACKTRACE__)
      end
    end

    defoverridable match: 2, dispatch: 2
  end
end

defmacro __before_compile__(env) do
  unless Module.defines?(env.module, {:do_match, 4}) do
    raise "no routes defined in module #{inspect(env.module)} using Plug.Router"
  end

  mode = Module.get_attribute(env.module, :plug_builder_opts)[:init_mode]

  callbacks =
    for {name, {target, options}} <- Module.get_attribute(env.module, :plug_router_to) do
      target_function(name, target, options, mode)
    end

  quote do
    unquote_splicing(callbacks)
    import unquote(__MODULE__), only: []
  end
end

@spec match_path(Plug.Conn.t()) :: String.t()
def match_path(%Plug.Conn{private: private}), do: elem(Map.fetch!(private, :plug_route), 0)

@doc false
def __put_route__(%Plug.Conn{} = conn, path, callback) do
  base =
    case conn.private do
      %{plug_route: {previous, _}} -> previous
      _ -> nil
    end

  route = Temper.Portable.nested_route(base, path)

  Temper.Connection.put_private(conn, :plug_route, {route, callback})
end

for verb <- [:match, :get, :head, :post, :put, :patch, :delete, :options] do
  defmacro unquote(verb)(path, options, block \\ []) do
    declare(unquote(verb), path, options, block)
  end
end

defmacro forward(path, options) do
  quote bind_quoted: [path: path, options: options] do
    {plug, rest} = Keyword.pop(options, :to)

    if is_nil(plug) or not is_atom(plug),
      do: raise(ArgumentError, "expected :to to be an alias or an atom")

    {route, init} = Keyword.split(rest, [:via, :host, :private, :assigns])
    opts = Keyword.get(init, :init_opts, init)

    @temper_forward (if String.starts_with?(Atom.to_string(plug), "Elixir.") do
                       {plug, plug.init(opts)}
                     else
                       {{__MODULE__, plug}, opts}
                     end)

    match path <> "/*glob", route do
      {target, options} = @temper_forward
      Temper.Forward.forward(var!(conn), var!(glob), target, options)
    end
  end
end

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
          verb: if(verb == :match, do: nil, else: verb),
          path: path,
          options: options,
          guard: Macro.escape(guard, unquote: true),
          body: Macro.escape(body, unquote: true)
        ] do
    {callback, options} =
      if body do
        {body, options}
      else
        {name, rest} = compiler.__to__(__MODULE__, options)
        {{:&, [], [{:/, [], [name, 2]}]}, rest}
      end

    {input, method, pattern, trims, pairs, host, condition, private, assigns} =
      compiler.__route__(verb, path, guard, options)

    defp do_match(unquote(input), unquote(method), unquote(pattern), unquote(host))
         when unquote(condition) do
      unquote_splicing(trims)
      unquote(private)
      unquote(assigns)
      params = unquote({:%{}, [], pairs})

      merge = fn
        %kind{} when kind in :temper_unfetched_types -> params
        fetched -> Map.merge(fetched, params)
      end

      conn = unquote(input)
      updated = %{conn | params: merge.(conn.params), path_params: merge.(conn.path_params)}
      unquote(compiler).__put_route__(updated, unquote(path), unquote(callback))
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

@doc false
def __route__(verb, path, guard, options) do
  methods = (verb || options[:via]) |> List.wrap() |> Enum.map(&Temper.Utils.normalize_method/1)
  any = {quote(context: Plug.Router, do: _), guard}

  {method, guard} =
    Temper.Portable.route_methods(methods, any, &{&1, guard}, fn many ->
      variable = Macro.var(:method, Plug.Router)
      check = quote context: Plug.Router, do: unquote(variable) in unquote(many)

      combined =
        if guard == true,
          do: check,
          else: quote(context: Plug.Router, do: unquote(check) and unquote(guard))

      {variable, combined}
    end)

  {names, pattern, condition, trims} = Temper.Utils.build_path_clause(path, guard)
  pairs = Temper.Utils.build_path_params_match(names)
  host = Temper.Utils.build_host_match(options[:host])

  {Macro.var(:conn, Plug.Router), method, pattern, trims, pairs, host, condition,
   merge_field(:private, options[:private]), merge_field(:assigns, options[:assigns])}
end

defp merge_field(key, values) do
  if values do
    quote context: Plug.Router do
      conn = update_in(conn.unquote(key), &Map.merge(&1, unquote(Macro.escape(values))))
    end
  end
end

@doc false
def __to__(module, options) do
  {target, rest} = Keyword.pop(options, :to)
  {opts, route} = Keyword.pop(rest, :init_opts, [])
  targets = Module.get_attribute(module, :plug_router_to)
  name = String.to_atom("plug_router_to_#{map_size(targets)}")
  Module.put_attribute(module, :plug_router_to, Map.put(targets, name, {target, opts}))
  {Macro.var(name, nil), route}
end

defp target_function(name, plug, opts, mode) do
  body =
    cond do
      not String.starts_with?(Atom.to_string(plug), "Elixir.") ->
        quote do: unquote(plug)(conn, unquote(Macro.escape(opts)))

      mode == :runtime ->
        quote do: unquote(plug).call(conn, unquote(plug).init(unquote(Macro.escape(opts))))

      true ->
        init = Macro.escape(plug.init(opts))

        quote do
          require unquote(plug)
          unquote(plug).call(conn, unquote(init))
        end
    end

  quote do
    defp unquote(name)(conn, _opts), do: unquote(body)
  end
end
