@callback handle_errors(Plug.Conn.t(), %{
  kind: :error | :throw | :exit,
  reason: Exception.t() | term(),
  stack: Exception.stacktrace()
}) :: no_return()

defmacro __using__(_opts) do
  quote location: :keep do
    @behaviour unquote(__MODULE__)
    @before_compile unquote(__MODULE__)

    @impl unquote(__MODULE__)
    def handle_errors(conn, _info) do
      Temper.Connection.send_resp(conn, conn.status, "Something went wrong")
    end

    defoverridable handle_errors: 2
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
          wrapped.conn, wrapped.kind, wrapped, wrapped.reason, wrapped.stack, &handle_errors/2
        )
    catch
      kind, reason ->
        unquote(__MODULE__).__catch__(conn, kind, reason, reason, __STACKTRACE__, &handle_errors/2)
    end
  end
end

@doc false
def __catch__(conn, kind, raised, reason, stack, handler) do
  sent =
    receive do
      {:plug_conn, :sent} = notification ->
        send(self(), notification)
        true
    after
      0 -> false
    end

  Temper.Portable.error_response(
    sent,
    kind == :error,
    conn,
    fn -> Exception.normalize(kind, reason, stack) end,
    &Plug.Exception.status/1,
    fn status, normalized ->
      ready = Temper.Connection.put_status(conn, status)
      handler.(ready, %{kind: kind, reason: normalized, stack: stack})
    end
  )

  :erlang.raise(kind, raised, stack)
end
