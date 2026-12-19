# Run in a fresh VM. Keep the virtual filename and compiler settings identical.
Code.compiler_options(ignore_module_conflict: true)
compile = fn path ->
  __DIR__ |> Path.join(path) |> File.read!() |> Code.compile_string("main.ex") |> Map.new()
end

expected = compile.("reference.ex")
actual = compile.("temper.out/elixir/connections/lib/main.ex")

for {module, binary} <- actual do
  other = Map.fetch!(expected, module)
  if binary == other do
    IO.puts("#{inspect(module)} matched all #{byte_size(binary)} bytes")
  else
    {:ok, _, chunks} = :beam_lib.all_chunks(binary)
    {:ok, _, reference} = :beam_lib.all_chunks(other)
    diff = for {key, bytes} <- chunks, {key, bytes} not in reference, do: List.to_string(key)
    IO.puts("#{inspect(module)} differs in #{inspect(diff)}")
  end
end

if actual != expected, do: raise("BEAM files differ")
