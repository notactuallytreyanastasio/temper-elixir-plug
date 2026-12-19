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

# The local game has been compiled away. There is no state argument or
# returned map in which its handle could be retained.
true = function_exported?(Blocks, :trace_move, 0)
false = function_exported?(Blocks, :trace_move, 1)
for _ <- 1..1000 do
  "saved=3 game=4 alias=4" = Blocks.trace_move()
end

IO.puts("One game, 1000 moves: #{map_size(one_game)} map entries")
IO.puts("1000 calls to trace_move/0 returned strings without a state map")

# The returned string contains no handle, but the caller's slot does.
alias Temper.Blocks.Slot
{slot, prior} = Slot.new(initial, game)
{"installed", after_install} = Blocks.install(prior, slot)
{^game, ^prior} = Slot.game(prior, slot)
{fresh, ^after_install} = Slot.game(after_install, slot)
true = fresh != game
{position, ^after_install} = Game.current(after_install, fresh)
4 = position.active.x

# Simulate dropping every key created during install. The field survives,
# but following it now fails in the generated getter.
pruned = Map.take(after_install, Map.keys(prior))
{^fresh, ^pruned} = Slot.game(pruned, slot)
try do
  Game.current(pruned, fresh)
  raise "expected the pruned game to be missing"
rescue
  error in KeyError ->
    true = error.key == fresh.temper_id
    IO.puts("Pruning new keys broke the slot's game reference")
end
