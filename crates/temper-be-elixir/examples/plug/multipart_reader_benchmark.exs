# Use a compiled host consumer so both readers receive the same Plug.Conn.
defmodule MultipartReaderBench do
  @runs 32
  @samples 7
  @length 262_144
  @opts [length: 1_000_000]

  def read_req_body({[data | rest], n}, @opts) do
    {if(rest == [], do: :ok, else: :more), data, {rest, n + 1}}
  end

  defp run(1, mod, conn), do: mod.read_part_body(conn, @opts)

  defp run(n, mod, conn) do
    mod.read_part_body(conn, @opts)
    run(n - 1, mod, conn)
  end

  defp sample(mod, conn, expected) do
    :erlang.garbage_collect()
    {:reductions, start} = Process.info(self(), :reductions)
    {us, result} = :timer.tc(fn -> run(@runs, mod, conn) end)
    {:reductions, stop} = Process.info(self(), :reductions)
    ^expected = result
    {us / @runs, (stop - start) / @runs}
  end

  # Trace separately so instrumentation does not affect timings.
  defp allocated(mod, conn, expected) do
    mfa = {mod, :read_part_body, 2}
    pid = self()
    1 = :erlang.trace(pid, true, [:call, :silent])
    1 = :erlang.trace_pattern(mfa, true, [:call_memory])

    try do
      ^expected = run(@runs, mod, conn)
      {:call_memory, entries} = :erlang.trace_info(mfa, :call_memory)
      {^pid, @runs, words} = List.keyfind(entries, pid, 0)
      words / @runs
    after
      :erlang.trace_pattern(mfa, false, [:call_memory])
      :erlang.trace(pid, false, [:call, :silent])
    end
  end

  defp median(xs), do: Enum.at(Enum.sort(xs), div(@samples, 2))

  defp measure(label, chunks, body) do
    conn = %Plug.Conn{private: %{plug_multipart: {"xyz", ""}}, adapter: {__MODULE__, {chunks, 0}}}
    expected = Plug.Conn.read_part_body(conn, @opts)

    {:ok, ^body,
     %{adapter: {__MODULE__, {[], reads}}, private: %{plug_multipart: {"xyz", "--xyz--\r\n"}}}} =
      expected

    true = reads == length(chunks)
    ^expected = Temper.Plug.Conn.read_part_body(conn, @opts)
    mods = [Plug.Conn, Temper.Plug.Conn]

    samples =
      for i <- 1..@samples, mod <- if(rem(i, 2) == 0, do: mods, else: Enum.reverse(mods)) do
        {mod, sample(mod, conn, expected)}
      end

    for mod <- mods do
      {times, reds} = Enum.unzip(Keyword.get_values(samples, mod))

      IO.puts(
        Enum.join(
          [
            label,
            reads,
            inspect(mod),
            median(times),
            median(reds),
            allocated(mod, conn, expected)
          ],
          ","
        )
      )
    end
  end

  def main do
    IO.puts("scenario,reads,module,us,reductions,heap_words")
    body = :binary.copy(<<0, 255, 1, 128>>, div(@length, 4))
    end_marker = "\r\n--xyz--\r\n"
    measure("whole", [body <> end_marker], body)

    for width <- [65536, 4096, 256] do
      chunks = for <<chunk::binary-size(width) <- body>>, do: chunk
      measure("chunks-#{width}", chunks ++ [end_marker], body)
      fragments = Enum.map(chunks, &(&1 <> "\r"))
      measure("prefix-#{width}", fragments ++ ["\n--xyz--\r\n"], Enum.join(chunks, "\r"))
    end
  end
end

MultipartReaderBench.main()
