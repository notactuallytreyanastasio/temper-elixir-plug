# Both builds use the same module names and virtual filename. Keep debug
# chunks, and compare every module, including nested ones, by name.
[interpolation, builder] = System.argv()
Code.compiler_options(ignore_module_conflict: true)
compile = fn file -> file |> File.read!() |> Code.compile_string("lib/main.ex") |> Map.new() end
baseline = compile.(interpolation)
candidate = compile.(builder)
unless map_size(baseline) > 0 and map_size(baseline) == map_size(candidate),
  do: raise("formatter builds emitted different modules")

for {name, beam} <- baseline do
  unless Map.fetch!(candidate, name) == beam, do: raise("BEAM mismatch for #{inspect(name)}")
  IO.puts("#{inspect(name)} matched all #{byte_size(beam)} bytes")
end
