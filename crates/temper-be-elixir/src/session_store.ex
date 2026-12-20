@type sid :: term() | nil
@type cookie :: binary()
@type session :: map()

@callback init(opts :: Plug.opts()) :: Plug.opts()
@callback get(conn :: Plug.Conn.t(), cookie(), opts :: Plug.opts()) :: {sid(), session()}
@callback put(conn :: Plug.Conn.t(), sid(), any(), opts :: Plug.opts()) :: cookie()
@callback delete(conn :: Plug.Conn.t(), sid(), opts :: Plug.opts()) :: :ok
