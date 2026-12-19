defmodule Temper.Connections do
  defmodule Conn do
    defstruct [:path, :status]

    def new(path, status) do
      %__MODULE__{path: path, status: status}
    end

    def with_status(%__MODULE__{} = conn, code) do
      %{conn | status: code}
    end
  end

  def authorize(conn, allowed) do
    if not allowed, do: Conn.with_status(conn, 403), else: conn
  end

  def respond(conn, found, cached) do
    if found, do: if(cached, do: Conn.with_status(conn, 304), else: conn), else: Conn.with_status(conn, 404)
  end

  def temper_main() do
    nil
  end
end
