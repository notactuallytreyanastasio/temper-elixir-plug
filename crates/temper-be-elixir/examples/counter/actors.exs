Code.require_file("temper.out/elixir/counter/lib/main.ex", __DIR__)

# Local BEAM example for RFC 665. The server selects the public operations
# explicitly. It never dispatches an arbitrary function named by the caller.
defmodule CounterActor do
  use GenServer
  alias Temper.Counter.{Add, CounterState, Read}

  def start(initial) when initial in -2_147_483_648..2_147_483_647 do
    token = make_ref()
    {:ok, pid} = GenServer.start(__MODULE__, {token, initial})
    {pid, token}
  end

  def request({pid, token}, message) do
    :gen_server.send_request(pid, {token, message})
  end

  def await(request) do
    case :gen_server.receive_response(request, 2000) do
      {:reply, result} -> result
      {:error, {reason, _server}} -> {:error, reason}
      :timeout -> raise "counter timed out"
    end
  end

  @impl true
  def init({token, initial}), do: {:ok, {token, CounterState.new(initial)}}

  @impl true
  def handle_call({token, %Add{delta: delta} = message}, _from, {token, counter})
      when delta in -2_147_483_648..2_147_483_647 do
    dispatch(token, counter, message)
  end

  def handle_call({token, %Read{} = message}, _from, {token, counter}) do
    dispatch(token, counter, message)
  end

  def handle_call({token, :close}, _from, {token, _} = state),
    do: {:stop, :normal, :closed, state}

  def handle_call(_, _from, state), do: {:reply, {:error, :rejected}, state}

  defp dispatch(token, counter, message) do
    next = CounterState.handle(counter, message)
    {:reply, next.total, {token, next}}
  end
end

alias Temper.Counter.{Add, Read}
alias CounterActor, as: Actor
{pid, _} = a = Actor.start(0)
b = Actor.start(10)
{:error, :rejected} = Actor.await(Actor.request({pid, make_ref()}, Add.new(100)))
{:error, :rejected} = Actor.await(Actor.request(a, Add.new("bad")))
first = Actor.request(a, Add.new(2))
second = Actor.request(a, Add.new(3))
other = Actor.request(b, Add.new(1))
snapshot = Actor.request(a, Read.new())
closing = Actor.request(a, :close)

# Await out of order to check correlation and draining of queued work.
:closed = Actor.await(closing)
5 = Actor.await(snapshot)
5 = Actor.await(second)
2 = Actor.await(first)
11 = Actor.await(other)
:closed = Actor.await(Actor.request(b, :close))
IO.puts("Isolated counters returned 5 and 11")
