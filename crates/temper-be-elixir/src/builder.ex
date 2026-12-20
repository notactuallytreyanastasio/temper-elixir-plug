@type plug :: module() | atom()

defmacro __using__(options) do
  quote do
    @behaviour Plug
    @plug_builder_opts unquote(options)
    Module.register_attribute(__MODULE__, :plugs, accumulate: true)
    @before_compile unquote(__MODULE__)
    import Plug.Conn
    import unquote(__MODULE__), only: [plug: 1, plug: 2, builder_opts: 0]

    def init(options), do: options
    def call(conn, options), do: plug_builder_call(conn, options)
    defoverridable Plug
  end
end

defmacro plug(name, options \\ []) do
  # Runtime module references must not become compile-time dependencies.
  env = %{__CALLER__ | function: {:init, 1}}

  expand = fn
    {:__aliases__, _, _} = alias_ast -> Macro.expand(alias_ast, env)
    node -> node
  end

  name = expand.(name)

  options =
    if is_atom(name) and not module_step?(name) and Macro.quoted_literal?(options),
      do: Macro.prewalk(options, expand),
      else: options

  quote do
    @plugs {unquote(name), unquote(options), true}
  end
end

@deprecated "Pass :copy_opts_to_assign on \"use Plug.Builder\""
defmacro builder_opts do
  quote do: unquote(__MODULE__).__builder_opts__(__MODULE__)
end

def __builder_opts__(module) do
  Module.get_attribute(module, :plug_builder_ref) || begin_options(module)
end

defp begin_options(module) do
  marker = make_ref()
  Module.put_attribute(module, :plug_builder_ref, marker)
  marker
end

# Replace only the unique marker from this module, including nested options.
defp substitute(marker, marker), do: {:unquote, [], [quote(do: opts)]}

defp substitute(tuple, marker) when is_tuple(tuple),
  do: tuple |> Tuple.to_list() |> substitute(marker) |> List.to_tuple()

defp substitute(map, marker) when is_map(map),
  do: map |> Map.to_list() |> substitute(marker) |> Map.new()

defp substitute(list, marker) when is_list(list), do: Enum.map(list, &substitute(&1, marker))
defp substitute(value, _marker), do: value

defmacro __before_compile__(env) do
  plugs = Module.get_attribute(env.module, :plugs)
  options = Module.get_attribute(env.module, :plug_builder_opts)
  marker = Module.get_attribute(env.module, :plug_builder_ref)
  steps = if marker, do: substitute(plugs, marker), else: plugs
  {conn, body} = compile(env, steps, options)

  dependencies =
    for {plug, _, _} <- steps, options[:init_mode] != :runtime, module_step?(plug) do
      quote do: unquote(plug).__info__(:module)
    end

  entry =
    if key = options[:copy_opts_to_assign] do
      quote do
        unquote(conn) = Temper.Connection.assign(unquote(conn), unquote(key), opts)
        unquote(body)
      end
    else
      body
    end

  quote do
    unquote_splicing(dependencies)
    defp plug_builder_call(unquote(conn), opts), do: unquote(entry)
  end
end

defp module_step?(name), do: String.starts_with?(Atom.to_string(name), "Elixir.")

@spec compile(Macro.Env.t(), [{plug(), Plug.opts(), Macro.t()}], Keyword.t()) :: {Macro.t(), Macro.t()}
def compile(env, reversed, options) do
  mode = options[:init_mode] || :compile

  unless mode in [:compile, :runtime] do
    raise ArgumentError, """
    invalid :init_mode when compiling #{inspect(env.module)}.

    Supported values include :compile or :runtime. Got: #{inspect(mode)}
    """
  end

  conn = quote do: conn

  wrap = fn kind ->
    fn {name, opts, guard}, tail ->
      call = invoke(kind, name, opts, env)
      step(name, kind, call, guard, tail, env.module, options[:log_on_halt])
    end
  end

  body =
    Temper.Portable.compile_pipeline(
      reversed,
      conn,
      mode == :runtime,
      fn {name, _, _} -> module_step?(name) end,
      wrap.(:local),
      wrap.(:compile),
      wrap.(:runtime)
    )

  {conn, body}
end

defp invoke(:local, name, options, _) do
  quote do: unquote(name)(conn, unquote(Macro.escape(options, unquote: true)))
end

defp invoke(:runtime, name, options, _) do
  quote do:
          unquote(name).call(
            conn,
            unquote(name).init(unquote(Macro.escape(options, unquote: true)))
          )
end

defp invoke(:compile, name, options, env) do
  initialized = name.init(options)

  unless function_exported?(name, :call, 2),
    do: raise(ArgumentError, "#{inspect(name)} plug must implement call/2")

  # compile/3 also runs independently of the __before_compile__ hook.
  parts = Enum.map(Module.split(name), &String.to_atom/1)
  Macro.expand({:__aliases__, [line: env.line], [Elixir | parts]}, env)
  quote do: unquote(name).call(conn, unquote(Macro.escape(initialized, unquote: true)))
end

defp step(name, kind, call, guard, tail, owner, level) do
  guarded =
    if guard == true do
      call
    else
      quote do
        case true do
          true when unquote(guard) -> unquote(call)
          true -> conn
        end
      end
    end

  label = if kind == :local, do: "#{name}/2", else: "#{inspect(name)}.call/2"

  error =
    "expected #{label} to return a Plug.Conn, all plugs must receive a connection (conn) and return a connection, got: "

  log =
    if level do
      target = if kind == :local, do: "#{inspect(name)}/2", else: label
      message = "#{inspect(owner)} halted in #{target}"

      quote do
        require Logger
        _ = Logger.unquote(level)(unquote(message))
      end
    end

  quote generated: true do
    case unquote(guarded) do
      %Plug.Conn{halted: true} = conn ->
        unquote(log)
        conn

      %Plug.Conn{} = conn ->
        unquote(tail)

      other ->
        raise unquote(error) <> inspect(other)
    end
  end
end
