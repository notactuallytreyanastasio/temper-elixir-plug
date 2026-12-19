# Falling-block state and reference semantics

This example isolates a single horizontal translation. Board dimensions,
occupied cells, the active piece and its orientation, queue, held piece,
score, cleared lines, level and game-over flag are data. The caller supplies
a valid displacement. Collision detection, scoring rules and rendering are
outside this experiment.

With a freshly built `temper` and Elixir on PATH, run from this directory.

```sh
temper test -b interp -b elixir
elixir temper.out/elixir/blocks/test/main_test.exs
elixir inspect_state.exs
```

Compare `src/probe.test.temper` with the generated ExUnit suite in
`temper.out/elixir/blocks/test/main_test.exs`.

Read `src/blocks.temper` alongside `temper.out/elixir/blocks/lib/main.ex`.
The immutable `GameState.shifted/2` returns a snapshot. The mutable
`Game.shift/3` takes a map, a game handle and a displacement and returns
`{nil, updated_map}`. Two handles with the same identity observe the
same position when given the same map. The old snapshot still has x = 3.

The library is silent. Only the CLI test includes `harness.temper`, which
prints the coordinates for comparison with the interpreter. Run it with
`cargo test -p tempest --test cli elixir_game_escapes_through_a_mutable_field`.

The Elixir probe checks the snapshots directly.

* The library has no identity comparisons on snapshots. Independently
  constructed snapshots with the same data compare equal under Elixir's
  `===`. Only `Game` and `Slot` carry references for their mutable state.
* Moving one game 1,000 times leaves one entry in the latest map. Calling
  `traceMove` 1,000 times used to retain 1,000 entries. The compiler now
  replaces the local game with its current snapshot and treats both aliases
  as one binding. The generated `trace_move/0` returns a `MoveTrace` struct.
  Its `saved` field holds the old position. Both `current` and `observed`
  hold the same updated snapshot.
  The probe checks the arity and all 1,000 results. No game handle is
  allocated in this function. The snapshots themselves still allocate.

## A game can escape through a field

`trace_escape/1` returns an `EscapeTrace` struct paired with an updated map.
Its three snapshots have x coordinates 3, 4 and 5. The function `install(slot)`
stores a new game in the slot, shifts it once and returns its current
`GameState` snapshot. The caller saves that
position, shifts the game again through the slot and reads it via an alias.
The original game remains accessible independently.

The Elixir probe tries one possible cleanup rule on a separate map. It keeps
only keys that existed before the call. The slot still points to the new
game, but reading its position raises `KeyError`. Any cleanup must account
for references stored into caller-owned objects as well as return values.
