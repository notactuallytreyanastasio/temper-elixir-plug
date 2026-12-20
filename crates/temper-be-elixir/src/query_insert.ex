  Temper.Portable.query_groups(
    root, segments, {decoder, :root}, value,
    &byte_size/1, &binary_part(key, 0, &1),
    &Map.has_key?/2, &Map.put(&1, &2, []),
    &[:pointer | &1], &record_field/4
  )
