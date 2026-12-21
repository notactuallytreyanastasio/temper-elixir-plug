defmodule Consumer.OrderBook do
  # Each listener owns a separate table. Retry a pure transition if another
  # request committed a newer snapshot before this request could write.
  def new, do: :ets.new(:order_book, [:public, :set])

  def call(conn, table, id, orders, api) do
    prepared = orders.prepare_submission(conn)
    note = Map.get(prepared.body_params, "note")
    text = if is_binary(note), do: note
    change = update(table, {orders, id}, &orders.transition(&1, prepared.method, text))
    api.send_resp(prepared, change.status, change.body)
  end

  defp update(table, key, transition) do
    current =
      case :ets.lookup(table, key) do
        [] -> nil
        [{_, value}] -> value
      end

    change = transition.(current)
    if commit(table, key, current, change.next), do: change, else: update(table, key, transition)
  end

  defp commit(_, _, same, same), do: true
  defp commit(table, key, nil, next), do: :ets.insert_new(table, {key, next})

  defp commit(table, key, current, nil) do
    :ets.select_delete(table, [{{key, :"$1"}, [{:==, :"$1", {:const, current}}], [true]}]) == 1
  end

  defp commit(table, key, current, next) do
    :ets.select_replace(table, [
      {{key, :"$1"}, [{:==, :"$1", {:const, current}}], [{:const, {key, next}}]}
    ]) == 1
  end
end
