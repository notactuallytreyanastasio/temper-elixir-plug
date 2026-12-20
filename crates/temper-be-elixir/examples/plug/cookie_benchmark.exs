# Measure traversal and header construction alone with pre-encoded binaries.
Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)

defmodule CookieBench do
  alias Temper.Middleware

  defp native(entries, headers, encode) do
    Enum.reduce(entries, headers, fn {key, options}, acc ->
      [{"set-cookie", encode.(key, options)} | acc]
    end)
  end

  defp repeat(0, _, result), do: result
  defp repeat(n, call, _), do: repeat(n - 1, call, call.())

  defp measure(call, expected, runs) do
    ^expected = repeat(100, call, nil)

    samples =
      for _ <- 1..9 do
        :erlang.garbage_collect()
        {:reductions, start} = Process.info(self(), :reductions)
        ^expected = repeat(runs, call, nil)
        {:reductions, finish} = Process.info(self(), :reductions)
        (finish - start) / runs
      end

    samples |> Enum.sort() |> Enum.at(4) |> Float.round(2)
  end

  def run do
    encode = fn _, data -> data end
    IO.puts("Elixir #{System.version()}, OTP #{System.otp_release()}")
    IO.puts("cookies,existing_headers,native_reductions,generated_reductions,list_order_equal")

    for size <- [0, 1, 32, 33, 64, 129],
        headers <- [[], [{"set-cookie", "saved=1"}, {"set-cookie", "saved=2"}]] do
      entries = Map.new(1..size//1, fn i -> {"k#{i}", "k#{i}=v"} end)
      expected = native(entries, headers, encode)
      runs = div(30_000, size + 1)
      base = measure(fn -> native(entries, headers, encode) end, expected, runs)
      generated = measure(fn -> Middleware.cookie_headers(entries, headers, encode) end, expected, runs)
      same = native(Enum.to_list(entries), headers, encode) === expected
      IO.puts("#{size},#{length(headers)},#{base},#{generated},#{same}")
    end
  end
end

CookieBench.run()
