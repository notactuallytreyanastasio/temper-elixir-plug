@behaviour Plug.Session.Store

@impl true
def init(opts), do: Keyword.fetch!(opts, :table)

@impl true
def get(_conn, sid, table) do
  record =
    case :ets.lookup(table, sid) do
      [{^sid, data, _}] -> {sid, data}
      [] -> nil
    end

  Temper.Portable.load_record(record, {nil, %{}}, fn ->
    :ets.update_element(table, sid, {3, :os.timestamp()})
  end)
end

@impl true
def put(_conn, sid, data, table) do
  Temper.Portable.save_record(
    sid,
    fn ->
      Temper.Portable.reserve_record(
        fn -> Base.encode64(:crypto.strong_rand_bytes(96)) end,
        fn key -> :ets.insert_new(table, {key, data, :os.timestamp()}) end,
        fn -> put_new(data, table, 100) end
      )
    end,
    fn key -> :ets.insert(table, {key, data, :os.timestamp()}) end
  )
end

# Keep the raw OTP reason and failing arguments visible to catch and rescue.
defp put_new(data, table, attempts) do
  :erlang.error(:function_clause, [data, table, attempts])
end

@impl true
def delete(_conn, sid, table) do
  :ets.delete(table, sid)
  :ok
end
