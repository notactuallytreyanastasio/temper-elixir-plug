# Run in a separate VM after the pinned behavioral checks. Normalize only
# the generated outer module name. Keep calls to generated dependencies.
[root] = System.argv()
Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
bindings = Path.join(__DIR__, "temper.out/elixir/middleware/lib/bindings.ex")
Code.require_file(bindings)
sources = bindings |> File.read!() |> String.split(~r/^defmodule /m, trim: true)
options = :compile.env_compiler_options()
true = :deterministic in options
metadata = :no_line_info not in options
Code.compiler_options(ignore_module_conflict: true, docs: metadata, debug_info: metadata)

defmodule BeamComparison do
  def compile(module, source, path) do
    [{^module, beam}] = Code.compile_string(source, path)
    [{^module, ^beam}] = Code.compile_string(source, path)
    {:ok, ^module, chunks} = :beam_lib.all_chunks(beam)
    {:ok, {^module, [exports: exports]}} = :beam_lib.chunks(beam, [:exports])
    {:ok, {^module, stripped}} = :beam_lib.strip(beam)
    %{beam: beam, stripped: stripped, chunks: Map.new(chunks), exports: Enum.sort(exports)}
  end

  def compare(module, upstream, generated, metadata) do
    unless upstream.exports == generated.exports do
      raise "public export mismatch for #{inspect(module)}"
    end

    changed =
      (Map.keys(upstream.chunks) ++ Map.keys(generated.chunks))
      |> Enum.uniq()
      |> Enum.sort()
      |> Enum.filter(&(upstream.chunks[&1] != generated.chunks[&1]))

    IO.puts(
      "#{inspect(module)} upstream=#{byte_size(upstream.beam)} generated=#{byte_size(generated.beam)} " <>
        "exact=#{upstream.beam == generated.beam} stripped=#{upstream.stripped == generated.stripped} " <>
        "code=#{same?(upstream, generated, ~c"Code")} debug=#{same?(upstream, generated, ~c"Dbgi")} " <>
        "changed=[#{Enum.join(changed, ",")}]"
    )

    if module == Plug.Head do
      allowed = if metadata, do: [~c"Dbgi", ~c"Docs", ~c"Line"], else: []

      unless changed -- allowed == [] and (metadata or upstream.beam == generated.beam) do
        raise "Plug.Head parity regression"
      end
    end
  end

  defp same?(a, b, key), do: Map.fetch!(a.chunks, key) == Map.fetch!(b.chunks, key)
end

IO.puts(
  "BEAM comparison on Elixir #{System.version()} OTP #{System.otp_release()} metadata=#{metadata}"
)

for {module, file} <- [
      {Plug.Head, "head"},
      {Plug.MethodOverride, "method_override"},
      {Plug.HTML, "html"},
      {Plug.BasicAuth, "basic_auth"}
    ] do
  path = "lib/plug/#{file}.ex"
  prefix = "Temper.#{inspect(module)} do"
  [source] = Enum.filter(sources, &String.starts_with?(&1, prefix))
  generated = "defmodule " <> String.replace_prefix(source, "Temper.", "")
  upstream = File.read!(Path.join(root, path))

  BeamComparison.compare(
    module,
    BeamComparison.compile(module, upstream, path),
    BeamComparison.compile(module, generated, path),
    metadata
  )
end
