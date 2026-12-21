fn conn, key ->
  # The request owns the temporary file. Read the bounded payload before
  # returning so an asynchronous transport never receives a disappearing path.
  case conn.body_params[key] do
    %kind{path: path} when kind in [Plug.Upload, Temper.Plug.Upload] ->
      Temper.Plug.Conn.send_resp(conn, 200, File.read!(path))
  end
end
