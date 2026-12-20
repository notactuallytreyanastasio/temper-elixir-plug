@doc false
@deprecated "Call assign + Task.async instead"
def async_assign(%Plug.Conn{} = conn, key, fun) when is_atom(key) and is_function(fun, 0),
  do: assign(conn, key, Task.async(fun))

@doc false
@deprecated "Fetch the assign and call Task.await instead"
def await_assign(%Plug.Conn{} = conn, key, timeout \\ 5000) when is_atom(key) do
  task = Map.fetch!(conn.assigns, key)
  assign(conn, key, Task.await(task, timeout))
end
