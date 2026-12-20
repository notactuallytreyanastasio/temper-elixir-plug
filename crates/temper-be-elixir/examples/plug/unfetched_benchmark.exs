# Compare the generated formatter in isolation. Neither build needs Plug.
# Use the same module name and virtual filename for each compilation.
defmodule FormatterBench do
  @runs 20_000
  @samples 7
  @module Temper.Middleware

  # Experimental substitution for this closed fixture only. The anonymous
  # function keeps the call arguments in order and evaluates each once.
  defp marker_sizes(lib, definition) do
    [source] =
      Regex.run(
        ~r/^defmodule (?:Temper\.)?Plug.Conn.Unfetched do.*?^end$/ms,
        File.read!(Path.join(lib, "bindings.ex"))
      )

    source = String.replace_prefix(source, "defmodule Temper.", "defmodule ")

    [_, params, body] =
      Regex.run(~r/^  def unfetched_message\((.*?)\) do\n(.*)\n  end$/s, definition)

    call = "Temper.Middleware.unfetched_message("
    [prefix, args] = String.split(source, call)
    candidate = prefix <> "(fn " <> params <> " ->\n" <> body <> "\nend).(" <> args

    results =
      for {label, text} <- [remote: source, inline: candidate] do
        path = "lib/plug/conn/unfetched.ex"
        [{module, bytes}] = Code.compile_string(text, path)
        [{^module, ^bytes}] = Code.compile_string(text, path)
        IO.puts("  #{label} marker: #{byte_size(bytes)} bytes")

        for aspect <- [:cookies, :query_params, :params, :body_params, nil, "cookies", "params"],
            {op, tail} <- [
              fetch: [],
              get: [nil],
              pop: [],
              get_and_update: [fn _ -> raise "unexpected update" end]
            ] do
          try do
            apply(module, op, [struct!(module, aspect: aspect), :id | tail])
            raise "expected access error"
          rescue
            error in ArgumentError -> error.message
          end
        end
      end

    [messages, messages] = results
  end

  defp compile(dir) do
    lib = Path.join(dir, "temper.out/elixir/middleware/lib")
    main = File.read!(Path.join(lib, "main.ex"))
    [definition] = Regex.run(~r/^  def unfetched_message\(.*?^  end$/ms, main)
    source = "defmodule Temper.Middleware do\n" <> definition <> "\nend"
    [{@module, beam}] = Code.compile_string(source, "lib/main.ex")
    [{@module, ^beam}] = Code.compile_string(source, "lib/main.ex")
    IO.puts("#{dir} isolated formatter: #{byte_size(beam)} bytes")
    marker_sizes(lib, definition)
  end

  defp repeat(1, key, aspect, atom), do: @module.unfetched_message("fetch", key, aspect, atom)

  defp repeat(n, key, aspect, atom) do
    @module.unfetched_message("fetch", key, aspect, atom)
    repeat(n - 1, key, aspect, atom)
  end

  def run(dir) do
    compile(dir)

    for size <- [3, 1024],
        {aspect, atom} <- [{"cookies", true}, {"params", true}, {"cookies", false}],
        into: %{} do
      key = String.duplicate("a", size)
      expected = repeat(100, key, aspect, atom)

      samples =
        for _ <- 1..@samples do
          :erlang.garbage_collect()
          {:reductions, start} = Process.info(self(), :reductions)
          ^expected = repeat(@runs, key, aspect, atom)
          {:reductions, finish} = Process.info(self(), :reductions)
          finish - start
        end

      median = Enum.at(Enum.sort(samples), div(@samples, 2))
      IO.puts("  key=#{size} aspect=#{aspect} atom=#{atom} reductions=#{median} calls=#{@runs}")
      {{size, aspect, atom}, expected}
    end
  end
end

true = :deterministic in :compile.env_compiler_options()
true = :no_line_info in :compile.env_compiler_options()

Code.compiler_options(
  ignore_module_conflict: true,
  docs: false,
  debug_info: false,
  no_warn_undefined: [Temper.Middleware]
)

[before, current] = System.argv()
expected = FormatterBench.run(before)
^expected = FormatterBench.run(current)
