# Negative compilation probe. Compile alongside the generated module.
defmodule InvalidClient do
  alias Temper.Counter.CounterState.Actor

  def invalid(actor), do: Actor.request(actor, :unknown)
end
