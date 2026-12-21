fn conn, key ->
  case conn.body_params[key] do
    %kind{content_type: type} when kind in [Plug.Upload, OrderPlug.Upload] -> type
    _ -> nil
  end
end
