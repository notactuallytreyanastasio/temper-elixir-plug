  {{decoder, level}, field} =
    Temper.Portable.query_groups(root, segments, {decoder, :root}, &byte_size/1, fn
      {acc, level}, size, field ->
        group = binary_part(key, 0, size)

        if Map.has_key?(acc, group) do
          {acc, group}
        else
          linked = record_field(acc, level, field, [:pointer | group])
          {Map.put(linked, group, []), group}
        end
    end)

  record_field(decoder, level, field, value)
