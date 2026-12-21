fn conn, body_limit, query_limit ->
  options = Temper.Plug.Parsers.init(
    parsers: [:urlencoded],
    length: body_limit,
    query_string_length: query_limit
  )

  Temper.Plug.Parsers.call(conn, options)
end
