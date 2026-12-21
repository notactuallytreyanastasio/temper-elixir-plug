fn conn, body_limit, query_limit ->
  options = OrderPlug.Parsers.init(
    parsers: [:urlencoded],
    length: body_limit,
    read_length: body_limit + 1,
    query_string_length: query_limit
  )

  OrderPlug.Parsers.call(conn, options)
end
