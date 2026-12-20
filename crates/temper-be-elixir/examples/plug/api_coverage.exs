defmodule ApiCoverage do
  defp exports(module) do
    Code.ensure_loaded!(module)

    if function_exported?(module, :__info__, 1) do
      for kind <- [:functions, :macros], {name, arity} <- module.__info__(kind) do
        {kind, name, arity}
      end
    else
      for {name, arity} <- module.module_info(:exports), name != :module_info do
        {:functions, name, arity}
      end
    end
    |> Enum.sort()
  end

  defp peer(Inspect.Plug.Conn), do: Inspect.Temper.Plug.Conn
  defp peer(:plug_multipart), do: Temper.Plug.Multipart
  defp peer(module), do: Module.concat(Temper, module)

  defp describe([]), do: "—"

  defp describe(exports) do
    Enum.map_join(exports, ", ", fn {kind, name, arity} ->
      prefix = Map.get(%{macros: "macro ", optional: "optional "}, kind, "")
      "`#{prefix}#{name}/#{arity}`"
    end)
  end

  defp callbacks(module) do
    Code.ensure_loaded!(module)

    if function_exported?(module, :behaviour_info, 1) do
      optional = module.behaviour_info(:optional_callbacks)

      for {name, arity} = key <- module.behaviour_info(:callbacks) do
        {if(key in optional, do: :optional, else: :required), name, arity}
      end
      |> Enum.sort()
    else
      []
    end
  end

  defp specs(module) do
    {:ok, entries} = Code.Typespec.fetch_specs(module)
    public = module.module_info(:exports)

    for {{name, arity} = key, _} <- entries, key != {:__info__, 1}, key in public do
      {:functions, name, arity}
    end
    |> Enum.sort()
  end

  defp contract_report(upstream, generated, kind) do
    inventory = if kind == :callback, do: &callbacks/1, else: &specs/1

    rows =
      for module <- upstream,
          expected = inventory.(module),
          actual = if(peer(module) in generated, do: inventory.(peer(module)), else: []),
          expected != [] or actual != [] do
        count = length(expected) - length(expected -- actual)

        line =
          "| `#{inspect(module)}` | #{count}/#{length(expected)} | #{describe(expected -- actual)} | #{describe(actual -- expected)} |"

        {count, length(expected), line}
      end

    total = fn index -> Enum.sum(Enum.map(rows, &elem(&1, index))) end

    summary =
      case kind do
        :callback ->
          """
          ## Behaviour callbacks

          #{total.(0)} of #{total.(1)} callbacks match by name, arity and required or optional status.
          The separate contract tests compare the compiled callback typespecs.
          """

        :spec ->
          """
          ## Function specs

          #{total.(0)} of #{total.(1)} upstream exports with specs have generated specs.
          This counts name and arity only, including Erlang multipart functions.
          The separate contract tests compare all upstream clauses, arguments and results.
          """
      end

    """
    #{summary}
    | Upstream module | Matched | Missing | Extra |
    | --- | ---: | --- | --- |
    #{Enum.map_join(rows, "\n", &elem(&1, 2))}
    """
  end

  defp references(upstream, generated) do
    rows =
      for module <- Enum.sort(generated) do
        {:ok, {^module, chunks}} =
          :beam_lib.chunks(:code.which(module), [:imports, :attributes])

        imports =
          for {target, name, arity} <- chunks[:imports], target in upstream do
            "`#{inspect(target)}.#{name}/#{arity}`"
          end

        behaviours =
          for {:behaviour, declared} <- chunks[:attributes],
              target <- declared,
              target in upstream do
            "`#{inspect(target)}`"
          end

        {module, Enum.sort(imports), Enum.sort(behaviours)}
      end

    cells = fn
      [] -> "—"
      entries -> Enum.join(entries, ", ")
    end

    lines =
      for {module, imports, behaviours} <- rows, imports != [] or behaviours != [] do
        "| `#{inspect(module)}` | #{cells.(imports)} | #{cells.(behaviours)} |"
      end

    count = Enum.sum(for {_, imports, _} <- rows, do: length(imports))
    noun = if count == 1, do: "import", else: "imports"

    """
    ## Upstream Plug references

    #{count} direct #{noun} and #{Enum.sum(for {_, _, behaviours} <- rows, do: length(behaviours))} behaviour declarations refer to upstream Plug.
    Counts use the import and attribute tables of each generated BEAM.
    They exclude dynamic dispatch, quoted macros, type references and struct tags.

    | Generated module | Direct imports | Behaviours |
    | --- | --- | --- |
    #{Enum.join(lines, "\n")}
    """
  end

  def report(native) do
    :ok = Application.load(:plug)
    :ok = Application.load(:temper_middleware)
    ~c"1.18.1" = Application.spec(:plug, :vsn)
    generated = Application.spec(:temper_middleware, :modules)

    unless Inspect.Temper.Plug.Conn in generated == native and
             {:functions, :__struct__, 0} in exports(Temper.Plug.Conn) == native do
      raise "Wrong connection profile on the code path"
    end

    upstream = Enum.sort(Application.spec(:plug, :modules))

    rows =
      for module <- upstream do
        expected = exports(module)
        present = peer(module) in generated
        actual = if present, do: exports(peer(module)), else: []
        missing = expected -- actual
        extra = actual -- expected

        status =
          cond do
            !present -> "Absent"
            actual == expected -> "Match"
            true -> "Partial"
          end

        count = length(expected) - length(missing)
        gaps = if present, do: describe(missing), else: "Entire module"

        line =
          "| `#{inspect(module)}` | #{status} | #{count}/#{length(expected)} | #{gaps} | #{describe(extra)} |"

        {status, count, length(expected), line}
      end

    extras =
      for module <- generated -- Enum.map(upstream, &peer/1),
          Module.split(module) |> Enum.take(2) == ["Temper", "Plug"],
          do: inspect(module)

    counts = Enum.frequencies_by(rows, &elem(&1, 0))
    total = fn index -> Enum.sum(Enum.map(rows, &elem(&1, index))) end

    """
    # Plug 1.18.1 export coverage#{if native, do: " with native connections", else: ""}

    #{counts["Match"] || 0} matching modules, #{counts["Partial"] || 0} partial, #{counts["Absent"] || 0} absent.
    Generated peers expose #{total.(1)} of #{total.(2)} upstream exports across #{length(rows)} modules.

    Each match requires the same function or macro kind, name and arity.
    Counts include deprecated exports and struct constructors. They do not measure
    type contracts, implementation ownership, behavior or BEAM equality.
    Only peers in the generated Mix application count, even when Plug is loaded.

    | Upstream module | Status | Matched | Missing | Extra |
    | --- | --- | ---: | --- | --- |
    #{Enum.map_join(rows, "\n", &elem(&1, 3))}

    Additional generated Plug modules are #{if extras == [], do: "absent", else: Enum.join(Enum.sort(extras), ", ")}.

    #{contract_report(upstream, generated, :callback)}
    #{contract_report(upstream, generated, :spec)}
    #{references(upstream, generated)}
    Generated by `api_coverage.exs`. See [verification instructions](README.md#api-coverage).
    """
  end
end

{native, args} =
  case System.argv() do
    ["--connection" | rest] -> {true, rest}
    rest -> {false, rest}
  end

file = if native, do: "NATIVE_API_COVERAGE.md", else: "API_COVERAGE.md"
path = Path.join(__DIR__, file)
report = ApiCoverage.report(native)

case args do
  ["--write"] ->
    File.write!(path, report)

  [] ->
    if File.read!(path) != report do
      raise "Plug exports changed. Regenerate #{file} with --write and review the diff."
    end

  _ ->
    raise "Usage: elixir api_coverage.exs [--connection] [--write]"
end

IO.puts(Enum.at(String.split(report, "\n"), 2))
