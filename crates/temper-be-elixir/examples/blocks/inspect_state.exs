Code.require_file("temper.out/elixir/blocks/lib/main.ex", __DIR__)

alias Temper.Blocks
alias Temper.Blocks.{EscapeTrace, Game, GameState, MoveTrace, Slot}

saved = Blocks.sample()
shifted = GameState.shifted(saved, 1)
3 = saved.active.x
4 = shifted.active.x
true = Map.drop(saved, [:active]) == Map.drop(shifted, [:active])
true = Map.drop(saved.active, [:x]) == Map.drop(shifted.active, [:x])

# The same handle can be read against two different versions of the map.
{game, initial} = Game.new(%{}, saved)
observer = game
{nil, updated} = Game.shift(initial, game, 1)
{^saved, ^initial} = Game.current(initial, observer)
{observed, ^updated} = Game.current(updated, observer)
4 = observed.active.x

# No identity operation observes these snapshots in this module.
true = observed === shifted
true = Blocks.sample() === saved
true = Blocks.trace_move() === Blocks.trace_move()
for struct <- [saved, saved.active, saved.board, hd(saved.board.settled), Blocks.trace_move()] do
  false = Map.has_key?(struct, :temper_id)
end
true = is_reference(game.temper_id)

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
  %{__struct__: MoveTrace, saved: before, current: live, observed: live} =
    Blocks.trace_move()
  3 = before.active.x
  4 = live.active.x
end

IO.puts("One game, 1000 moves: #{map_size(one_game)} map entries")
IO.puts("1000 calls to trace_move/0 returned MoveTrace structs without a state map")

{%{__struct__: EscapeTrace, original: original, saved: installed, observed: latest}, _state} =
  Blocks.trace_escape(%{})
3 = original.active.x
4 = installed.active.x
5 = latest.active.x

# The returned snapshot contains no game handle, but the caller's slot does.
{slot, prior} = Slot.new(initial, game)
{%{__struct__: GameState} = snapshot, after_install} = Blocks.install(prior, slot)
{^game, ^prior} = Slot.game(prior, slot)
{fresh, ^after_install} = Slot.game(after_install, slot)
true = fresh != game
{^snapshot, ^after_install} = Game.current(after_install, fresh)
4 = snapshot.active.x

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
