require Logger

def run(conn, steps, opts \\ [])

def run(%Plug.Conn{halted: true} = conn, _, _), do: conn

def run(%Plug.Conn{} = conn, steps, opts) do
  level = Keyword.get(opts, :log_on_halt)
  Temper.Portable.run_steps(conn, steps, &(&1.halted === true), &invoke_plug(&1, &2, level))
end

defp invoke_plug(conn, {module, opts}, level) when is_atom(module) do
  check_plug_result(module.call(conn, module.init(opts)), module, level)
end

defp invoke_plug(conn, fun, level) when is_function(fun, 1) do
  check_plug_result(fun.(conn), fun, level)
end

defp check_plug_result(%Plug.Conn{halted: true} = conn, plug, level)
     when level not in [false, nil] do
  Logger.log(level, fn ->
    suffix = if is_atom(plug), do: ".call/2", else: ""
    "Plug halted in #{inspect(plug)}#{suffix}"
  end)

  conn
end

defp check_plug_result(%Plug.Conn{} = conn, _, _), do: conn

defp check_plug_result(other, plug, _) do
  raise "expected #{inspect(plug)} to return Plug.Conn, got: #{inspect(other)}"
end
