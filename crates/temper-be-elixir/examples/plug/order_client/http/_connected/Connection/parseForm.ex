fn conn, body_limit, query_limit ->
  options = Temper.Plug.Parsers.init(
    parsers: [:urlencoded],
    length: body_limit,
    read_length: body_limit + 1,
    query_string_length: query_limit
  )

  Temper.Plug.Parsers.call(conn, options)
end
