fn conn, key ->
  case conn.body_params[key] do
    %kind{filename: name} when kind in [Plug.Upload, OrderPlug.Upload] ->
      Base.url_encode64(name, padding: false)
    _ -> nil
  end
end
