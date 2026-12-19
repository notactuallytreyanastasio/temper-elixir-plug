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
translated program with the Temper interpreter, checks mutable object isolation,
and runs the GenServer example. Tested with Elixir 1.18 and Erlang/OTP 27.

## Calling a class

Each class becomes a nested module with a struct and a `new` function.
Instance methods take the receiver first. The example above generates
the following API, which you can use in IEx after loading `lib/main.ex`.

```elixir
alias Temper.Counter.{Add, CounterState, Read}
initial = CounterState.new(40)
next = CounterState.handle(initial, Add.new(2))
42 = next.total
40 = initial.total
^next = CounterState.handle(next, Read.new())
```

An immutable field is a struct key. Each construction adds a fresh
`temper_id` reference for object identity. Temper checks visibility before
translation. Elixir callers can inspect all struct keys, including private
fields. Private methods become `defp`. A top-level helper needed by a
nested class becomes a callable function marked `@doc false`.

A public mutable field `count` uses `MyClass.count(object)` and
`MyClass.count(object, value)`. Explicit getters and setters use the same
convention. The owning process stores mutable fields in its process
dictionary under the class and instance reference. This preserves aliases
and lets a method call back into the same instance. Accessing those fields
from another process raises `ArgumentError`.

**Lifetime limitation** — mutable field storage survives until the owner
exits or Elixir calls `MyClass.temper_release(object)`. Release invalidates
all aliases. Dropping the last reference in Temper does not reclaim this
storage automatically. Prefer immutable state in long-lived processes
that construct many objects. The counter example uses only immutable
classes and allocates no process dictionary entries.

## Coverage

- Exported functions become `def` and names use snake case. Calls and recursion work within the module.
  Immutable module-level scalar literals become zero-argument functions.
- Local assignments, conditionals, early returns and simple `while` loops
  are supported. Loops use tail recursion and carry updated variables in
  a tuple. Conditional assignments also return updated bindings.
- The backend handles strings, interpolation, console logging, booleans,
  list literals, some nullable operations and basic numeric operations.
  Integer arithmetic wraps to signed 32 or 64 bits. Division and remainder
  by zero signal a Temper bubble that `orelse` can catch.
- Classes support primary and straight-line explicit constructors, default
  arguments, instance and static methods, fields, getters and setters.
  Empty marker interfaces support message variants with `is` and `as`
  checks against local, non-generic classes.
- Interface method dispatch, static fields, mutable module state,
  cross-module imports, most core and
  standard library APIs, generators, async functions, test generation
  and Mix packaging remain open. Unsupported reachable nodes produce
  translation errors. Check the source location when available.

## Isolated state on the BEAM

[Draft RFC 665](https://github.com/temperlang/rfcs/tree/main/rfcs/665-actors)
proposes isolated actor instances with typed mailboxes.
[The Temper source](examples/counter/src/counter.temper) defines a sealed
`Message` interface, the immutable `Add` and `Read` messages, and the
`CounterState.handle` transition. The compiler generates the classes and
uses the concrete struct type for the message check.

[The handwritten GenServer](examples/counter/actors.exs) creates the
initial state in `init/1`, validates the token and message in `handle_call/3`,
then replies with the total and installs the returned state. OTP request
IDs let callers await replies out of order. The example checks two
independent servers, invalid requests, and a close request following
queued additions from the same sender. A stop does not guarantee that
requests from other senders have drained.

This is a local experiment for trusted code on a single BEAM node.
A `make_ref()` token does not authenticate a sender or sign messages.
Ordinary class construction never spawns a process. Emitting GenServer
wrappers automatically will require an actor declaration or standard
library contract that identifies initial state, messages, responses and
lifecycle hooks. The draft's mobility checks, codecs, authenticated
references and promise API remain open.
