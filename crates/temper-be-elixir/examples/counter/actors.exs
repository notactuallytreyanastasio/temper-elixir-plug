Code.require_file("temper.out/elixir/counter/lib/main.ex", __DIR__)

alias Temper.Counter.{ActorSystem, Add, Read, CounterState}
alias CounterState.Actor

{pid, token} = a = Actor.start(CounterState.new(0))
b = Actor.start(CounterState.new(10))
{:error, :rejected} = Actor.await(Actor.request({pid, make_ref()}, Add.new(100)))

# Raw OTP callers can bypass the public request clauses.
for invalid <- [Add.new("bad"), Add.new(2_147_483_648), :unknown, CounterState.new(7)] do
  {:error, :rejected} = GenServer.call(pid, {token, invalid})
end

{:ok, limited} = Actor.sender(a)
{:error, :rejected} = Actor.await(Actor.close(limited))
first = Actor.request(limited, Add.new(2))
second = Actor.request(a, Add.new(3))
other = Actor.request(b, Add.new(1))
snapshot = Actor.request(a, Read.new())
closing = Actor.close(a)

# Await out of order to check correlation and draining of queued work.
:closed = Actor.await(closing)
%{__struct__: CounterState, total: 5} = Actor.await(snapshot)
%{__struct__: CounterState, total: 5} = Actor.await(second)
%{__struct__: CounterState, total: 2} = Actor.await(first)
%{__struct__: CounterState, total: 11} = Actor.await(other)
:closed = Actor.await(Actor.close(b))
# Hold replies until the timeout has deactivated the first address.
slow =
  spawn(fn ->
    receive do
      {:release, late} -> send(late, {late, :late_reply})
    end
  end)

waiting = {slow, make_ref()}
late = Actor.request(waiting, Read.new())
{:error, :timeout} = Actor.await(late, 0)
pending = Actor.request(waiting, Read.new())
send(slow, {:release, late})
{:error, :normal} = Actor.await(pending)

receive do
  {^late, _} -> raise "late reply leaked into the caller mailbox"
after
  0 -> :ok
end

# Anonymous actors work before the optional named runtime is started.
key = "scores/player-1"
{:error, :not_started} = Actor.lookup(key)
{:error, :not_started} = Actor.start_named(key, CounterState.new(0))
{:ok, system} = ActorSystem.start_link()
:error = Actor.lookup(key)

# The worker registers itself atomically. Losing callers obtain no controls.
starts =
  1..12
  |> Task.async_stream(fn _ -> Actor.start_named(key, CounterState.new(40)) end,
    max_concurrency: 12
  )
  |> Enum.map(fn {:ok, result} -> result end)

[{:ok, {pid, owner_token} = owner}] = Enum.filter(starts, &match?({:ok, _}, &1))
11 = Enum.count(starts, &(&1 == {:error, :already_registered}))
{:ok, {^pid, send_token} = sender} = Actor.lookup(key)
true = send_token != owner_token
{:ok, ^sender} = Actor.sender(owner)
{:error, :rejected} = Actor.await(Actor.close(sender))
{:error, :rejected} = Actor.sender(sender)
%{total: 42} = Actor.await(Actor.request(sender, Add.new(2)))

# An abnormal exit retires the reference. Restarting explicitly starts fresh.
watch = Process.monitor(pid)
Process.exit(pid, :kill)

receive do
  {:DOWN, ^watch, :process, ^pid, :killed} -> :ok
after
  2000 -> raise "worker survived kill"
end

:error = Actor.lookup(key)
{:ok, replacement} = Actor.start_named(key, CounterState.new(7))
{:error, :noproc} = Actor.await(Actor.request(sender, Add.new(100)))
{:error, :noproc} = Actor.await(Actor.close(owner))
%{total: 7} = Actor.await(Actor.request(replacement, Read.new()))
:closed = Actor.await(Actor.close(replacement))
:error = Actor.lookup(key)

# A normal close releases the name before acknowledging it.
{:ok, {last, _}} = Actor.start_named(key, CounterState.new(8))
:ok = Supervisor.stop(system)
false = Process.alive?(last)
{:error, :not_started} = Actor.lookup(key)

IO.puts("Isolated counters returned 5 and 11")
