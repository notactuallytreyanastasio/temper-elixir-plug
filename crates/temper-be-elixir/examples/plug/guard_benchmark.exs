# Run each generated source in a fresh VM with identical compiler options.
path = List.first(System.argv()) || Path.join(__DIR__, "temper.out/elixir/middleware/lib/main.ex")
Code.compiler_options(docs: false, debug_info: false)
modules = Code.compile_string(File.read!(path), "main.ex")
{_, beam} = List.keyfind(modules, Temper.Middleware, 0)
{:ok, {_, [{_, code}]}} = :beam_lib.chunks(beam, [~c"Code"])

IO.puts("Elixir #{System.version()}, OTP #{System.otp_release()}, root Code bytes #{byte_size(code)}")

defmodule GuardBench do
  alias Temper.Middleware
  @runs 20_000
  @samples 9

  defp repeat(0, _, result), do: result
  defp repeat(n, call, _), do: repeat(n - 1, call, call.())

  defp measure(label, expected, call) do
    ^expected = repeat(1_000, call, nil)

    counts =
      for _ <- 1..@samples do
        :erlang.garbage_collect()
        {:reductions, before} = Process.info(self(), :reductions)
        ^expected = repeat(@runs, call, nil)
        {:reductions, after_run} = Process.info(self(), :reductions)
        (after_run - before) / @runs
      end

    median = Enum.at(Enum.sort(counts), div(@samples, 2))
    IO.puts("#{label},#{Float.round(median, 2)}")
  end

  def run do
    IO.puts("case,median_reductions_per_run")
    measure("sni", nil, fn -> Middleware.ssl_missing_option(true, false, false, false) end)
    measure("missing_key", "missing option :key/:keyfile/:certs_keys", fn ->
      Middleware.ssl_missing_option(false, false, false, false)
    end)
    measure("configured", nil, fn -> Middleware.ssl_missing_option(false, false, true, true) end)

    if function_exported?(Middleware, :delivery_mode, 5) do
      select = Function.capture(Middleware, :delivery_mode, 5)
      for {state, expected} <- [{"set", :sent}, {"set_chunked", :chunked},
                                {"set_file", :file}, {"unknown", :invalid}] do
        measure(state, expected, fn -> select.(state, :sent, :chunked, :file, :invalid) end)
      end
    end

    capture = fn prefix, name, suffix, glob -> {prefix, name, suffix, glob} end
    invalid = fn _, _, _ -> :invalid end

    for {text, expected} <- [{"posts", :literal}, {":id.json", {"", "id", ".json", false}},
                             {":bad:route", :invalid}] do
      measure(text, expected, fn -> Middleware.route_segment(text, true, :literal, capture, invalid) end)
    end
  end
end

GuardBench.run()
