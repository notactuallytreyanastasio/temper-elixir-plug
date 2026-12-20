defexception [:conn, :kind, :reason, :stack]

@impl true
def message(%{kind: kind, reason: reason, stack: stack}),
  do: Exception.format_banner(kind, reason, stack)

def reraise(%__MODULE__{stack: stack} = error), do: :erlang.raise(:error, error, stack)

@deprecated "Use reraise/1 or reraise/4 instead"
def reraise(conn, kind, reason), do: reraise(conn, kind, reason, [])

def reraise(conn, kind, reason, stack) do
  {reason, stack} =
    Temper.Portable.exception_for_reraise(
      reason,
      stack,
      kind == :error,
      match?(%{__struct__: wrapper, stack: _} when wrapper in [__MODULE__, Plug.Conn.WrapperError], reason),
      & &1.stack,
      &%__MODULE__{conn: conn, kind: :error, reason: &1, stack: &2}
    )

  :erlang.raise(kind, reason, stack)
end
