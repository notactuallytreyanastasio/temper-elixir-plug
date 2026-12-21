defmodule Consumer.ReferenceOffers do
  alias Plug.Conn.Utils

  def order_preconditions(required, _, nil), do: {required == [], false}

  def order_preconditions(required, excluded, tag) do
    allowed = required == [] or catalog_replace(required, tag, false, true) == {204, true}
    {allowed, catalog_not_modified(excluded, tag)}
  end

  def catalog_not_modified(headers, tag) do
    Enum.map(headers, &String.trim/1) == ["*"] or
      Enum.any?(headers, fn field ->
        Regex.scan(~r/(?:^|,)[ \t]*(?:W\/)?("[^"]*")[ \t]*(?=,|$)/, field,
          capture: :all_but_first
        )
        |> Enum.member?([tag])
      end)
  end

  def limit_upload(cursor, remaining, pending, advance, size) do
    if pending.(cursor) do
      next = advance.(cursor)
      left = remaining - size.(next)

      if left < 0 do
        %{cursor: next, too_large: true}
      else
        limit_upload(next, left, pending, advance, size)
      end
    else
      %{cursor: cursor, too_large: false}
    end
  end

  def catalog_replace([], _, current, _), do: {428, current}

  def catalog_replace(headers, tag, current, proposed) do
    strong = fn field ->
      Regex.scan(~r/(?:^|,)[ \t]*("[^"]*")[ \t]*(?=,|$)/, field, capture: :all_but_first)
      |> Enum.member?([tag])
    end

    if Enum.map(headers, &String.trim/1) == ["*"] or Enum.any?(headers, strong),
      do: {204, proposed},
      else: {412, current}
  end

  def offer_quality([], _, _), do: 1000

  def offer_quality(headers, major, minor) do
    ranges =
      for header <- headers,
          item <- Utils.list(header),
          {:ok, type, sub, fields} <- [Utils.media_type(item)],
          type in ["*", major],
          sub in ["*", minor] do
        {type <> "/" <> sub, Map.get(fields, "q", "1")}
      end

    [major <> "/" <> minor, major <> "/*", "*/*"]
    |> Enum.find_value(&List.keyfind(ranges, &1, 0))
    |> case do
      nil ->
        0

      {_, value} ->
        cond do
          Regex.match?(~r/\A1(?:\.0{0,3})?\z/, value) ->
            1000

          Regex.match?(~r/\A0\.[0-9]{0,3}\z/, value) ->
            "0." <> digits = value
            digits |> String.pad_trailing(3, "0") |> String.to_integer()

          true ->
            0
        end
    end
  end
end
