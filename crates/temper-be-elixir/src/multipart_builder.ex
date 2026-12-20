@type headers :: [{iodata(), iodata()}]

@spec boundary() :: binary()
def boundary do
  Temper.Portable.multipart_boundary(fn count ->
    Base.encode64(:crypto.strong_rand_bytes(count))
  end)
end

@spec first_part(binary(), headers()) :: iodata()
def first_part(boundary, headers), do: frame(boundary, headers, true, false)

@spec part(binary(), headers()) :: iodata()
def part(boundary, headers), do: frame(boundary, headers, false, false)

@spec close(binary()) :: iodata()
def close(boundary), do: frame(boundary, [], false, true)

defp frame(boundary, headers, first, closing) do
  Temper.Portable.multipart_frame(
    boundary,
    headers,
    first,
    closing,
    &Function.identity/1,
    fn rows, newline -> List.foldr(rows, [newline], &Kernel.++/2) end
  )
end
