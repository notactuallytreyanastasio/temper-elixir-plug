Code.require_file("temper.out/elixir/blocks/lib/main.ex", __DIR__)

alias Temper.Blocks
alias Temper.Blocks.{Game, GameState}

saved = Blocks.sample()
shifted = GameState.shifted(saved, 1)
3 = saved.active.x
4 = shifted.active.x
true = Map.drop(saved, [:active, :temper_id]) == Map.drop(shifted, [:active, :temper_id])
true = Map.drop(saved.active, [:x, :temper_id]) == Map.drop(shifted.active, [:x, :temper_id])

# The same handle can be read against two different versions of the map.
{game, initial} = Game.new(%{}, saved)
observer = game
{nil, updated} = Game.shift(initial, game, 1)
{^saved, ^initial} = Game.current(initial, observer)
{observed, ^updated} = Game.current(updated, observer)
4 = observed.active.x

# Equal gameplay data, distinct Temper instances.
false = observed === shifted
true = Map.drop(observed.active, [:temper_id]) == Map.drop(shifted.active, [:temper_id])
true = Map.drop(observed, [:active, :temper_id]) == Map.drop(shifted, [:active, :temper_id])

# Alternate left and right to stay within the fixture's board.
one_game =
  Enum.reduce(1..1000, initial, fn i, state ->
    dx = if rem(i, 2) == 1, do: 1, else: -1
    {nil, next} = Game.shift(state, game, dx)
    next
  end)

1 = map_size(one_game)
{last, ^one_game} = Game.current(one_game, game)
3 = last.active.x

# traceMove returns only a String in Temper. No game handle is returned.
locals =
  Enum.reduce(1..1000, %{}, fn _, state ->
    {"saved=3 game=4 alias=4", next} = Blocks.trace_move(state)
    next
  end)

IO.puts("One game, 1000 moves: #{map_size(one_game)} map entries")
IO.puts("1000 calls to traceMove: #{map_size(locals)} map entries")
