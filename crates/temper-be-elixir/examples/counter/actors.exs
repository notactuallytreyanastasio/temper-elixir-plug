Code.require_file("temper.out/elixir/counter/lib/main.ex", __DIR__)

# Local BEAM example for RFC 665. Only the state transition is generated.
defmodule CounterActor do
  def start(initial) do
    token = make_ref()
    pid = spawn(fn -> loop(token, initial) end)
    {pid, token}
  end

  def request({pid, token}, message) do
    ref = Process.monitor(pid)
    send(pid, {token, self(), ref, message})
    ref
  end

  def await(ref) do
    receive do
      {^ref, result} ->
        Process.demonitor(ref, [:flush])
        result

      {:DOWN, ^ref, :process, _, reason} ->
        {:error, reason}
    after
      2000 ->
        Process.demonitor(ref, [:flush])
        raise "counter timed out"
    end
  end

  defp loop(token, state) do
    receive do
      {^token, from, ref, {:add, delta}}
      when is_pid(from) and is_reference(ref) and delta in -2_147_483_648..2_147_483_647 ->
        next = Temper.Counter.add_delta(state, delta)
        send(from, {ref, next})
        loop(token, next)

      {^token, from, ref, :close} when is_pid(from) and is_reference(ref) ->
        send(from, {ref, :closed})
        :ok

      _ ->
        loop(token, state)
    end
  end
end

alias CounterActor, as: Actor
{pid, _} = a = Actor.start(0)
b = Actor.start(10)
send(pid, {make_ref(), self(), make_ref(), {:add, 100}})
first = Actor.request(a, {:add, 2})
second = Actor.request(a, {:add, 3})
other = Actor.request(b, {:add, 1})
closing = Actor.request(a, :close)

# Await out of order to check correlation and draining of queued work.
:closed = Actor.await(closing)
5 = Actor.await(second)
2 = Actor.await(first)
11 = Actor.await(other)
:closed = Actor.await(Actor.request(b, :close))
IO.puts("Isolated counters returned 5 and 11")
