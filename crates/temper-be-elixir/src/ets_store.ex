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
def put(_conn, nil, data, table) do
  Temper.Portable.reserve_record(
    fn -> Base.encode64(:crypto.strong_rand_bytes(96)) end,
    fn sid -> :ets.insert_new(table, {sid, data, :os.timestamp()}) end,
    fn -> raise FunctionClauseError, module: __MODULE__, function: :put_new, arity: 3 end
  )
end

def put(_conn, sid, data, table) do
  :ets.insert(table, {sid, data, :os.timestamp()})
  sid
end

@impl true
def delete(_conn, sid, table) do
  :ets.delete(table, sid)
  :ok
end
