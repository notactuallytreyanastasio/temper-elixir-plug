# Falling-block state and reference semantics

This example isolates a single horizontal translation. Board dimensions,
occupied cells, the active piece and its orientation, queue, held piece,
score, cleared lines, level and game-over flag are data. The caller supplies
a valid displacement. Collision detection, scoring rules and rendering are
outside this experiment.

With a freshly built `temper` and Elixir on PATH, run from this directory.

```sh
temper run --library blocks -b interp
temper run --library blocks -b elixir
elixir inspect_state.exs
```

Read `src/blocks.temper` alongside `temper.out/elixir/blocks/lib/main.ex`.
The immutable `GameState.shifted/2` returns a snapshot. The mutable
`Game.shift/3` takes a map, a game handle and a displacement and returns
`{nil, updated_map}`. Two handles with the same identity observe the
same position when given the same map. The old snapshot still has x = 3.

Both runs start with `saved=3 game=4 alias=4`. Run the Elixir probe to inspect
two consequences of the representation.

* Each generated constructor adds a fresh reference. Independently constructed
  snapshots with the same game data compare unequal under Elixir's `===`.
* Moving one game 1,000 times leaves one entry in the latest map. Calling
  `traceMove` 1,000 times used to retain 1,000 entries. The compiler now
  replaces the local game with its current snapshot and treats both aliases
  as one binding. The generated `trace_move/0` returns a string directly.
  The probe checks the arity and all 1,000 results. No game handle is
  allocated in this function. The snapshots themselves still allocate.

## A game can escape through a field

The second line is `installed original=3 saved=4 alias=5`. The function
`install(slot)` returns only a string, just like `traceMove()`. It also puts
a new game in an existing slot and shifts it once. The caller saves that
position, shifts the game again through the slot and reads it via an alias.
The original game remains accessible independently.

The Elixir probe tries one possible cleanup rule on a separate map. It keeps
only keys that existed before the call. The slot still points to the new
game, but reading its position raises `KeyError`. Any cleanup must account
for references stored into caller-owned objects as well as return values.
