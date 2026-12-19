# Only this boundary knows the host struct, options and parameter representation.
defmodule Temper.Plug.Head do
  @behaviour Plug

  @impl true
  def init([]), do: []

  @impl true
  def call(%Plug.Conn{method: method} = conn, []) do
    %{conn | method: Temper.Middleware.head(method)}
  end

  def call(conn, []), do: conn
end

defmodule Temper.Plug.MethodOverride do
  @behaviour Plug

  @impl true
  def init([]), do: []

  @impl true
  def call(%Plug.Conn{body_params: %{"_method" => value}} = conn, []) when is_binary(value) do
    # BEAM binaries can contain bytes outside Temper's String domain.
    if String.valid?(value) do
      %{conn | method: Temper.Middleware.method_override(conn.method, value)}
    else
      conn
    end
  end

  def call(%Plug.Conn{} = conn, []), do: conn
end

defmodule Temper.Plug.Conn do
  def request_url(%Plug.Conn{} = conn) do
    Temper.Middleware.request_url(
      Atom.to_string(conn.scheme),
      conn.host,
      conn.port,
      conn.request_path,
      conn.query_string
    )
  end
end

defmodule Temper.Plug.Conn.Utils do
  def token(text) when is_binary(text), do: Temper.Middleware.token(text) || false
end
