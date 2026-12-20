# Read both packages as files. Loading either into the other's VM could mask
# a missing module. Macro exports retain their BEAM names and extra argument.
[reference, replacement] = System.argv()

defmodule ReplacementExports do
  def read(dir) do
    {:ok, [{:application, :plug, properties}]} = :file.consult(Path.join(dir, "plug.app"))

    for module <- Keyword.fetch!(properties, :modules), into: %{} do
      path = Path.join(dir, "#{module}.beam")
      {:ok, {^module, [exports: exports]}} = :beam_lib.chunks(String.to_charlist(path), [:exports])
      public = exports -- [module_info: 0, module_info: 1, __info__: 1, behaviour_info: 1]
      {module, Enum.sort(public)}
    end
  end
end

expected = ReplacementExports.read(reference)
actual = ReplacementExports.read(replacement)
60 = map_size(expected)
362 = Enum.sum(for {_, entries} <- expected, do: length(entries))

for {module, exports} <- expected do
  generated = Map.fetch!(actual, module)

  if generated != exports do
    raise "#{inspect(module)} missing #{inspect(exports -- generated)}, extra #{inspect(generated -- exports)}"
  end
end

IO.puts("All 362 exports match under their original 60 module names")
