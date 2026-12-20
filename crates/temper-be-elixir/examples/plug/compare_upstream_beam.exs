# Run in a separate VM after the pinned behavioral checks. Normalize only
# the generated outer module name. Keep calls to generated dependencies.
[root] = System.argv()
Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
bindings = Path.join(__DIR__, "temper.out/elixir/middleware/lib/bindings.ex")
Code.require_file(bindings)
sources =
  for file <- [bindings, Path.join(Path.dirname(bindings), "application.ex")],
      source <- String.split(File.read!(file), ~r/^defmodule /m, trim: true),
      do: source
options = :compile.env_compiler_options()
true = :deterministic in options
metadata = :no_line_info not in options
Code.compiler_options(ignore_module_conflict: true, docs: metadata, debug_info: metadata)

defmodule BeamComparison do
  # A pinned file can contain several top-level modules. Slice the original
  # source by parser positions and preserve the original line numbers.
  def source(module, source) do
    case Code.string_to_quoted!(source, token_metadata: true) do
      {:__block__, _, forms} ->
        [meta] = for {:defmodule, meta, [{:__aliases__, _, parts}, _]} <- forms,
                     Module.concat(parts) == module, do: meta
        first = Keyword.fetch!(meta, :line)
        last = Keyword.fetch!(meta[:end], :line)
        lines = String.split(source, "\n")
        String.duplicate("\n", first - 1) <> Enum.join(Enum.slice(lines, (first - 1)..(last - 1)), "\n")

      {:defmodule, _, _} ->
        source
    end
  end

  def compile(module, source, path) do
    # Nested exceptions must compile in their original enclosing module.
    # Select the requested BEAM without rewriting its source or line numbers.
    {^module, beam} = List.keyfind(Code.compile_string(source, path), module, 0)
    {^module, ^beam} = List.keyfind(Code.compile_string(source, path), module, 0)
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

    if module == Plug.Conn.Unfetched do
      for {label, build} <- [upstream: upstream, generated: generated] do
        sizes =
          Enum.map_join(~w(Code ImpT LitT LocT)c, " ", fn key ->
            "#{key}=#{byte_size(Map.fetch!(build.chunks, key))}"
          end)

        {:beam_file, ^module, _, _, _, functions} = :beam_disasm.file(build.beam)
        callbacks =
          for {:function, name, arity, _, instructions} <- functions,
              name in [:fetch, :get, :get_and_update, :pop] do
            "#{name}/#{arity}=#{length(instructions)}"
          end

        IO.puts("  #{label} bytes #{sizes} instructions #{Enum.join(callbacks, " ")}")
      end
    end

    if module in [Plug.Head, Plug.BadRequestError, Plug.TimeoutError, Plug.UploadError,
                  Plug.CSRFProtection.InvalidCSRFTokenError,
                  Plug.CSRFProtection.InvalidCrossOriginRequestError,
                  Plug.Router.InvalidSpecError, Plug.Router.MalformedURIError] do
      exact = not metadata or module in [Plug.Router.InvalidSpecError, Plug.UploadError]
      allowed = if exact, do: [], else: [~c"Dbgi", ~c"Docs", ~c"Line"]

      unless changed -- allowed == [] and (not exact or upstream.beam == generated.beam) do
        raise "#{inspect(module)} parity regression"
      end
    end
  end

  defp same?(a, b, key), do: Map.fetch!(a.chunks, key) == Map.fetch!(b.chunks, key)
end

IO.puts(
  "BEAM comparison on Elixir #{System.version()} OTP #{System.otp_release()} metadata=#{metadata}"
)

for {module, file} <- [
      {Plug.Application, "application"},
      {Plug.Head, "head"},
      {Plug.Conn.Unfetched, "conn/unfetched"},
      {Plug.MethodOverride, "method_override"},
      {Plug.HTML, "html"},
      {Plug.BasicAuth, "basic_auth"},
      {Plug.BadRequestError, "exceptions"},
      {Plug.TimeoutError, "exceptions"},
      {Plug.UploadError, "upload"},
      {Plug.CSRFProtection.InvalidCSRFTokenError, "csrf_protection"},
      {Plug.CSRFProtection.InvalidCrossOriginRequestError, "csrf_protection"},
      {Plug.Router.InvalidSpecError, "router/utils"},
      {Plug.Router.MalformedURIError, "router/utils"}
    ] do
  path = "lib/plug/#{file}.ex"
  prefix = "Temper.#{inspect(module)} do"
  [source] = Enum.filter(sources, &String.starts_with?(&1, prefix))
  generated = "defmodule " <> String.replace_prefix(source, "Temper.", "")
  upstream = BeamComparison.source(module, File.read!(Path.join(root, path)))

  BeamComparison.compare(
    module,
    BeamComparison.compile(module, upstream, path),
    BeamComparison.compile(module, generated, path),
    metadata
  )
end
