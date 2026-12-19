# Temper to Elixir

This experimental backend translates a single Temper module to an Elixir
module. It is included in the default CLI build. Select it explicitly with
`-b elixir`. The existing default output targets stay the same.

## Try it

From the Tempest repository root, with Rust and Elixir on your PATH, run

```sh
cargo build -p tempest
example=crates/temper-be-elixir/examples/counter
target/debug/temper build -w "$example" -b elixir
elixir "$example/actors.exs"
```

The example prints `Isolated counters returned 5 and 11`. To call the generated
function directly, run

```sh
elixir -r "$example/temper.out/elixir/counter/lib/main.ex" -e 'IO.inspect(Temper.Counter.add_delta(40, 2))'
```

For a library with top-level statements, use
`temper run -b elixir --library NAME` from its work root. The generated
`run.exs` loads `lib/main.ex` and calls `temper_main/0`. Requiring the module
alone leaves those statements unexecuted. Set `ELIXIR` to override the
executable used by the CLI.

Run `cargo test -p tempest --test cli elixir` to check code generation and
diagnostics. With Elixir installed this also compares the output of a
translated program with the Temper interpreter.

## Coverage

- Exported functions become `def`, private functions become `defp`, and
  names use snake case. Calls and recursion work within the module.
  Immutable module-level scalar literals become zero-argument functions.
- Local assignments, conditionals, early returns and simple `while` loops
  are supported. Loops use tail recursion and carry updated variables in
  a tuple. Conditional assignments also return updated bindings.
- The backend handles strings, interpolation, console logging, booleans,
  list literals, some nullable operations and basic numeric operations.
  Integer arithmetic wraps to signed 32 or 64 bits. Division and remainder
  by zero signal a Temper bubble that `orelse` can catch.
- Classes, mutable module state, imports across modules, most core and
  standard library APIs, generators, async functions, test generation
  and Mix packaging remain open. Unsupported reachable nodes produce
  translation errors. Check the source location when available.

## Isolated state on the BEAM

[Draft RFC 665](https://github.com/temperlang/rfcs/tree/main/rfcs/665-actors)
proposes isolated actor instances with typed mailboxes. The counter example
keeps the state transition in Temper and implements the process lifecycle
in [Elixir](examples/counter/actors.exs). Each process owns its running
total. The example checks that a message carrying the wrong token is
ignored, queued additions finish before close, and callers can await
replies out of order using monitor references.

This is a local experiment for trusted code on a single BEAM node.
A `make_ref()` token does not authenticate a sender or sign messages.
The example has no cross-runtime wire format. The draft's actor class,
mobile value checks, codecs, authenticated references, and promise API
still need integration with Temper core and `std/actors`. A future backend
can map those operations to BEAM primitives once their contracts settle.
