# Run after building the example, with the pinned Plug dependency on the code path.
unless Code.ensure_loaded?(:plug_multipart), do: Mix.install([{:plug, "1.18.1"}])

unless Code.ensure_loaded?(Temper.Plug.Multipart) do
  Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
  Code.require_file("temper.out/elixir/middleware/lib/bindings.ex", __DIR__)
end

defmodule MultipartDifferential do
  @prefixes ["", "form-data;name=a;filename=\"", "TEXT/a;K=", "a/b;", "a;", "a/b;k=\""]
  @alphabet [0, 9, 10, 13, 32, 34, 47, 59, 61, 65, 92, 97, 255]
  @functions [
    :parse_content_transfer_encoding,
    :parse_content_type,
    :parse_content_disposition,
    :form_data
  ]

  defp result(mod, fun, input) do
    apply(mod, fun, [input])
  rescue
    e in MatchError -> {:error, MatchError, e.term}
    FunctionClauseError -> {:error, FunctionClauseError}
  end

  def run(count) do
    :rand.seed(:exsss, {501, 7, 14})

    for i <- 1..count do
      tail = for _ <- 1..:rand.uniform(40), into: "", do: <<Enum.random(@alphabet)>>
      input = Enum.random(@prefixes) <> tail

      for fun <- @functions do
        arg = if fun == :form_data, do: [{"content-disposition", input}], else: input
        ref = result(:plug_multipart, fun, arg)
        got = result(Temper.Plug.Multipart, fun, arg)
        if ref !== got, do: raise(inspect({i, fun, arg, ref, got}, limit: :infinity))
      end
    end

    IO.puts("#{count * length(@functions)} multipart comparisons passed")
  end
end

MultipartDifferential.run(10_000)
