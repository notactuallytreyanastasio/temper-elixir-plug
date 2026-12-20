@opaque decoder() :: map()

@spec decode(String.t(), keyword(), module(), boolean()) :: %{optional(String.t()) => term()}
def decode(query, initial \\ [], exception \\ Plug.Conn.InvalidQueryError, validate \\ true)

def decode("", initial, _, _), do: Map.new(initial)

def decode(query, initial, exception, validate) when is_binary(query) do
  decoder =
    Temper.Portable.query_pairs(query, decode_init(), fn acc, key, value ->
      key = decode_field(key, exception, validate)
      value = decode_field(value, exception, validate)
      decode_each({key, value}, acc)
    end)

  decode_done(decoder, initial)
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
    true -> validate_utf8!(decoded, exception, "urlencoded params")
    module -> validate_utf8!(decoded, module, "urlencoded params")
  end

  decoded
end

# Keep the decoder interchangeable with Plug's streaming API. Each group
# stores newest entries first. Its parent links it only on first creation.
@spec decode_init() :: decoder()
def decode_init, do: %{root: []}

@spec decode_each({term(), term()}, decoder()) :: decoder()
def decode_each({key, value}, decoder) when is_binary(key) do
  [root | segments] = Temper.Portable.query_path(key)

  # INSERT_FIELD
end

defp record_field(decoder, level, field, value) do
  Map.update!(decoder, level, &[{field, value} | &1])
end
