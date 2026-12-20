def encode(key, opts \\ %{}) when is_map(opts) do
  key = to_string(key)
  value = to_string(Map.get(opts, :value))
  path = to_string(Map.get(opts, :path, "/"))
  domain = opts[:domain]
  expiry = cookie_expiry(opts[:max_age], opts)
  secure = !!Map.get(opts, :secure, false)
  http_only = !!Map.get(opts, :http_only, true)
  same_site = encode_same_site(Map.get(opts, :same_site))
  extra = opts[:extra]

  Temper.Portable.encode_cookie(
    key,
    value,
    path,
    cookie_bytes(domain),
    expiry,
    secure,
    http_only,
    same_site,
    cookie_bytes(extra)
  )
end

defp cookie_bytes(value) when value in [false, nil], do: nil
defp cookie_bytes(value) when is_binary(value), do: value
defp cookie_bytes(value), do: IO.iodata_to_binary([value])

defp encode_same_site(value) when value in [false, nil], do: nil
defp encode_same_site(value) when is_binary(value), do: value

defp cookie_expiry(age, _) when age in [false, nil], do: ""

defp cookie_expiry(age, opts) do
  now = Map.get(opts, :universal_time) || :calendar.universal_time()
  seconds = :calendar.datetime_to_gregorian_seconds(now) + age

  {{year, month, day} = date, {hour, minute, second}} =
    :calendar.gregorian_seconds_to_datetime(seconds)

  Temper.Portable.cookie_expiry(
    :calendar.day_of_the_week(date),
    Integer.to_string(year),
    month,
    day,
    hour,
    minute,
    second,
    Integer.to_string(age)
  )
end
