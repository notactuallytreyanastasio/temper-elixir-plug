@spec send_file(Plug.Conn.t(), Plug.Conn.status(), filename :: binary(), offset :: integer(), length :: integer() | :all) :: Plug.Conn.t() | no_return()
def send_file(conn, status, path, offset \\ 0, length \\ :all)

def send_file(%Plug.Conn{state: state}, status, _, _, _) when state not in @unsent do
  _ = Plug.Conn.Status.code(status)
  raise Plug.Conn.AlreadySentError
end

def send_file(%Plug.Conn{adapter: {_, _}} = conn, status, path, offset, length)
    when is_binary(path) do
  if Temper.Portable.invalid_file_path(path) do
    raise ArgumentError, "cannot send_file/5 with null byte"
  end

  ready = %{conn | status: Plug.Conn.Status.code(status), resp_body: nil, state: :set_file}
  deliver_response(ready, {path, offset, length})
end
