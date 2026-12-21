defmodule Consumer.OrderBook do
  # Each listener owns a separate table. A deleted order keeps its generation
  # so recreating identical content cannot resurrect an old validator.
  def new, do: :ets.new(:order_book, [:public, :set])

  def call(conn, table, id, orders, api, matcher) do
    prepared = orders.prepare_submission(conn)
    note = Map.get(prepared.body_params, "note")
    text = if is_binary(note), do: note
    conditions = api.get_req_header(prepared, "if-match")
    exclusions = api.get_req_header(prepared, "if-none-match")

    transition = fn current, tag ->
      allowed = matches?(matcher, conditions, tag)
      excluded = tag != nil and matcher.catalog_not_modified(exclusions, tag)
      orders.checked_transition(current, prepared.method, text, allowed, excluded)
    end

    {status, body, tag} = update(table, {orders, id}, transition)

    # PUT transforms the submitted form. Fetch its validator on a subsequent GET.
    reply =
      if tag && prepared.method in ["GET", "HEAD", "POST"],
        do: api.put_resp_header(prepared, "etag", tag),
        else: prepared

    api.send_resp(reply, status, body)
  end

  defp update(table, {_, id} = key, transition) do
    {generation, current} =
      case :ets.lookup(table, key) do
        [] -> {0, nil}
        [{_, version, value}] -> {version, value}
      end

    validator = tag(id, generation, current)
    change = transition.(current, validator)

    cond do
      change.status >= 400 ->
        {change.status, change.body, nil}

      current === change.next ->
        {change.status, change.body, validator}

      commit(table, key, generation, change.next) ->
        {change.status, change.body, tag(id, generation + 1, change.next)}

      true ->
        # Retry both validation and the transition against the new generation.
        update(table, key, transition)
    end
  end

  defp tag(_, _, nil), do: nil

  defp tag(id, generation, _),
    do: ~s("order-#{Base.url_encode64(id, padding: false)}-#{generation}")

  defp matches?(_, [], _), do: true
  defp matches?(_, _, nil), do: false

  defp matches?(matcher, conditions, tag) do
    matcher.catalog_replace(conditions, tag, false, true) == {204, true}
  end

  defp commit(table, key, 0, next), do: :ets.insert_new(table, {key, 1, next})

  defp commit(table, key, generation, next) do
    row = {key, generation + 1, next}
    :ets.select_replace(table, [{{key, generation, :_}, [], [{:const, row}]}]) == 1
  end
end
