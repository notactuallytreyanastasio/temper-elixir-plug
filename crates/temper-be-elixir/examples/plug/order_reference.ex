defmodule Consumer.OrderReference do
  def require_order(conn) do
    case Plug.Conn.get_req_header(conn, "x-order-id") do
      [] -> conn |> Plug.Conn.send_resp(400, "missing order") |> Plug.Conn.halt()
      [""] -> conn |> Plug.Conn.send_resp(400, "empty order") |> Plug.Conn.halt()
      [id] -> Plug.Conn.put_resp_header(conn, "x-order-id", id)
      _ -> conn |> Plug.Conn.send_resp(422, "ambiguous order") |> Plug.Conn.halt()
    end
  end

  def audit_order(conn, label) do
    Plug.Conn.register_before_send(conn, &Plug.Conn.put_resp_header(&1, "x-order-audit", label))
  end
end
