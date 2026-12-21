fn conn, key ->
  case conn.query_params do
    %{^key => text} when is_binary(text) -> text
    _ -> nil
  end
end
