@behaviour Plug

@impl true
def init(opts) do
  {prefix, rest} = Keyword.pop(opts, :event_prefix)
  unless prefix, do: raise(ArgumentError, ":event_prefix is required")

  unless is_list(prefix) and Enum.all?(prefix, &is_atom/1) do
    raise ArgumentError, "expected :event_prefix to be a list of atoms, got: #{inspect(prefix)}"
  end

  {prefix ++ [:start], prefix ++ [:stop], rest}
end

@impl true
def call(conn, {start_event, stop_event, options}) do
  Temper.Portable.instrument(
    conn,
    fn initial ->
      start = System.monotonic_time()
      metadata = %{conn: initial, options: options}
      :telemetry.execute(start_event, %{system_time: System.system_time()}, metadata)
      start
    end,
    fn updated, start ->
      duration = System.monotonic_time() - start
      :telemetry.execute(stop_event, %{duration: duration}, %{conn: updated, options: options})
    end,
    &Temper.Connection.register_before_send/2
  )
end
