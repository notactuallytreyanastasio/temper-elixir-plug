defmodule PackageBeam do
  @profiles ["full", "lean"]

  defp read(dir) do
    for path <- Path.wildcard(Path.join(dir, "*.beam")), into: %{} do
      bytes = File.read!(path)
      {:ok, module, chunks} = :beam_lib.all_chunks(bytes)

      unless Path.basename(path) == "#{module}.beam",
        do: raise("wrong module identity in #{path}")

      {module, {bytes, Map.new(chunks, fn {key, value} -> {List.to_string(key), value} end)}}
    end
  end

  defp stable(root, profile, package) do
    first = read(Path.join([root, profile, "first", package]))
    repeat = read(Path.join([root, profile, "repeat", package]))

    for module <- Enum.uniq(Map.keys(first) ++ Map.keys(repeat)),
        first[module] != repeat[module] do
      raise "unstable #{profile} #{package} build for #{inspect(module)}"
    end

    first
  end

  defp exports(module, bytes) do
    {:ok, {^module, [exports: exports]}} = :beam_lib.chunks(bytes, [:exports])
    Enum.sort(exports -- [module_info: 0, module_info: 1, __info__: 1, behaviour_info: 1])
  end

  defp stripped(bytes) do
    {:ok, {_, stripped}} = :beam_lib.strip(bytes)
    stripped
  end

  defp compare(module, {a, left}, {b, right}) do
    public = exports(module, a)
    unless public == exports(module, b), do: raise("export mismatch in #{inspect(module)}")

    changed =
      (Map.keys(left) ++ Map.keys(right))
      |> Enum.uniq()
      |> Enum.sort()
      |> Enum.filter(&(left[&1] != right[&1]))

    %{
      exact: a == b,
      stripped: stripped(a) == stripped(b),
      code: Map.fetch!(left, "Code") == Map.fetch!(right, "Code"),
      changed: changed,
      exports: length(public)
    }
  end

  defp profile(root, name) do
    reference = stable(root, name, "reference")
    replacement = stable(root, name, "replacement")
    unless map_size(reference) == 60, do: raise("expected 60 reference modules in #{name}")
    extra = Enum.sort(Map.keys(replacement) -- Map.keys(reference))

    rows =
      for {module, beam} <- reference, into: %{} do
        peer = Map.fetch!(replacement, module)

        for {_, chunks} <- [beam, peer], module != :plug_multipart do
          if Map.has_key?(chunks, "Docs") != (name == "full") do
            raise "unexpected documentation settings for #{inspect(module)} in #{name}"
          end
        end

        {module, compare(module, beam, peer)}
      end

    362 = Enum.sum(for {_, row} <- rows, do: row.exports)
    {rows, extra}
  end

  defp changes(%{exact: true}), do: "**Exact**"
  defp changes(%{changed: []}), do: "Container only"
  defp changes(row), do: Enum.join(row.changed, " ")

  defp summary(name, rows) do
    count = fn field -> Enum.count(rows, fn {_, row} -> Map.fetch!(row, field) end) end
    literals = Enum.count(rows, fn {_, row} -> "LitT" in row.changed end)
    "| #{name} | #{count.(:exact)} | #{count.(:stripped)} | #{count.(:code)} | #{literals} |"
  end

  def report(root) do
    [{full, extra}, {lean, extra}] = Enum.map(@profiles, &profile(root, &1))
    modules = Enum.sort_by(Map.keys(full), &inspect/1)
    true = Map.keys(full) |> Enum.sort() == Enum.sort(Map.keys(lean))

    details =
      for module <- modules do
        "| `#{inspect(module)}` | #{changes(full[module])} | #{changes(lean[module])} |"
      end

    """
    # Plug 1.18.1 package byte comparison

    The [package check](compare_package.sh) compares the original module names
    across two independent compilations of each package in each profile.
    All 60 reference modules and their 362 public exports must be present.
    CI uses Elixir #{System.version()} and OTP #{System.otp_release()}.
    See [build settings and interpretation](README.md#whole-package-byte-comparison).

    | Profile | Exact files | Equal after stripping | Equal Code chunks | Different LitT chunks |
    | --- | ---: | ---: | ---: | ---: |
    #{summary("Full", full)}
    #{summary("Lean", lean)}

    Exact means identical bytes before any processing. The full build retains
    Elixir documentation, debug information and source lines. The lean build
    disables them during compilation. Matching Code chunks can still reference
    different literal, atom and import tables.

    ## Changed chunks by module

    | Module | Full build | Lean build |
    | --- | --- | --- |
    #{Enum.join(details, "\n")}

    ## Additional generated modules

    These modules also have to reproduce byte for byte between builds. They
    have no upstream counterpart and are excluded from the 60 comparisons.

    #{Enum.map_join(extra, "\n", &"- `#{inspect(&1)}`")}
    """
  end
end

[root | args] = System.argv()
path = Path.join(__DIR__, "PACKAGE_BEAM.md")
report = PackageBeam.report(root)

case args do
  ["--write"] ->
    File.write!(path, report)

  [] ->
    unless File.read!(path) == report do
      IO.puts(report)

      raise "package BEAM matrix changed. Review the differences before regenerating PACKAGE_BEAM.md"
    end
end

IO.puts(report |> String.split("## Changed chunks") |> hd())
