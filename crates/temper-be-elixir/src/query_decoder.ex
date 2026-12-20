def decode(query, initial \\ [], exception \\ Plug.Conn.InvalidQueryError, validate \\ true)

def decode("", initial, _, _), do: Map.new(initial)

def decode(query, initial, exception, validate) when is_binary(query) do
  decoder =
    Temper.Portable.query_pairs(query, Plug.Conn.Query.decode_init(), fn acc, key, value ->
      key = decode_field(key, exception, validate)
      value = decode_field(value, exception, validate)
      Plug.Conn.Query.decode_each({key, value}, acc)
    end)

  Plug.Conn.Query.decode_done(decoder, initial)
end

defp decode_field(raw, exception, validate) do
  decoded =
    try do
      URI.decode_www_form(raw)
    rescue
      ArgumentError -> raise exception, "invalid urlencoded params, got #{raw}"
    end

  case validate do
    false -> :ok
    true -> Plug.Conn.Utils.validate_utf8!(decoded, exception, "urlencoded params")
    module -> Plug.Conn.Utils.validate_utf8!(decoded, module, "urlencoded params")
  end

  decoded
end
