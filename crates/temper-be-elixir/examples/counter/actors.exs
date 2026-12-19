Code.require_file("temper.out/elixir/counter/lib/main.ex", __DIR__)

alias Temper.Counter.{Add, Read, CounterState}
alias CounterState.Actor

{pid, token} = a = Actor.start(CounterState.new(0))
b = Actor.start(CounterState.new(10))
{:error, :rejected} = Actor.await(Actor.request({pid, make_ref()}, Add.new(100)))

# Raw OTP callers can bypass the public request clauses.
for invalid <- [Add.new("bad"), Add.new(2_147_483_648), :unknown, CounterState.new(7)] do
  {:error, :rejected} = GenServer.call(pid, {token, invalid})
end

first = Actor.request(a, Add.new(2))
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
slow = spawn(fn ->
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

IO.puts("Isolated counters returned 5 and 11")
