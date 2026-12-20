@type opts :: binary() | tuple() | atom() | integer() | float() | [opts()] | %{optional(opts()) => opts()} | MapSet.t()
@callback init(opts()) :: opts()
@callback call(conn :: Plug.Conn.t(), opts()) :: Plug.Conn.t()

require Logger

@spec run(Plug.Conn.t(), [{module(), opts()} | (Plug.Conn.t() -> Plug.Conn.t())], Keyword.t()) :: Plug.Conn.t()
def run(conn, steps, opts \\ [])

def run(%Plug.Conn{halted: true} = conn, _, _), do: conn

def run(%Plug.Conn{} = conn, steps, opts) do
  level = Keyword.get(opts, :log_on_halt)
  :temper_traversal
end

defp invoke_plug(conn, {module, opts}) when is_atom(module) do
  module.call(conn, module.init(opts))
end

defp invoke_plug(conn, fun) when is_function(fun, 1) do
  fun.(conn)
end

defp check_plug_result(%Plug.Conn{halted: true} = conn, plug, level)
     when level not in [false, nil] do
  Logger.log(level, fn ->
    case plug do
      {mod, _} -> "Plug halted in #{inspect(mod)}.call/2"
      fun -> "Plug halted in #{inspect(fun)}"
    end
  end)

  conn
end

defp check_plug_result(%Plug.Conn{} = conn, _, _), do: conn

defp check_plug_result(other, plug, _) do
  target = if is_tuple(plug), do: elem(plug, 0), else: plug
  raise "expected #{inspect(target)} to return Plug.Conn, got: #{inspect(other)}"
end
