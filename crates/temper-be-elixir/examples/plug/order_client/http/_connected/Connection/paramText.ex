fn conn, key ->
  case conn.params do
    %{^key => text} when is_binary(text) -> text
    _ -> nil
  end
end
