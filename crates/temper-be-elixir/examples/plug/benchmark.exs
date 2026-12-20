unless Code.ensure_loaded?(Plug.Conn), do: Mix.install([{:plug, "1.18.1"}])
Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
Code.require_file("temper.out/elixir/middleware/lib/bindings.ex", __DIR__)

defmodule PipelineBench do
  @samples 9
  @runs 20_000

  defp repeat(0, _, last), do: last
  defp repeat(n, call, _), do: repeat(n - 1, call, call.())

  defp measure(call, expected) do
    :erlang.garbage_collect()
    {:reductions, before} = Process.info(self(), :reductions)
    {micros, ^expected} = :timer.tc(fn -> repeat(@runs, call, nil) end)
    {:reductions, after_run} = Process.info(self(), :reductions)
    {1000 * micros / @runs, (after_run - before) / @runs}
  end

  defp median(list), do: Enum.at(Enum.sort(list), div(length(list), 2))

  defp scenario(name, conn, steps) do
    compare(name, fn -> Plug.run(conn, steps) end, fn -> Temper.Plug.run(conn, steps) end)
  end

  defp compare(name, reference, generated) do
    expected = repeat(1000, reference, nil)
    ^expected = repeat(1000, generated, nil)

    samples =
      for i <- 1..@samples do
        if rem(i, 2) == 1 do
          {measure(reference, expected), measure(generated, expected)}
        else
          candidate = measure(generated, expected)
          {measure(reference, expected), candidate}
        end
      end

    for {label, results} <-
          Enum.zip(["reference", "generated"], Tuple.to_list(Enum.unzip(samples))) do
      {times, reductions} = Enum.unzip(results)
      IO.puts("#{name},#{label},#{median(times)},#{Float.round(median(reductions), 2)}")
    end
  end

  # Use the same no-op adapter for all paths to isolate dispatch.
  def chunk(:probe, _data), do: :ok

  defp portable_chunk(%Plug.Conn{adapter: {adapter, payload}} = conn, data) do
    empty = Temper.Middleware.empty_data(data, &(&1 === [] or &1 === ""), &is_list/1, &hd/1, &tl/1)

    Temper.Middleware.send_chunk(data, empty, {:ok, conn}, fn chunk ->
      :ok = adapter.chunk(payload, chunk)
      never = fn -> raise "unselected chunk action" end

      Temper.Middleware.chunk_reply(
        %Temper.Middleware.ChunkAccepted{},
        fn -> {:ok, conn} end,
        never,
        never
      )
    end)
  end

  defp chunks(conn) do
    open = %{conn | adapter: {__MODULE__, :probe}, state: :chunked}
    tail = List.duplicate([], 64)

    for {label, data} <- [
          {"empty", []},
          {"nested", [tail | ""]},
          {"first", [0 | tail]},
          {"last", [tail | <<255>>]}
        ] do
      reference = fn -> Plug.Conn.chunk(open, data) end
      compare("chunk_#{label}", reference, fn -> Temper.Plug.Conn.chunk(open, data) end)
      expected = reference.()
      portable = fn -> portable_chunk(open, data) end
      ^expected = repeat(1000, portable, nil)
      {times, reductions} = Enum.unzip(for _ <- 1..@samples, do: measure(portable, expected))
      IO.puts("chunk_#{label},portable,#{median(times)},#{Float.round(median(reductions), 2)}")
    end
  end

  defp multipart do
    boundary = "temper-boundary"
    data = :binary.copy(<<255, 0, 13, 32>>, 256)

    for {label, input} <- [
          {"immediate", "--" <> boundary},
          {"whole", :binary.copy("x", 1024)},
          {"partial", data <> "\r\n--temper-"},
          {"complete", data <> "\r\n--" <> boundary <> "--"}
        ] do
      compare(
        "multipart_#{label}",
        fn -> :plug_multipart.parse_body(input, boundary) end,
        fn -> Temper.Plug.Multipart.parse_body(input, boundary) end
      )
    end

    start = "--" <> boundary
    fields = "\r\nX: first\r\n\tsecond\r\nX: " <> <<0, 255>> <> "\r\n\r\nbody"

    for {label, input} <- [
          {"closing", start <> "--tail"},
          {"incomplete", start <> "\r\nX: first"},
          {"folded", start <> fields},
          {"preamble", data <> "\r\n" <> start <> fields}
        ] do
      compare(
        "headers_#{label}",
        fn -> :plug_multipart.parse_headers(input, boundary) end,
        fn -> Temper.Plug.Multipart.parse_headers(input, boundary) end
      )
    end
  end

  def run do
    IO.puts(
      "Elixir #{System.version()}, OTP #{System.otp_release()}, schedulers #{System.schedulers_online()}, #{@samples} samples of #{@runs}"
    )

    IO.puts("case,target,median_ns_per_run,median_reductions_per_run")
    if "--multipart-only" in System.argv() do
      multipart()
    else
      conn = Plug.Test.conn(:head, "/")
      chunks(conn)
      unless "--chunks-only" in System.argv(), do: pipeline(conn)
    end
  end

  defp pipeline(conn) do
    identity = &Function.identity/1
    for n <- [1, 8, 64], do: scenario("unary_#{n}", conn, List.duplicate(identity, n))
    scenario("module_8", conn, List.duplicate({Plug.Head, []}, 8))
    scenario("early_halt", conn, [(&Plug.Conn.halt/1) | List.duplicate(identity, 63)])

    # Bypass the pipeline to isolate a single method decision. Construct
    # the input outside the measured function and share it between both modules.
    for method <- ["GET", "POST"], value <- ["pAtCh", :binary.copy("z", 4096)] do
      request = %{conn | method: method, body_params: %{"_method" => value}}
      compare(
        "override_#{method}_#{byte_size(value)}",
        fn -> Plug.MethodOverride.call(request, []) end,
        fn -> Temper.Plug.MethodOverride.call(request, []) end
      )
    end
  end
end

PipelineBench.run()
