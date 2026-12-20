# Measure just the generated path selector. No filesystem work or HTTP adapter.
source =
  case System.argv() do
    [] -> Path.join(__DIR__, "temper.out/elixir/middleware/lib/main.ex")
    [path] -> path
  end

Code.require_file(source)

defmodule PrefixBench do
  @samples 7
  @path ["public", "assets", "logo.svg"]
  @mount ["public"]

  defp repeat(0, _prefixes, _expected), do: :ok
  defp repeat(n, prefixes, expected) do
    ^expected = Temper.Middleware.static_path("GET", @path, @mount, [], prefixes)
    repeat(n - 1, prefixes, expected)
  end

  defp sample(runs, prefixes, expected) do
    :erlang.garbage_collect()
    {:reductions, before} = Process.info(self(), :reductions)
    {micros, :ok} = :timer.tc(fn -> repeat(runs, prefixes, expected) end)
    {:reductions, after_run} = Process.info(self(), :reductions)
    {1000 * micros / runs, (after_run - before) / runs}
  end

  defp median(values), do: Enum.at(Enum.sort(values), div(@samples, 2)) |> Float.round(1)

  def run do
    IO.puts("Elixir #{System.version()}, OTP #{System.otp_release()}, #{@samples} samples")
    IO.puts("prefixes,match,runs,median_ns_per_call,median_reductions_per_call")

    for size <- [8, 64, 512, 2048] do
      misses = Enum.map(1..size, &"other-#{&1}")
      for {label, prefixes, expected} <- [
            {:first, ["ass" | tl(misses)], tl(@path)},
            {:last, List.replace_at(misses, -1, "ass"), tl(@path)},
            {:none, misses, []}
          ] do
        runs = if label == :first, do: 1000, else: max(10, div(16_384, size))
        repeat(5, prefixes, expected)
        {times, reductions} =
          Enum.unzip(for _ <- 1..@samples, do: sample(runs, prefixes, expected))

        IO.puts("#{size},#{label},#{runs},#{median(times)},#{median(reductions)}")
      end
    end
  end
end

PrefixBench.run()
