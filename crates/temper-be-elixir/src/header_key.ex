@uppercase_bytes for(byte <- ?A..?Z, do: <<byte>>)

defp check_header_case!({adapter, _}, key) when adapter in [Temper.TestAdapters] do
  if Application.get_env(:plug, :validate_header_keys_during_test, true) and
       (not is_binary(key) or :binary.match(key, @uppercase_bytes) != :nomatch) do
    raise Plug.Conn.InvalidHeaderError, "header key is not lowercase: " <> inspect(key)
  end
end

defp check_header_case!(_, _), do: :ok
