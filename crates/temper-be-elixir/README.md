# Temper to Elixir

This experimental backend translates Temper libraries to Elixir modules.
It supports [function imports](#function-imports) within a library.
The default CLI build includes the backend. Select it explicitly with
`-b elixir`. The existing default output targets stay the same.

[Production roadmap](ROADMAP.md) · [From game state to Plug (SVG)](progress.svg) · [Combined illustrated guide](walkthrough.svg) · [Quick overview](backend.svg) · [Connection example and BEAM comparison](examples/connections/README.md)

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

The [shared case matrix](tests/conformance.tsv) records the first unsupported
operation for each gap. A `pass` requires both Elixir and the interpreter to
match the expected log and exit status. `pass (host-specific)` checks both
runs against their own declared logs. `pass (IR only)` checks a compiler
IR fixture against its expected output. Run the full inventory from the repository root with
`sh crates/temper-be-elixir/tests/conformance.sh`.

The runner compiles with your usual Cargo network settings. It then runs
the tests offline with HTTP proxy variables removed from the child process.
The two HTTP fixtures use loopback and the interpreter’s ureq 3.1.2 ignores
`NO_PROXY`. The runner also checks the sibling Mix project. If loopback is
unavailable, `cargo test -p temper-be-elixir --test functional` defers the
two network cases and skips the extra Mix check.

## Mix projects

Each supported library has a generated `mix.exs` alongside `run.exs`.
The Mix application uses the snake case library name prefixed with
`temper_`. The counter example can run with no Hex dependencies.

```sh
(cd "$example/temper.out/elixir/counter" && mix test --warnings-as-errors)
```

To consume the library from another Mix project, add
`{:temper_counter, path: "path/to/temper.out/elixir/counter"}` to its
dependencies. Keep custom project files outside the generated directory.
Host bindings that call Plug declare `{:plug, "~> 1.18.1"}`.
The ETS store and upload service add the OTP `:crypto` application.
An `upload` binding opts the library into a generated `lib/application.ex`
with a one-for-one supervisor. Each configured upload service owns its
process monitors and temporary files. Libraries without these services
keep their existing startup behavior.
The telemetry binding also declares `{:telemetry, "~> 1.0"}`. The
[Plug smoke test](examples/plug/mix_smoke.sh) exercises a separate
consumer. Elixir 1.18 and OTP 27 are the tested baseline.

### Hex packages

To supply package metadata, put `elixir.package.json` beside the library's
`config.temper.md`. The compiler includes the description and package options
in `mix.exs`. Without the file the compiler leaves those options out.
The [local registry test](examples/plug/hex_registry.py) uses temporary values.

```json
{
  "description": "Local installation test",
  "licenses": ["LicenseRef-LocalTest"],
  "links": {"Test": "https://example.invalid"}
}
```

Use the library's actual licenses and links for distribution. All three
fields are required and must be nonempty. The compiler escapes text as
Elixir strings, sorts link labels and rejects unknown fields. Hex checks
the resulting package. The library configuration still supplies the
version, and the compiler selects the application name and dependencies.

Run `mix hex.build` from the generated Mix directory to create a local
archive. Review the file list and license notices before distribution.
The [signed registry test](examples/plug/README.md#signed-hex-registry)
builds four sibling archives and installs them in an offline consumer.

When the importing library has `elixir.package.json`, its generated Mix
project uses exact Hex requirements for sibling libraries. For example,
importing `middleware` at version `1.2.3` produces
`{:temper_middleware, "1.2.3"}`. The compiler uses each producer's version
from `config.temper.md`, defaulting to `0.0.0`. Build the dependencies
with their own package metadata and make those exact versions available
in the consumer's registry. Check that the registry and package names
belong to the intended producers before fetching dependencies.

## Connected functions

A top-level Temper function can call an Elixir library. Put a single
Elixir function expression in `_connected/<name>.ex` beside the
declaring module, using the original Temper spelling for the filename.
For example, a function declared in `orders/http/main.temper` reads
`orders/http/_connected/putHeader.ex`. The [HTTP module](examples/plug/order_client/http/main.temper)
declares the following operation.

```temper
@connected
export let putHeader<C>(conn: C, key: String, value: String): C;
```

Its [host file](examples/plug/order_client/http/_connected/putHeader.ex)
contains only `&OrderPlug.Conn.put_resp_header/3`. The compiler
checks the arity of a plain module capture and generates a direct call.

```elixir
@spec put_header(Elixir.Plug.Conn.t(), binary(), binary()) :: Elixir.Plug.Conn.t()
def put_header(conn, key, value) do
  (
    alias Elixir.Temper.Plug, as: OrderPlug, warn: false
    OrderPlug.Conn.put_resp_header(conn, key, value)
  )
end
```

The optional `_connected/elixir.aliases.json` beside the host functions
maps a single alias to a module path. The [order HTTP module](examples/plug/order_client/http/_connected/elixir.aliases.json)
uses `{"OrderPlug":"Temper.Plug"}`. The replacement package sets
`{"OrderPlug":"Plug"}` in its temporary source tree. The same settings
apply to connected class members in that directory's class subfolders.
Each alias is local to the connected expression. Elixir resolves the
names, so strings and comments remain intact. Use capitalized ASCII
module segments without an `Elixir.` prefix. The compiler checks the
names and emits fully qualified targets in sorted alias order.

A host-only export needs no caller in Temper. For example, the declaration
`@connected export let direct(input: String): String;` paired with
`&String.upcase/1` in `_connected/direct.ex` produces this public wrapper.

```elixir
@spec direct(binary()) :: binary()
def direct(input) do
  String.upcase(input)
end
```

A remote capture can also pass keyword options. The [order query
binding](examples/plug/order_client/http/_connected/Connection/fetchQuery.ex)
uses `&OrderPlug.Conn.fetch_query_params(&1, length: &2)`. The receiver
is the first argument, and the Temper method supplies the limit.

```elixir
def fetch_query(%__MODULE__{value: value}, input_limit) do
  (
    alias Elixir.Temper.Plug, as: OrderPlug, warn: false
    OrderPlug.Conn.fetch_query_params(value, length: input_limit)
  )
end
```

The compiler emits a direct call when every argument appears as a whole
numbered placeholder and the only other values are empty lists or Boolean literals. Positional
arguments can precede keyword options. Repeating or reordering placeholders
uses the variables already bound by the wrapper. Elixir handles other
expressions, including strings, arithmetic and nested calls. The [alias
regression](tests/connected_aliases.py) calls two generated APIs and verifies
that quoted placeholder text stays literal.

### Connected typespecs

Public connected functions and immutable connected class members use
the same types as Plug projections. Strings become `binary()`, Booleans
become `boolean()` and both integer widths become `integer()`. Nullable
values add `| nil`. Lists and pairs map recursively to lists and two-element
tuples. A constructor returns `%__MODULE__{}` and an instance method
takes that struct first.

A connected function with one unbounded type parameter can use it
directly in one or more arguments and as the result. For example,
`identity<T>(input: T): T` generates `@spec identity(t) :: t when t: var`.
A required callback argument may also use that parameter directly.
For example, a callback that updates the input value gives
`@spec update(t, (t -> t)) :: t when t: var`. Other callback inputs and
results use the same concrete types as ordinary parameters. A callback
with an unsupported argument or result causes the entire spec to be omitted.

For a host implementation restricted to a particular struct, a sibling
`_connected/<name>.types.json` can map the Temper parameter to the module
that exports its `t/0` type. The file uses the original Temper names.
For example, [putHeader.types.json](examples/plug/order_client/http/_connected/putHeader.types.json)
contains `{"C":"Plug.Conn"}`. The native side-by-side build sets
`{"C":"Temper.Plug.Conn"}`. The compiler uses the absolute module name
for both the input and result, independently of aliases in the function
body. It checks the signature, parameter name and module syntax. The
consumer must provide the named type. This setting adds no runtime checks.

For connected functions, explicit mappings can also cover several
unbounded type parameters. Each must occur directly as an input and have
a mapping. The [upload handoff](examples/plug/order_client/http/_connected/transferUpload.types.json)
uses `{"C":"Plug.Conn","W":"pid()"}` for the connection and worker.
The compiler checks module names and accepts the literal built-in type
`pid()`. It rejects extra names, incomplete mappings and arbitrary Elixir
expressions. Bindings also apply inside lists, nullable values, pairs
and callback inputs and results.

```temper
@connected
export let transferUpload<C, W>(conn: C, key: String, worker: W): Boolean;
```

```elixir
@spec transfer_upload(Elixir.Plug.Conn.t(), binary(), pid()) :: boolean()
```

A public Temper function can inherit the mapping from a connected
function it calls. In [the order client](examples/plug/order_client/main.temper),
`queueAttachment<C, W>` calls `transferUpload<C, W>` inside a callback.
The compiler follows the resolved type arguments, so the caller needs
no second mapping file. The host build emits

```elixir
@spec queue_attachment(Elixir.Plug.Conn.t(), pid()) :: Elixir.Plug.Conn.t()
```

The native build substitutes `Temper.Plug.Conn.t()` in both positions.
A caller can also inherit a mapping through another Temper function.
For example, the order client delegates search to a separate module.

```temper
export let searchOrders<C>(conn: C): C { search<C>(conn) }
```

```elixir
@spec search_orders(Elixir.Plug.Conn.t()) :: Elixir.Plug.Conn.t()

def search_orders(conn) do
  Temper.Orders.Search.search(conn)
end
```

The compiler follows resolved type arguments back from mapped functions
and immutable wrappers with identity constructors. It follows named calls
inside callbacks, across modules and through recursive functions. Calls
through function values supply no evidence. Each type parameter needs a
consistent mapping, even if the caller and callee declare them in different
orders. Missing or conflicting mappings leave the caller without a spec.

Without an explicit mapping the compiler omits unsupported specs,
including unresolved type parameters, optional or bubbling signatures
and mutable wrappers with explicit state. These declarations
describe the host contract without adding runtime checks. The
[BEAM test](tests/connected_specs.py) reads the compiled specs with
`Code.Typespec.fetch_specs/1` and calls the wrappers from Elixir.

### Connected function bodies

A host file can also contain an anonymous function. The
[shared fixture](../temper-funtests/cases/functions/connected/connected.temper.md)
uses `fn i, j, bonus -> sum_of3(i, j, bonus || 0) end` to call a
private Temper helper marked `@keep`. For optional arguments the host
receives the full argument list with `nil` for omitted values. The host
implements its defaults. Elixir checks general expressions when the
module compiles or the function runs. Host files are trusted application
code. Supply any external dependencies in the consuming Mix project.

With a Temper body, `@connected(["elixir"])` selects the host on Elixir.
Other backends, the interpreter and `--no-connected` use the reference
body. Without a backend list, all normal backend builds select the host.
A bodiless declaration always requires its host implementation when
reachable, even under `--no-connected`. A missing or empty implementation
fails translation with the expected file path. The reference body is
removed before analyzing mutations, so a host call stays effectful even
if its fallback looks pure.

The [Plug client](examples/plug/README.md#calling-plug-from-temper)
passes the connection as an opaque type parameter `C`. Temper checks
arguments and preserves the result type at each call. The host must
honor the signature. Elixir receives the connection directly, with no
runtime type parameter.

## Connected classes

An `@connected` class can supply its constructor and public instance
methods through Elixir functions. Use
`_connected/<Class>/constructor.ex` and `_connected/<Class>/<method>.ex`
beside the declaring module. The backend list and `--no-connected`
select the implementation just as for functions. Selecting Elixir
requires all public methods, even if only one is called.

Give every instance method a Temper body for a fallback, or leave all
of them bodiless and omit the backend list for a host-only class.
A generated constructor alone cannot serve as a fallback. Host-only
classes still require their files under `--no-connected`. The interpreter
reports the missing implementation when a host-only method runs.

The [order client](examples/plug/order_client/main.temper) uses this
form to hold a real Plug connection. Its
[constructor](examples/plug/order_client/http/_connected/Connection/constructor.ex)
uses `&Elixir.Function.identity/1`. The absolute name keeps local aliases
from changing the constructor. The compiler accepts a class mapping in
[`_connected/Connection.types.json`](examples/plug/order_client/http/_connected/Connection.types.json)
when the class is immutable, has one unbounded type parameter and takes
one argument of that type through this identity capture. With
`{"C":"Plug.Conn"}`, the wrapper and host connection have distinct types.

```elixir
@type t :: %__MODULE__{value: Elixir.Plug.Conn.t()}
@spec new(Elixir.Plug.Conn.t()) :: t()
@spec before_send(t(), (Elixir.Plug.Conn.t() -> Elixir.Plug.Conn.t())) :: Elixir.Plug.Conn.t()
```

The mapping covers direct uses of `C` in the method and its callback
arguments and results. For example, a predicate `fn(C): Boolean` becomes
`(Elixir.Plug.Conn.t() -> boolean())`. In `before_send/2` the callback
has type `fn(C): C`.
The callback receives the pending connection and returns the updated
connection. The caller wraps it again to invoke another wrapper method.

An immutable connected method with one required `String` parameter and
a `String?` result can read a binary from a map field. For example, the
[order client binding](examples/plug/order_client/http/_connected/Connection/bodyText.ex)
for `public bodyText(key: String): String?;` contains just this expression.

```elixir
Temper.Interop.binary_entry(:body_params)
```

The compiler recognizes this whole-file declaration at build time. No
`Temper.Interop` runtime module is needed. The field must be a literal
atom of up to 255 ASCII letters, digits or underscores, starting with a
lowercase letter. The generated method keeps the key dynamic.

```elixir
@spec body_text(t(), binary()) :: binary() | nil
def body_text(%__MODULE__{value: value}, input_key) do
  case value.body_params do
    %{^input_key => text} when is_binary(text) -> text
    _ -> nil
  end
end
```

The receiver must supply the named field. Missing entries, non-map
fields and non-binary values return `nil`. The guard accepts empty and
arbitrary binaries. It does not validate UTF-8. The [standalone
test](tests/binary_entry.py) covers dynamic keys, invalid declarations
and runtime behavior without Plug.

Two other bindings use the same field-name rules on immutable receivers.
`Temper.Interop.field(:method)` reads a field directly. The method must
take no arguments and return `String`, `Boolean`, `Int`, `Int64` or `Float64`.
The host supplies the declared type. A missing field raises `KeyError`
on a map. `Temper.Interop.has_key(:query_params)` takes a required
`String` and returns `Boolean`. A present key counts even if its value
is `nil`, a list or a map. A non-map field raises `BadMapError`.

The order client generates these methods from the two bindings.

```elixir
@spec method(t()) :: binary()
def method(%__MODULE__{value: value}) do
  value.method
end

@spec has_query_param(t(), binary()) :: boolean()
def has_query_param(%__MODULE__{value: value}, input_key) do
  Elixir.Map.has_key?(value.query_params, input_key)
end
```

For a map containing multiple kinds of structs, `struct_entry` selects
one field from an allowed struct. The [order client](examples/plug/order_client/http/main.temper)
declares `public uploadType(key: String): String?;`. Its binding is

```elixir
Temper.Interop.struct_entry(:body_params, [Plug.Upload, OrderPlug.Upload], :content_type)
```

The generated method checks both the runtime module and the field.

```elixir
case value.body_params[input_key] do
  %kind{content_type: entry} when kind in [Plug.Upload, OrderPlug.Upload] -> entry
  _ -> nil
end
```

The lookup uses Elixir's bracket access. Missing keys, unrelated structs
and plain maps with the same fields yield `nil`. The host must supply
the declared result type. An optional fourth argument can transform the
matched field with a flat remote capture using `&1`. The filename binding
uses `&Base.url_encode64(&1, padding: false)` so arbitrary bytes never
need to be decoded as text. Only matching entries invoke the capture.
The compiler checks the binding shape, including the module names and
method signature. The host function remains responsible for accepting
the field value, including `nil` if the struct allows it.

The [class fixture](../temper-funtests/cases/types/connected/connected.temper.md)
includes a mutable counter and an immutable doubler. The host constructor
returns an opaque value. Each method takes that value first, followed by
the Temper arguments.

| Host file | Elixir implementation | Observable result |
| --- | --- | --- |
| `Counter/constructor.ex` | `fn -> 0 end` | Each new counter starts at zero |
| `Counter/add.ex` | `fn n, i -> {nil, n + i} end` | Every alias observes the updated total |
| `Counter/total.ex` | `fn n -> {n, n} end` | Returns the total and leaves it unchanged |
| `Doubler/constructor.ex` | `fn -> nil end` | No mutable state needed |
| `Doubler/twice.ex` | `fn _, i -> i * 2 end` | Returns the result directly |

A private `var` field selects the mutable convention for all methods,
including readers. They return `{result, updated_value}`. The generated
wrapper stores the value under the instance reference in the caller’s
state map. Immutable instances carry the value in their struct. Host
calls can have side effects, so repeated calls must still execute.

This convention supports private fields and ordinary public instance
methods with required parameters. Public fields, static members,
accessors, overloaded host paths, optional parameters and bubbling
signatures are unsupported. Host functions must respect the declared
result types and implement any required integer wrapping themselves.

## Function imports

Directory modules can export functions, immutable scalar values and
immutable classes.
The compiler emits modules in frontend order in `lib/main.ex`. A nested
client can import its own library root with `import("..")`. In this case
the root must satisfy the same export and initialization restrictions as
other dependencies. The [Plug key gate](examples/plug/README.md#validating-idempotency-keys)
calls a root function returning an immutable decision struct.
Each `temper_main/0` run executes top-level expressions once per module.
Dependencies run before the root and clients importing the root run after it. Loading the file is silent.
For example, when two handlers import a shared formatter, its setup runs
once before either handler starts, even across several requests in the run.
Calling a handler directly from Elixir skips the program entry point.

A private helper stays private to its
defining module. Calls and captures use the exporting module's name, so
two modules can export the same function name.

The [shared fixture](../temper-funtests/cases/imports/functions/functions.temper.md)
uses the same function as a direct call and a reducer.

```temper
let { normSquared } = import("./exporter/");
export let norm(x: Float64, y: Float64): Float64 {
  normSquared(x, y).sqrt()
}
export let something(vals: Listed<Float64>): Float64 {
  vals.reduceFrom(0.0, normSquared)
}
```

For a library named `demo`, the compiler emits these functions.

```elixir
def norm(x, y) do
  temper_math(:sqrt, Temper.Demo.Exporter.norm_squared(x, y))
end

def something(state, vals) do
  {Enum.reduce(temper_items(state, vals), 0.0, &Temper.Demo.Exporter.norm_squared(&2, &1)), state}
end
```

Temper passes the accumulator first. Elixir passes the element first,
so the capture reverses the arguments. The state argument belongs to
`Listed`, which can refer to a mutable builder. The remote function takes
only its two floats.

### Imported constants

The [value fixture](../temper-funtests/cases/imports/values/exporter/) uses
a private helper and a temporary variable to initialize an export.

```temper
let foo(): List<Int> {
  return [21 + 21, 42];
}
var a = foo()[0];
a = a;
export let magicNumber = a;
```

The generated dependency has one public getter.

```elixir
defmodule Temper.Demo.Exporter do
  def magic_number(), do: 42
end
```

The compiler follows the frontend’s initialization order, which can differ
from the textual order of declarations. Each binding keeps its
value even if the temporary changes later. The evaluator accepts scalar
literals, earlier local bindings, wrapping Int32 addition, subtraction
and multiplication, and in-bounds reads of immutable list literals.
A local zero-argument helper must have a single return statement.
Every list element must pass the same checks. Evaluation stops at 64
nested expressions or 4096 expression visits per module.

Dependencies with tests of their own remain unsupported. Root tests can use imported symbols. Supported scalar types are Boolean, Int32, Int64, Float64 and String.

### Imported snapshots

The [modules fixture](../temper-be-testkit/programs/modules/modules.temper.md)
imports a counter and a function that changes it. The root reads the value
once at import time. The owner keeps accepting updates through its functions.

```temper
let { calls, bump } = import("./counter");
console.log("${calls} ${bump()} ${calls} ${bump()}");
```

With an initial count of zero this prints `0 1 0 2`. Calling `temper_main/0`
again produces the same output. Each dependency initializes in frontend
order. A state key includes the owner module, so two dependencies and the
root can all use the same variable name. Stateful calls receive and return
the current map. Root functions and ordered ExUnit tests can read the
snapshot after the owner changes.

Directory modules can also forward stateful functions through other
modules. For example, the [order response client](examples/plug/order_client/responses.temper)
calls [History](examples/plug/order_client/history/main.temper), which
calls [Outcomes](examples/plug/order_client/outcomes/main.temper).
History stores the starting streak and maintains the longest run of
errors. Outcomes owns the current streak.

The compiler propagates each function's reads and writes across the
import chain. An initializer that reads or changes an earlier module's
state receives the accumulated map. An independent owner can still
initialize itself. The generated order client starts both in this order.

```elixir
def temper_main() do
  state = %{}
  state = Elixir.Map.merge(state, Temper.Orders.Outcomes.temper_main())
  state = Temper.Orders.History.temper_main(state)
  state = Elixir.Map.put(state, {Temper.Orders, :responses}, 0)
  state = Elixir.Map.put(state, {Temper.Orders, :errors}, 0)
  state
end
```

An imported scalar keeps its value at the point of import. If an
intermediate initializer increments a shared counter from zero to one,
that module can retain zero while a later root import captures one.
Calling through either path subsequently advances the same counter.
A test-only import takes its copy after the library finishes startup.
Generated ExUnit setup fetches it from the initial snapshot. Later tests
can change the live owner without changing that copy or rerunning startup.
Arbitrary initializer assignments remain open.

### Sibling libraries

A work root can contain several named Temper libraries. Each produces a
separate Mix project. The [library fixture](../temper-be-testkit/programs/imports-library/imports-library.temper.md)
imports functions, constants and immutable classes from two siblings.

```temper
let { sum } = import("modules");
let { twice, base } = import("modules/helpers");
export let both(n: Int): Int { sum(n) + twice(n) + base }
```

By default the generated `mix.exs` uses local paths such as
`{:temper_modules, path: "../modules"}`. Keep sibling directories together.
[Hex packages](#hex-packages) use versioned requirements instead.
Raw Elixir loads the same sources relative to the generated file. The
consumer uses names from the producer's interface, including escaped fields
such as `end_`. The generated entry point runs dependency initializers in
frontend order. If two libraries share a dependency, its initializer runs
once per invocation. Requiring the file alone leaves startup effects pending.

The shared fixture prints 13 lines, including `both 29` and
`ratio true true false`. With `TEMPER_ELIXIR_MIX=1` the conformance suite
also compiles with warnings as errors and compares `mix run --no-compile run.exs`
with the raw Elixir trace. CI enables this check.

For libraries built together, the driver carries each exported function’s
scalar reads and writes into the next compilation. The caller forwards a
snapshot only to functions that need it. The [Plug validation policy](examples/plug/key_policy/main.temper)
keeps the request gate pure and records the actual response separately.

```temper
export var responses = 0;

export let record(status: Int): Int {
  responses += 1;
  observe(status)
}
```

```elixir
def record(state, status) do
  responses_2 = Elixir.Map.fetch!(state, {Temper.Policy, :responses})
  state = Elixir.Map.replace!(state, {Temper.Policy, :responses}, temper_wrap((responses_2 + 1), 32))
  Temper.KeyValidation.observe(state, status)
end
```

Start with `Temper.Policy.temper_main()`. The result of `record/2` is
`{rejected_count, next_state}`. The caller can reuse the original snapshot.
Qualified keys keep equal names in different libraries independent. Two
paths to one producer share its updates during a run. Treat the map as
opaque and read it through the generated accessors.

The consumer checks arities before running initializers, including the
extra state argument even when a default parameter also exposes the
shorter arity. Stateful modules persist each export’s required keys in
the BEAM attribute `:temper_state`. When Elixir compiles the consumer,
a missing attribute or changed key list fails before either initializer
runs, even if the arity still matches. Unrelated exports can change
without affecting this check.

The generated packages can be installed separately. The Temper driver
still needs the producer in the same build to infer its effects. The key
check does not cover changed value types under the same keys or hot code
replacement after consumer compilation.

### Imported classes

The [type fixture](../temper-funtests/cases/imports/types/) defines a
class in one module and constructs it in another.

```temper
// exporter
export class ExportedClass(public foo: Int) {}

// root
let { ExportedClass } = import("./exporter");
let x = new ExportedClass(42);
console.log("foo = ${x.foo}");
```

The generated library for `demo` keeps the struct under its defining module.

```elixir
defmodule Temper.Demo.Exporter do
  defmodule ExportedClass do
    defstruct [:foo]

    def new(foo) do
      %__MODULE__{foo: foo}
    end
  end
end

defmodule Temper.Demo do
  def temper_main() do
    x = Temper.Demo.Exporter.ExportedClass.new(42)
    IO.puts(("foo = " <> to_string(x.foo)))
    nil
  end
end
```

Two modules can export classes with the same name. The compiler resolves
each reference by declaration and rejects directory paths that would
overwrite a nested class. It checks identity comparisons across the library,
including tests. A comparison in the caller can require a `temper_id` in
the defining module. An `@auto("==")` method still compares fields.

Imported classes with a generated Temper implementation require immutable
scalar fields and no type parameters.
They can implement exported interfaces. Functions and methods can take
and return exported classes, interfaces and scalars, including nullable
forms. Top-level functions can also pass their own unbounded type
parameters directly as arguments and results, as in `relay<C>(conn: C): C`.
Generic methods and nested generic containers remain unsupported here.
Imported calls must be non-bubbling and require no runtime heap. Void
results are supported.

### Imported connected classes

An imported [connected class](#connected-classes) may use unbounded class
type parameters for its private immutable fields and method signatures.
The host owns the wrapped value. Callers construct it and call its methods
without sharing a mutable heap between modules.

The supported values are scalars, the class’s own type parameters and
one level of immutable lists of either, including nullable values. A
method can accept a callback with required arguments and no bubbling.
The callback can close over an immutable value such as the order label.
Mutable fields, bounded type parameters, generic methods and callbacks
requiring a mutable heap are outside this import convention.

Host files belong to the declaring directory. A missing
`http/_connected/Connection/constructor.ex` produces a diagnostic even
when a file with the same name exists at the library root. Building from
the library with `-w .` resolves the same files as an absolute work root.

### Imported protocols

The [object literal fixture](../temper-funtests/cases/classes/object-literals/)
puts a local `Person` and an imported `Circle` in one list. The dependency
declares `Stringable`. The root module implements that same protocol
for its own struct. Both explicit and inferred constructors participate.

```temper
let { Circle, Rectangle, Stringable } = import("./extra-class");
let person2 = { name: "Bob", age: 45 };
let circle2 = { radius: 1 };
```

The generated root module includes this implementation.

```elixir
defimpl Temper.ObjectLiterals.ExtraClass.Stringable, for: Person do
  def to_string_(receiver), do: Person.to_string_(receiver)
end
```

Dispatch uses the declaring module even when the caller imports an
alias. The same lookup drives `is` and `as`. A public field can satisfy
a getter, and a default method can call an override on the receiver.
A test-only implementation disables Mix consolidation in the test
environment. Production builds still consolidate the protocol.

Imported interfaces currently require ordinary instance methods or
properties, no interface parents or type parameters, and no optional
method arguments. Empty markers have no protocol for runtime checks.
Implementations that need a heap argument are rejected because the
dependency has already defined the protocol without that argument.

### Imported defaults

In the [shared defaults program](../temper-be-testkit/programs/defaults/),
the closing delimiter defaults to the opening delimiter.

```temper
export let wrap(text: String, open: String = "[", close: String = open): String {
  "${open}${text}${close}"
}
```

The generated function resolves each argument inside the callee. That
allows the second default to see the value chosen by the first.

```elixir
def wrap(text, open \\ nil, close \\ nil) do
  open = (case open do nil -> "["; temper_result -> temper_result end)
  close = (case close do nil -> open; temper_result -> temper_result end)
  (open <> text <> close)
end
```

Both an omitted argument and an expression returning null pass `nil`.
A supplied `false` or zero stays intact. The shared program calls
`wrap("b", "<")` and gets `<b<`. Its private counter advances exactly
twice across four calls to `range`, which has a side effect in a default.

The same rules apply to constructors and methods. When no default reads
the receiver and the assignments are simple field copies, an immutable
constructor can build the struct in one expression.

```elixir
def new(left \\ nil, right \\ nil) do
  left = (case left do nil -> 1; temper_result -> temper_result end)
  right = (case right do nil -> 2; temper_result -> temper_result end)
  %__MODULE__{left: left, right: right}
end
```

A dependency may log inside a default expression. Executing a log during
dependency initialization remains unsupported.

### Optional callback arguments

Named functions, including imports, can be stored at full arity. In
`elixir_optional_captures_apply_defaults_at_invocation`, the generated
Elixir stores `&Temper.A.Headers.select/3` in a list. A call with only
a path becomes `transform.(path, nil, nil)`. The function evaluates
defaults in parameter order each time it runs. A direct call resolved
through an alias leaves no unused capture binding.

Local functions can also read enclosing values in their defaults. The
following [CLI regression](../tempest/tests/cli.rs) logs each evaluation
of `trace`. The second parameter can use the first parameter's default.

```temper
let trace(value: String): String {
  console.log("default:${value}");
  value
}
export let route(path: String): Void {
  let render(name: String = trace(path), header: String = trace(name)): String {
    "${name}:${header}"
  }
  console.log("ready");
  console.log(render());
  console.log(render("json"));
  console.log(render("text", "plain"));
}
```

The generated Elixir uses one anonymous function with two arguments.

```elixir
  def route(path) do
    render = fn name, header ->
      name = (case name do nil -> trace(path); temper_result -> temper_result end)
      header = (case header do nil -> trace(name); temper_result -> temper_result end)
      (name <> ":" <> header)
    end
    IO.puts("ready")
    IO.puts(render.(nil, nil))
    IO.puts(render.("json", nil))
    IO.puts(render.("text", "plain"))
    nil
  end
```

Calling `route("/orders")` prints `ready` before any default runs.
The three calls evaluate `trace` twice, once and zero times respectively.
Named captures that require an extra state argument or can bubble are
still rejected.

## Pattern matching with std/regex

The [Plug upload handler](examples/plug/src/range.temper) uses named
captures to parse a Content-Range header. For example, this prints 3.

```temper
let { ... } = import("std/regex");
let pattern = /^bytes (?first=[0-9]+)-(?last=[0-9]+)\/(?total=[0-9]+|\*)$/;
console.log(pattern.find("bytes 3-6/*").groups["first"].value);
```

Generated Elixir builds an OTP `:re` pattern from Temper nodes. Literal
characters are encoded as code points and capture names stay in a list
of strings. `found` returns a boolean. A failed `find` bubbles. On success
`full` holds the entire match and `groups` contains participating captures,
including empty captures. A group named `full` has its own entry.

`split` and pure callback `replace` advance one Unicode scalar after
an empty match while preserving that character in the output. For
`/a*/` on `🌍a`, replacing each match with a dash gives `-🌍-`.
Splitting gives `["", "🌍", "", ""]`.

When a program enumerates `groups`, names appear in pattern order,
including outer captures before nested ones. A repeated name takes
the position of its first participating capture and the value of its
last participating capture. See the [ordered deployment tag response](examples/plug/README.md#deployment-tags-over-cowboy).

The shared match and zero-advance cases and CLI regressions cover
this subset. Closed module patterns are rebuilt on access. Stateful
replacement callbacks, invalid dynamic
patterns and engine limits on repetition still need parity checks.

## Calendar dates with std/temporal

Temper dates cross the Elixir boundary as `%Date{}` values in the ISO
calendar. The constructor uses `Date.new/3` and invalid dates bubble.
`Date.today()` uses UTC. The day of the week runs from Monday (1)
through Sunday (7). `Date.yearsBetween` counts anniversaries using the
month and day and rounds down, including for negative intervals.

| Start | End | Years |
| --- | --- | --- |
| 2020-02-29 | 2021-02-28 | 0 |
| 2020-02-29 | 2021-03-01 | 1 |
| 2021-03-01 | 2020-02-29 | -2 |

The [Plug example](examples/plug/README.md#calendar-dates-over-cowboy)
requires canonical four-digit years. Temper’s own `fromIsoString` accepts
a wider range. It reads a year field of at least four code points followed
by two two-character fields. Each component uses the standard Int32
parser. For example, `-001-01-01` formats as `-0001-01-01`.
The backend preserves Int32 wrapping in year differences and in the
weekday calculation for the minimum Int32 year.

Direct `Date.decodeFromJson` and `date.encodeToJson` read and write
JSON strings. The frontend currently reports a missing `Date.jsonAdapter`
when deriving an `@json` record with a Date field. The Plug example
parses strings in Temper and returns native dates for Elixir to encode.

## Writing JSON with std/json

The [profile response](examples/plug/src/profile.temper) uses two
`@json` types. An anonymous profile includes `"name":null`. An unversioned
response omits the revision field entirely. A versioned response includes
it even when the value is zero.

```temper
let { JsonTextProducer } = import("std/json");

@json class Profile(public name: String?, public token: String) {}
@json class VersionedProfile(public name: String?, public token: String, public revision: Int64) {}

export let versionedProfileJson(name: String?, token: String, revision: Int64?): String throws Bubble {
  let out = new JsonTextProducer();
  if (revision == null) {
    Profile.jsonAdapter().encodeToJson(new Profile(name, token), out);
  } else {
    VersionedProfile.jsonAdapter().encodeToJson(new VersionedProfile(name, token, revision), out);
  }
  out.toJsonString()
}
```

The generated function returns the JSON string and the updated state.

```elixir
def versioned_profile_json(state, name, token, revision) do
  {out, state} = temper_json_new(state)
  state = if is_nil(revision) do
    json_adapter = Profile.json_adapter()
    profile = Profile.new(name, token)
    {_, state} = temper_json_encode(state, json_adapter, profile, out)
    state
  else
    json_adapter_2 = VersionedProfile.json_adapter()
    versioned_profile = VersionedProfile.new(name, token, revision)
    {_, state} = temper_json_encode(state, json_adapter_2, versioned_profile, out)
    state
  end
  {temper_json_finish(state, out), state}
end
```

A generated adapter writes through `JsonProducer`. The same event can
write text or build a syntax tree. In the latter case an Int64 stays an
Int64 even when its value fits in an Int32. The tree producer keeps a
stack of nodes, so taking a snapshot before closing an array bubbles
without discarding its contents.

A producer has its own entry in the explicit state map. Aliases share
that entry. A stack tracks open arrays, object keys and completed values.
The output accumulates in reverse order as iodata until a snapshot
flattens it. Object properties retain their order and duplicate keys.
Control characters use Temper’s lowercase hex escapes. A snapshot of
an unfinished array bubbles, and the caller can still close the array
and retry. A mismatched close leaves the producer invalid.

The compiler supports direct writes of null, booleans, strings, Int32,
Int64, Float64 and verbatim numeric tokens. As in the Temper library,
callers supply valid numeric tokens. The CLI and shared test harness
resolve the standard library’s naming interface. The compiler emits the
helpers needed by each consumer.

## Reading JSON with std/json

The [profile reader](examples/plug/src/profile.temper) requires an object
with both a name and a token. It accepts JSON null as the name. Missing
keys, an incorrect type or malformed input bubble to the caller.

```temper
let { parseJson, NullInterchangeContext } = import("std/json");

export let readProfile(text: String): Pair<String?, String> throws Bubble {
  let profile = Profile.jsonAdapter().decodeFromJson(parseJson(text), NullInterchangeContext.instance);
  new Pair(profile.name, profile.token)
}
```

```elixir
def read_profile(text) do
  profile = temper_json_decode(Profile.json_adapter(), temper_json_parse(text, :tree), :json_context)
  {profile.name, profile.token}
end
```

The generated `read_profile/1` takes a binary and returns a pair such as
`{nil, "abc"}`. Reading needs no mutable state. It uses Erlang/OTP 27’s
`:json.decode/3` callbacks to build tagged nodes. Each object property
retains a list in source order, even for duplicate keys. Both
`propertyValueOrNull` and `propertyValueOrBubble` select the last entry.
JSON null has its own tag and is distinct from the missing-key result.

The compiler supports array elements, object properties, Boolean and
string content and type checks including `JsonNumeric`. With a concrete
`JsonSyntaxTreeProducer`, `parseJsonToProducer` records errors on the
producer. A failed `toJsonSyntaxTree()` leaves `jsonError` readable.
A successful snapshot can be read again. On an OTP parse failure a
diagnostic scan identifies the expected token and unconsumed suffix.
That suffix may contain submitted data. The Plug example sends a fixed
422 response and keeps the diagnostic out of the HTTP body.

All 20 outputs of the shared JSON syntax-tree program match the interpreter.
The backend accepts the default context and explicit
`NullInterchangeContext.instance`. A concrete `OrNullJsonAdapter<Int>` or
`OrNullJsonAdapter<Int64>` constructed directly with the matching built-in
adapter maps JSON null to Temper null and uses checked numeric conversions
otherwise. The [profile edit](examples/plug/src/profile.temper) requires an
integer node first so a fractional revision cannot be truncated to a match.

With a concrete `JsonTextProducer`, `parseJsonToProducer` preserves member
order and duplicate names. For example, `{ "x": 1.20, "a": null, "x": 3 }`
becomes `{"x":1.2,"a":null,"x":3}`. Use the tree parser to validate input.
A text producer can emit a completed value despite trailing garbage.
Recovery of partially emitted containers, malformed Unicode and raw
control characters still need parity checks. Custom contexts and user-defined
producer implementations remain open.

### Generated JSON adapters

The [shared adapter program](../temper-be-testkit/programs/json-adapters.temper.md)
checks nine results. These include renamed properties, nullable strings,
nested lists of records, sealed variants chosen by field names or an
explicit discriminator, a custom numeric encoding, missing required fields
and unknown variants. A list decoder bubbles if an element fails.

List and nullable adapters now wrap another adapter. They compose with
String, Boolean, Int, Int64, Float64 and generated records. For example,
`List<Row?>` accepts a null element, while `List<Float64>?` accepts a null
list. A null element in that second list still fails. The CLI regression
round trips nested integer lists and checks a successful batch after
four rejected ones. Adapter structs currently require a stateful encoder
and a stateless decoder.

The [subscription endpoint](examples/plug/README.md#typed-subscriptions-over-cowboy)
uses this Temper schema.

```temper
@json class Subscription(
  public topics: List<String>,
  public alerts: Boolean?,
  public aliases: List<String?>,
) {}
```

The parser accepts `{"topics":["茶"],"alerts":false,"aliases":[null]}`.
Omitting `alerts` or putting null in `topics` yields 422. The application
handles a malformed body separately with 400.

### Numeric JSON projections

The profile revision stays an integer through parsing and serialization.
A value of 9,007,199,254,740,993 survives an Int64 round trip. Converting
that same Int64 node to Float64 bubbles because the conversion can lose
precision. The [CLI comparison](../tempest/tests/cli.rs) checks each
node kind, token text and three numeric projections against the interpreter.

| JSON input | Node | Observable behavior |
| --- | --- | --- |
| `-0` | JsonInt32 | The token becomes `0`. |
| `-0e3` | JsonFloat64 | The token becomes `-0.0`. |
| `-1.9` | JsonFloat64 | Both integer projections truncate to −1. |
| `2147483648` | JsonInt64 | Int32 conversion bubbles. |
| `-9223372036854775808` | JsonNumericToken | The positive magnitude exceeds Int64 but the signed value converts exactly. |
| `1E+999` | JsonNumericToken | The spelling survives and Float64 conversion yields infinity. |

OTP normalizes some exponent strings before invoking a callback. The
decoder advances a cursor through the source for exponent values,
skipping quoted strings and keeping the cursor across nested containers.
This preserves signed zero and the original spelling of overflowing
exponents. Ordinary integer reads do not scan the input again.

## Running generated tests

Temper `test("…")` declarations compile to a separate ExUnit suite. From
the repository root, build the CLI as above and run the counter tests with

```sh
example=crates/temper-be-elixir/examples/counter
target/debug/temper test -w "$example" -b elixir -v
elixir "$example/temper.out/elixir/counter/test/main_test.exs"
```

`temper test` builds the library and runs its tests. The CLI reads the
original Temper names and failure messages from
`temper.out/elixir/counter/test-results.xml`. A failing test makes the CLI
return a nonzero status. The last command runs the generated file directly
with ExUnit's normal formatter. It loads the sibling `lib/main.ex` and
needs no Mix project.

The [shared assertion fixture](../temper-funtests/cases/testing/asserts/asserts.temper.md)
includes one deliberate failure. The functional harness compares every
ExUnit test name and result with the interpreter and checks the declared
failure separately. Three tests pass. The fourth reports all three
diagnostics in order, including two from loops inside a helper.

The fixture also reads a module-level list of immutable vectors. Its
generated accessor is

```elixir
def unit_vecs(), do: [Vec2.new(1.0, 0.0), Vec2.new(0.0, 1.0)]
```

Rebuilding those values is safe when the constructor only copies literal
arguments into fields and no caller observes object identity. The compiler
rejects this transformation for effectful arguments and identity checks.

Straight-line tests ending in simple checks use ExUnit's native `assert`.
Temper soft assertions keep going after a mismatch, so the backend groups
adjacent final checks into one strict tuple comparison when evaluation
order is safe. ExUnit shows one tuple diff. The CLI uses the
`@tag temper_checks` labels to report each mismatch in source order
without evaluating the operands again.

Local games that never escape become ordinary Elixir bindings. Calls that
share mutable objects still pass a state map. An isolated setup call can
take `%{}` and discard its returned map. Tests that inspect prior failures,
stop early with `test.assertHard`, or need lazy custom diagnostics retain
the per-case helper. Use an inline
function literal for a custom message. The supported `std/testing`
operations are `assert`, `assertHard`, `passing`, `messages` and
`softFailToHard`. Test-only classes and functions live with the suite.
Tests have the same expression restrictions as production code.

The [counter tests](examples/counter/src/counter.test.temper) cover the
compiled Add and Read transitions. The [game tests](examples/blocks/src/probe.test.temper)
exercise snapshots, aliases and independent mutable instances. The
[OTP harness](examples/counter/actors.exs) is separate handwritten Elixir
for process behavior such as simultaneous starts, crashes and closure.

### Shared variables in tests

A test can read a private module variable written by an earlier test.
This also applies to writes through a helper and writes made before a
hard assertion stops a test.

```temper
var count = 5;
let bump(): Int { count += 1; count }
test("first") { assert(bump() == 6); }
test("second") { assert(count == 6); }
```

The compiler identifies tests that read or write these variables, including
transitive helper calls. For those cases, ExUnit `setup_all` evaluates the
selected bodies in declaration order. Each receives the preceding scalar
values and a fresh assertion context. Each ExUnit test reports its own
result even when ExUnit shuffles the reporting order. Excluding a test
also excludes its writes. Independent tests retain their usual ExUnit
bodies and can run separately.

When tests use library state, the generated file calls `temper_main/0`
once and keeps only the scalar fields those tests access. For example,
the [reach fixture](../temper-be-testkit/programs/reach.temper.md) calls
`shown(2)` during initialization and then prints `shown 2` from another
call. The test sees the first result, 3, and a call count of 2. It can
reset that count and call the same production function again.

Test-only variables can start with integer, float, boolean or string
literals. Test-only Int32 constants can also use arithmetic on immutable
library literals. The suite merges these values with the selected library
fields. A private scalar initialized by a direct function call can retain
the result without calling the function a second time. The suite shares
no object heap between cases. The setup timeout and log capture apply
to the group. Console output from independent cases can interleave with
the group's output.

## Calling a class

Each class becomes a nested module with a struct and a `new` function.
Methods on this immutable counter take the receiver first. The example generates
the following API, which you can use in IEx after loading `lib/main.ex`.

```elixir
alias Temper.Counter.{Add, CounterState, Read}
initial = CounterState.new(40)
next = CounterState.handle(initial, Add.new(2))
42 = next.total
40 = initial.total
^next = CounterState.handle(next, Read.new())
```

An immutable field is a struct key. Temper checks visibility before
translation. Elixir callers can inspect all struct keys, including private
fields. Private methods become `defp`. A top-level helper needed by a
nested class becomes a callable function marked `@doc false`.

Receiver names come from the class in snake case, dropping a trailing
`_state` (`GameState` becomes `game`). The generator appends underscores
when a parameter, local, or reserved word would collide with the receiver.
Calls use the short names of nested modules. The generator adds explicit
aliases for forward references and uses qualified names when a short
name would shadow another module.

## Builtin types as values

A function can return a builtin type or pass one through another function.
The frontend accepts six scalar types here. Elixir callers receive a fixed
atom for each one, so the two integer widths remain distinct.

| Temper value | Elixir result |
| --- | --- |
| `Void` | `:void` |
| `Boolean` | `:boolean` |
| `Int` or `Int32` | `:int32` |
| `Int64` | `:int64` |
| `Float64` | `:float64` |
| `String` | `:string` |

For example, the declaration `export let favorite: Type = Int64;` emits
`def favorite(), do: :int64`. Returning the type `Void` is distinct from
returning the value `void`, which produces `nil`. The shared frontend
still rejects identity comparisons on `Type`. Elixir atom equality has
no corresponding Temper guarantee here. User-defined and parameterized
types as runtime values remain outside this translation.

## Tagged templates

The [classes program](../temper-be-testkit/programs/classes.temper.md)
uses a tagged template to select overloaded append methods. Its output
includes `SELECT 7, 'x' FROM rect Rect(2, 2)`. The generator keeps nested
groups of local declarations and append calls in the selected branch.
An interpolation with a side effect runs once in source order. An unselected
branch performs no appends. Assignments to outer locals still need explicit
results at control-flow joins.

## Empty values

Temper has one `Empty` value. Elixir represents it as `:ok`, so a successful
cast to `Empty` stays distinct from a failed cast recovered with `null`.

```temper
export let make(): Empty { empty() }
export let cast(value: AnyValue): Empty? { (value as Empty) orelse null }
export let same(a: Empty?, b: Empty?): Boolean { a == b }
```

The generated functions use ordinary pattern matching and strict equality.

```elixir
def make() do
  :ok
end

def cast(value) do
  case value do
    :ok -> :ok
    _ -> nil
  end
end

def same(a, b) do
  (a === b)
end
```

For two operands of type `Empty` or `Empty?`, the frontend compares whether
each is null. Both expressions still run once, left to right. Elixir can
compare the values directly because the only possibilities are `:ok` and
`nil`. The named argument fixture exercises an `empty()` callback result.

## Generic class checks

Temper can prove that the parameter `T` in `Effect<T>` is the same
parameter used in the runtime check. The interpreter then compares class
declarations. The Elixir backend checks the corresponding struct module.

```temper
export interface Effect<T> {}
export class Plain<T>(public text: String) extends Effect<T> {}
export class Happened<T>(public event: T) extends Effect<T> {}
export let describe<T>(e: Effect<T>): String {
  if (e is Plain<T>) { e.text } else { "*" }
}
export let read<T>(e: Effect<T>): String {
  (e as Plain<T>).text orelse "unknown"
}
```

The generated functions use the same `Plain` module for every type argument.

```elixir
def describe(e) do
  if is_struct(e, Plain) do
    e.text
  else
    "*"
  end
end

def read(e) do
  case e do
    %Plain{text: text} -> text
    _ -> "unknown"
  end
end
```

In `read`, only the cast can fail. The receiver is a local and the field
is immutable. The fallback runs only on a miss. When a receiver expression
can itself bubble, the handler covers the whole expression. A cast without
a local handler still bubbles on a mismatch.

The frontend rejects `value is Plain<String>` when all it knows is that
`value` has type `AnyValue`. The Elixir struct tag alone cannot establish
the type argument. Interface targets require separate dispatch logic.

## Sealed interface dispatch

For a leading `is` test on a required, non-nullable sealed marker parameter,
the backend can emit a function clause for each local variant. This works
for functions and methods, including a direct Boolean test, a chain of
early returns and a tail `when`. The counter's implicit fallback becomes
a head matching `%Read{}`. An Elixir caller passing an unrelated value to
`handle/2` now gets a function clause error. The actor still validates
messages before dispatch.

The pass leaves open interfaces, generic interfaces, default arguments
and decisions after other work on the ordinary control-flow path. It
also leaves a branch in place when it must fall through into shared code.
A forward reference uses a map pattern on `__struct__` until Elixir can
expand the struct.

## Equality and identity

For an ordinary class without an equality operator, this Tempest frontend
rejects a direct non-nullable `a == b`. With nullable operands it can emit a
reference comparison after the null checks. The backend looks for those
`Identical` instructions in the compiled module. It keeps a fresh `temper_id`
for compared classes, implementations of compared interfaces, and
all mutable handles. Unresolved operand types conservatively retain IDs.

Other immutable structs have no reference field. Two independently constructed
snapshots with identical data can therefore compare equal under Elixir
`===`. This is a change for callers inspecting generated structs. The layout
can change if a later build adds a Temper identity comparison. Recompile
consumers together and avoid treating these structs as a stable wire format.

Temper's `@auto("==")` and `@operator("==")` dispatch to methods. Call the
generated method to use that policy from Elixir. For example, `Label.eq/2`
in the probe compares only IDs, while Elixir compares all struct fields.

Run the comparison from `examples/equality` with the relevant runtimes on PATH.

```sh
for backend in interp js py elixir; do
  temper run -b "$backend" --library eq
done
```

## Immutable struct updates

The backend recognizes a copy when a constructor assigns every field exactly
once from a distinct required parameter and has no other work. It maps each
parameter to its destination field before examining the arguments. A direct
read of that field from `this` or a local binding can be left out of the
update. When several sources match, it chooses the one with the most matching
fields and evaluates the remaining arguments in source order.

In the blocks example, `new Piece(kind, x + dx, y, rotation)` becomes
`%{piece | x: temper_wrap((piece.x + dx), 32)}`. An unchanged
copy returns the existing value. Identity-bearing classes, generic classes,
default parameters, computed constructors and calls with no matching fields
keep the ordinary constructor call.

## Passing mutable state explicitly

For a library named `demo`, start with this Temper class.

```temper
export class Tally(public var n: Int) {
  public inc(): Int { n += 1; n }
}
```

The generated constructor, field accessors, and method take an immutable
state map first and return `{result, state}`. Start with `%{}` and pass
the returned map to the next call. The receiver holds a stable identity,
so aliases see the same writes when given the same map.

```elixir
alias Temper.Demo.Tally
{counter, initial} = Tally.new(%{}, 40)
other_name = counter
{41, next} = Tally.inc(initial, counter)
{41, ^next} = Tally.n(next, other_name)
{nil, final} = Tally.n(next, other_name, 42)
{42, ^final} = Tally.n(final, counter)
{40, ^initial} = Tally.n(initial, counter)
```

Before following calls, the compiler can replace a local, single-field
mutable wrapper with its field value. This applies inside top-level functions and tests
when the constructor simply stores its argument and every use is a read,
an immutable alias, a straight-line write or a recognized update of the form
`field = field.operation(arg)`. Returning the handle, passing it to another
function or storing it in another object prevents the optimization.

After scalar replacement, copy propagation removes redundant local bindings
across functions, methods and tests. For example, both games can use
`initial` directly until their first shift. When a snapshot immediately
follows a binding, the compiler can name the original value `before` and
bind `game` at its first update. Calls and field reads still execute once
at their original positions. The backend turns a branch that assigns the same local in each arm into a
lazy Elixir `if`. An arm with no assignment uses the incoming value. A
selection returned immediately can become the function’s final expression.
For other branches, only paths that reach the next read can invalidate a
copy. Captures, ambiguous writes and loop-carried changes keep separate
bindings. The [connection example](examples/connections) exercises nested
branches and compares both compiled modules with a handwritten reference.

This can change the generated Elixir calling convention. In the blocks
example, `trace_move/0` now returns a `MoveTrace` struct directly. Previously
`trace_move/1` took a map and returned a pair. Recompile callers together.

The compiler follows remaining calls transitively. A function that reaches a mutable
field also takes state and returns a pair, even for a read. Functions
that need no mutable fields keep their ordinary signatures. The generated
`temper_main/0` starts with an empty map when needed. A Temper `orelse`
fallback sees the state at the point of failure, including earlier writes.

The map is named `state` unless that name is taken, in which case the
generator uses `temper_state`. Intermediate results use source bindings,
field names or call names, with numeric suffixes to prevent collisions.
Arguments that can change state are still evaluated in source order.

In tail position, a setter or another stateful `Void` call already returns
the required `{nil, state}` pair. The compiler forwards it directly. When a
`Void` function ends by discarding a non-void result, the generated function
still extracts the updated state and returns `{nil, state}`.

No process owns the map. Passing a snapshot to a different process gives
it an independent starting point. Discarding the map allows the BEAM to
reclaim it. A retained map keeps its object entries even after the last
handle goes out of scope. For long-lived workloads, bound the lifetime of
each map or use immutable instances as in the counter example. The previous
process dictionary API and `temper_release/1` have been removed.

### Mapping with a captured accumulator

A local bound to the result of an immediate list map can carry a running
total. For example, `prefixes([1, 2, 3])` returns `[1, 3, 6]`.

```temper
export let prefixes(xs: List<Int>): List<Int> {
  var sum = 0;
  let out = xs.map { (n: Int): Int => sum += n; sum };
  out
}
```

The generated function uses the native list and a single integer seed.

```elixir
def prefixes(xs) do
  sum = 0
  {out, _} = Enum.map_reduce(xs, sum, fn n, sum ->
    sum = temper_wrap((sum + n), 32)
    {sum, sum}
  end)
  out
end
```

The callback returns the element to emit and the seed for the next call.
Here they happen to be equal. If later code reads `sum`, the compiler
binds `{out, sum}` instead. An empty list leaves the seed unchanged.
The compiler recognizes a single assignment to a captured local followed
by a return. Both expressions must be total and the callback must run
without shared heap state. A `Listed` input can still use a snapshot of
a shared builder taken before the first iteration.

### Reducing a captured local

The compiler can prove how often a user-defined iterator calls a callback.
Here the loop visits every element of an immutable list once, in order.

```temper
let each(values: List<Float64>, f: fn (Float64): Void): Void {
  for (var i = 0; i < values.length; i += 1) { f(values[i]); }
}

export let total(values: List<Float64>): Float64 {
  var sum = 0.0;
  each(values) { x =>
    do {
      let part = x / 2.0;
      sum += part;
    } orelse panic();
  }
  sum
}
```

The generated function passes the current sum to each step. An empty list
returns the seed. A failed step raises before the next element is read.

```elixir
def total(values) do
  Enum.reduce(values, 0.0, fn x, sum ->
    try do
      part = temper_float_op(:div, x, 2.0)
      temper_float_op(:add, sum, part)
    catch
      :temper_bubble -> raise("Temper panic")
    end
  end)
end
```

The proof checks the start, bound, index, increment and direct call.
The caller must return its sole captured accumulator after traversal.
The callback may bind intermediate values before its final assignment.
Extra writes, nested closures and shared heap effects prevent this rewrite.
A private iterator disappears only when no other call or reference needs it.
Unsupported escaping writes still produce a translation error.

### A map inside an immediate callback

The same lowering works through a generic function when its entire
body calls its only argument once and returns the result. The shared
[`functions-locals` fixture](../temper-funtests/cases/functions/locals/locals.temper.md)
contains this example, shown here without the logging code.

```temper
let nestBlock<T>(b: fn (): T): T { b() }

let mutableCaptureNested(x: Listed<Int>): Void {
  var sum = 0;
  let out = nestBlock { (): List<Int> =>
    x.map { (n: Int): Int => sum += n; sum }
  };
  // Read out and sum here.
}
```

The generated body starts with the same map as the direct version.

```elixir
sum = 0
{out, sum} = Enum.map_reduce(temper_items(state, x), sum, fn n, sum ->
  sum = temper_wrap((sum + n), 32)
  {sum, sum}
end)
```

The compiler checks the wrapper and the call site before determining
which functions are reachable. It requires a parameterless literal
returning a map on a local list with a literal mapper and the expected
result type. A private wrapper disappears if no references remain.
Skipping, repeating or conditionally invoking the callback prevents
this optimization. The usual capture checks then apply.

### Direct local recursion

The shared `functions-locals` example doubles each element of a list.
Its local function captures `x` and appends to a shared list builder.

```temper
let mapper(i: Int, out: ListBuilder<Int>): Void {
  if (i < x.length) {
    out.add(x[i] * 2);
    mapper(i + 1, out);
  }
}
```

When every use calls the function directly, the compiler can lift the
local into a private module function. Here is the generated helper.

```elixir
defp self_recursion_mapper(state, i, out, x) do
  text = length(x)
  if (i < text) do
    text_2 = temper_at(x, i)
    state = temper_list_insert(state, out, [temper_wrap((text_2 * 2), 32)], nil)
    self_recursion_mapper(state, temper_wrap((i + 1), 32), out, x)
  else
    {nil, state}
  end
end
```

The caller passes `x` explicitly. The tail call forwards the updated
builder state, and the base case returns it. A pure recursive helper
can omit `state` entirely. The proof covers a group of local functions
declared directly in a non-generic module function. Captures must be
stable local bindings or parameters. Direct and mutually recursive
calls forward omitted arguments as `nil` before the extra captured
values. Each invocation applies its own defaults. For example, the
recursive default regression passes `"explicit"` on the first call
and logs the captured path only on the two subsequent calls that omit
the argument. Nested closures, escaping references and bubbling calls
remain outside this lowering.

The nested mapper in the same fixture uses an exactly-once `Void`
wrapper. Its single statement is an `if` that appends to the builder
and calls the mapper again. The compiler can place this statement
directly in the mapper before checking recursion. It preserves the
callback boundary if the statement contains a declaration, assignment,
local return, loop, jump, yield, nested closure or block expression.
In particular, a callback-local `return` must never exit the caller.

### Mutual recursion and forward references

The compiler checks all uses of every function in the group before
lifting any of them. If one escapes as a value, the whole group stays
on the ordinary closure path. For direct calls, the compiler first
collects each function’s own free values. It then propagates each
required value back to callers until no function needs another argument.
This keeps a forward reference from adding unused parameters to a
callee. All private targets are declared before calls are rewritten.

The next example in `functions-locals` alternates between a bounds check
and an append. Both functions use the same builder. Only the putter
modifies it, so the updated state must reach the walker on every call.

```elixir
defp mutual_recursion_walker(state, i, out, x) do
  text = length(x)
  if (i < text) do
    mutual_recursion_putter(state, i, out, x)
  else
    {nil, state}
  end
end

defp mutual_recursion_putter(state, i, out, x) do
  text = temper_at(x, i)
  state = temper_list_insert(state, out, [temper_wrap((text * 2), 32)], nil)
  mutual_recursion_walker(state, temper_wrap((i + 1), 32), out, x)
end
```

## Recovering from invalid expressions

The frontend still reports diagnostics. If a type error retains an
executable value, Elixir evaluates it in place, as the interpreter does.
For example, a function declared to return a string can still return
the integer `3`. String assembly handles that value and spells a null
operand `null`. The [regression](tests/functional.rs) checks that an
effectful producer logs exactly once.

An unresolved expression with no value bubbles when reached. For a
statement such as `do { n = next; bubble(); } orelse console.log("${n}");`,
both the fallback and the following code see the updated local. This
lowering covers a leading sequence of declarations and assignments from
literals and locals. It stops before calls and other operations that
could fail. Arbitrary writes interleaved with failing calls and rendering
arbitrary objects after a type error remain outside this guarantee.

## Recovering inside a loop

In [the shared libraries program](../temper-be-testkit/programs/libraries.temper.md),
`sumParsed` reads the same strings twice. The indexed loop sums the
valid numbers. The second loop adds each valid number times ten.

```temper
for (var i = 0; i < xs.length; ++i) {
  let x = xs[i];
  let n = x.toInt32() orelse continue;
  total += n;
}
```

The compiler keeps the parse inside the handler. Its generated loop body
binds the result once, using `nil` for a failed parse. The failure path
increments the index before transferring control to the loop.

```elixir
held = (try do temper_parse_integer(x, 10, 2147483648) catch :temper_bubble -> nil end)
{i, n} = if is_nil(held) do
  i = temper_wrap((i + 1), 32)
  throw({:temper_continue, 0, {i, total}})
else
  n = held
  {i, n}
end
```

For `["1", "x", "2"]` the two loops contribute 3 and 30. Zero is
a valid parse. A stateful reader keeps writes performed before a bubble,
so counting attempts includes invalid inputs. The backend requires a
fresh null-initialized local, a single assignment independent of the old
value and an empty failure arm for this rewrite.

## Common subexpression elimination

The emitter can reuse a bound expression while
its inputs and the fields it reads stay unchanged. In the blocks example,
`let observer = slot.game;` followed by `slot.game.shift(1);` needs just one
`Slot.game` call. The generated `Game.shift` takes `observer` and the latest
state.

Field dependencies include reads and writes in callees. A write to `y`
preserves a read of `x`, but a write to `x` through any alias invalidates
reads of that field for every receiver. Each branch starts with the bindings
available after its condition. A binding survives the join only when every
path that continues preserves it. A returning arm cannot invalidate a later
read. Assignments invalidate the affected local and any result stored in it.
Loops, unknown calls and exception recovery still stop reuse. See the
[branch examples](examples/branches/branches.temper). Constructors and calls with
writes or untracked effects are never merged.

### Conditional values

A pure conditional stays on one line when the expression fits in 98
characters and both arms fit on one line. Longer expressions use
`do` and `else` blocks. A temporary shared only inside one branch
stays in that branch.

```temper
export let delta(skip: Boolean, value: Int): Int {
  let chosen = if (!skip) { (value + 1) * (value + 1) } else { 0 };
  chosen + 1
}
```

```elixir
def delta(skip, value) do
  chosen = if not skip do
    result = temper_wrap((value + 1), 32)
    temper_wrap((result * result), 32)
  else
    0
  end
  temper_wrap((chosen + 1), 32)
end
```

When a block becomes an operand inside a call or concatenation, the
emitter adds parentheses so the block stays attached to the conditional.
The [Unfetched formatter](examples/plug/src/unfetched.temper) uses nested
blocks to choose a hint before building its final message.

## Access error structs

Use `access_error` to represent a marker whose keys are unavailable.
The generated module has one atom field, a public `t/0` type, the three
Elixir `Access` callbacks and `get/3`. Each operation raises `ArgumentError`
with a message supplied by a Temper function. The updater never runs.

```json
[{"kind":"access_error","module":"Temper.Locked","field":"reason","function":"explain"}]
```

```temper
export let explain(op: String, key: String, reason: String, atom: Boolean): String {
  let label = if (atom) { ":${reason}" } else { reason };
  "Cannot ${op} ${key} while ${label}"
}
```

The function receives the operation name, inspected key, printed field
value and a Boolean indicating whether the original field value was an
atom. The compiler validates the field identifier and formatter signature.
No Plug dependency is required. Only [connection markers](examples/plug/README.md#unfetched-fields)
need the optional `connection_marker` setting.

## Plug interoperability

The [Plug example](examples/plug) runs generated Temper code in real
[generated Builder pipelines](examples/plug/README.md#compiling-pipelines) and compares it with Plug 1.18.1. It includes
[static file delivery](examples/plug/README.md#serving-static-files), HEAD handling, request IDs, trusted proxy rewrites, request logging, telemetry,
[error handling](examples/plug/README.md#handling-failed-requests) and
[exception wrapping](examples/plug/README.md#preserving-exceptions),
method overrides, request URLs, binary and iodata HTML escaping, header
tokens and lists, ordered header lookup and deletion, module and function
dispatch with halt logging, forwarded path scoping,
[route compilation, dispatch and nested forwarding](examples/plug/README.md#compiling-route-declarations),
before-send registration and execution, cookie fetching, updates and encoding,
session middleware and connection accessors, and ordinary, file and chunked delivery.
The compiler generates host-facing callback modules from an optional
[checked manifest](examples/plug/src/elixir.bindings.json).

## Coverage

- Exported functions become `def` and names use snake case. Calls and recursion work within the module.
  Immutable module-level scalar literals become zero-argument functions.
  Private variables confined to initialization become ordinary locals.
  A private `let` initialized by a constructor can also supply ordinary
  parameters to private functions. The compiler works backwards through
  direct calls, including recursion, and checks initialization order.
  A helper that escapes as a function value, is reachable from a public
  function or takes optional or generic parameters is outside this pass.
  The shared generics example produces `defp bump(state, key, tally)`.
  Both calls receive the same map builder. A failed lookup preserves
  preceding changes in the returned state.
- `Deque` uses an OTP `:queue` stored under a per-instance reference.
  Removing a stored null succeeds. Removing from an empty queue raises.
  `DenseBitVector` stores 32 bits per nonzero word and tracks its logical
  length. Reading beyond the end returns false. Setting a distant bit
  grows the vector, while clearing a missing bit leaves the length alone.
  Both collections use the existing state argument and support aliases.
- Local assignments, conditionals, early returns, `while` and `do … while`
  are supported. Loops become named private functions in the enclosing
  Elixir module. The first argument holds the changing bindings, including
  the heap when needed. Later arguments hold fixed inputs. For example,
  [`skip_loop(i, stop)`](examples/recovery/README.md#direct-jumps)
  advances `i` and passes `stop` unchanged. For an eligible pre-test, a
  guarded clause executes the body and a second clause returns the current
  bindings. Guards support direct integer comparisons, Boolean locals and
  combinations of these tests. Recovery flags defaulting to false use
  `running === true`. Post-tests, writes, callbacks and fallible operations
  stay in the function body because a failed guard selects the next clause.
  In a short-circuit conjunction, the compiler can guard the left bound
  alone. The [multipart reader](examples/plug/LOOPS.md#multipart-token)
  calls its byte callback only after that bound succeeds. An unchanged
  immutable list can pass its length once on entry. For a protected
  predicate, the compiler can guard against an earlier failure while
  keeping the next test and its writes inside the helper. This requires
  the nil check and the result to refer to the same recovery flag.
  The [Plug header scanner](examples/recovery/README.md#plug-header-whitespace)
  passes `byte_size(text)` at entry and compares the cursor to that fixed
  bound. The cursor still advances by Unicode code point. A loop that
  [replaces the text](examples/recovery/README.md#changing-string-bounds)
  checks the current string on every iteration.

  A single output that already
  matches the caller’s return value can be returned directly.
  The compiler checks helper names against source declarations and
  earlier helpers, including enclosing loops. It keeps anonymous recursion
  when the arguments cannot be named safely or a BEAM limit would be
  exceeded. Labelled jumps preserve the target loop’s state. A `do … while` with a
  `continue` targeting it uses a first-iteration flag. The condition runs
  after a normal iteration or a `continue`, and a `break` skips it.
  A pre-tested loop whose body always jumps or returns can compile
  to a single conditional. A discarded block expression
  containing just an assignment and a final Void literal becomes the
  assignment at the same position. An uninitialized declaration followed
  immediately by a write can use the right-hand side as its initializer
  when the binding is uncaptured and the expression never references it.
  Nested blocks keep loop outputs read later in the block or after it.
  Local integer postfix updates in eager operands save earlier reads and
  calls in source order. For example, in `pack(n, n++, n++, n)` starting
  at 2, the arguments are 2, 2, 3 and 4. The right side of `&&` or `||`
  updates locals and the shared state only when selected. In a repeated
  condition, each test performs its own updates. For example, starting
  at zero, `while (i++ < 2) {}` exits with `i == 3`. A `break` skips the
  next test. Postfix writes through a local object reference use the same
  ordering. If `p` and `q` name one counter starting at 2, the expression
  `p.count++ + q.count++` adds 2 and 3 and leaves the counter at 4.

  A value block can contain initialized locals, expression statements,
  local assignments and field writes through a local or computed receiver. The compiler
  keeps those operations inside the chosen arm. For example, the following
  call passes `1, 3, 2` when `flag` is true and `1, 5, 4` otherwise.

  ```temper
  var n = 1;
  pack(n, if (flag) { n = n + 1; n + 1 } else { n = 4; 5 }, n)
  ```

  ```elixir
  n = 1
  before = n
  {n, selected} = if flag do
    n = temper_wrap((n + 1), 32)
    selected = temper_wrap((n + 1), 32)
    {n, selected}
  else
    n = 4
    selected = 5
    {n, selected}
  end
  pack(before, selected, n)
  ```

  When the full expression assigns an existing local, each arm can write
  that local directly. The [Plug token scanner](examples/plug/src/token.temper)
  uses this form to advance past an escaped character while updating the
  accumulated text and slice start.

  A field assignment evaluates its receiver once before the value.
  In the [receiver regression](../tempest/tests/cli.rs), the call to
  `pick` appends a marker to the log and returns a mutable counter.

  ```temper
  pick(p, log).count = record(log, n++);
  ```

  The selected branch of the generated Elixir keeps the receiver while
  `record` updates the shared state.

  ```elixir
  {receiver, state} = pick(state, p, log)
  t = n
  n = temper_wrap((t + 1), 32)
  {record, state} = record(state, log, t)
  {nil, state} = Counter.count(state, receiver, record)
  ```

  If the right operand reassigns the receiver variable, the original
  object receives the write. Later reads use the new binding. A skipped
  branch does neither operation. The pass keeps temporaries inside the
  enclosing function and leaves recovery boundaries intact.

  Recovery preserves completed writes. In this example, starting at
  `n = 3` gives 64 for a divisor of 2 and 66 for a divisor of 0.

  ```temper
  var count = n;
  let value = do {
    count = count + 1;
    12 / divisor
  } orelse do {
    count = count + 2;
    count
  };
  value * 10 + count
  ```

  The compiler moves the first increment before the protected expression
  because it always runs and cannot bubble. For a non-null integer, float,
  string or boolean result, a fallback that needs statements can branch
  on `is_nil(attempt)`. A successful `false`, zero or empty string skips
  the fallback. The two paths return the value and any live bindings.
  A failed field assignment keeps earlier heap writes and skips the store
  whose right operand failed.

  A fallible assignment updates the local only on success. For example,
  the [Plug profile test](examples/plug/src/profile.test.temper) reads a
  name before checking the revision.

  ```temper
  let ok = do {
    name = readProfile(source).key;
    revision = profileRevision(source);
    true
  } orelse do {
    errors = errors + 1;
    false
  };
  ```

  A missing name skips the revision read. A malformed revision keeps
  the newly read name and the previous revision. Both failures increment
  `errors` once. The compiler places each subsequent read inside the
  preceding success branch, then joins the live bindings before running
  the shared fallback. A pure function can do this with ordinary Elixir
  variables and tuples.

  An `if` inside a protected block evaluates its condition once. If
  the condition fails, neither arm runs. If the selected arm fails,
  recovery sees earlier writes in that arm and skips the remaining
  statements in the protected block. Nested branches share the same
  fallback. When both arms are proven unable to fail, the generated
  Elixir returns just the live bindings without a completion flag.

  In the [session preference test](examples/plug/src/sessions.test.temper),
  a successful lookup can select a null override. A later failed lookup
  keeps that null. If the first lookup fails, the initial value survives.

  The [batch profile test](examples/plug/src/profile.test.temper) reads
  revisions until the first malformed input. The count and last accepted
  revision survive a failed read. If the predicate fails, the loop skips
  the body. If the body fails, it skips the next predicate, including
  the trailing test in a `do…while` loop.

  When an arm ends with another conditional, the inner arms can return
  the enclosing tuple directly. The [Plug header scanner](examples/recovery/README.md#plug-header-whitespace)
  returns `{i, i, leading, end_}` after a leading space and
  `{i, start, leading, end_}` after an interior space. The second slot
  always holds the next slice start. Assignment order inside an arm
  does not change the tuple order. A final assignment can fill a slot
  directly when its value is proven total. Captured cells and ordered
  map snapshots keep their ordinary bindings.

  [Compare the Temper and generated Elixir side by side](examples/recovery/README.md).
  A predicate can update local bindings, short-circuit later work or fail
  after a write. Labelled jumps carry the target loop's live bindings.
  In [direct jumps](examples/recovery/README.md#direct-jumps), a
  `break` returns the loop bindings and a `continue` tail-calls the loop.
  A jump that crosses a function boundary, such as the inner loop in
  [Plug revision batches](examples/recovery/README.md#plug-revision-batches),
  returns a tagged tuple. The target consumes it with `case`. Intervening
  loops forward more distant jumps unchanged. A successful inner loop
  returns `{:ok, bindings}`, keeping arbitrary user values distinct from
  control results. The compiler retains the exception path if it cannot
  trace every jump through statements and predicate preludes. Arithmetic
  failure recovery remains separate.
  A labelled `continue` runs a post-test once. A labelled `break` skips it.
  Neither selects an intervening `orelse` fallback.

  A fallible loop carries a nullable boolean with its live variables.
  A false test ends the loop normally. A failure sets the boolean to
  `nil` and selects the enclosing fallback. The compiler omits this
  binding for a loop whose test and body are both proven unable to fail.
  A successful `return`, `break` or `continue` still takes its usual path.
  If evaluating the return value fails, recovery runs instead.

  For nullable results, a successful `null` and a failure need different
  representations. When the fallback updates a binding, the compiler
  tags successful nullable, nominal and generic values inside the protected
  expression. For example, the generated code for a nullable string is

  ```elixir
  attempt = (try do {:ok, read(mode)} catch :temper_bubble -> nil end)
  ```

  Only the failure path runs the fallback. The success path extracts
  `elem(attempt, 1)`, which can itself be `nil`. The tuple stays local
  to the expression. It adds no public type or runtime module.

  The compiler keeps this distinction even when a generic function
  receives a nullable type argument. For an immutable map local with a
  simple key, `Map.fetch/2` already returns the success tuple. The
  [session test](examples/plug/src/sessions.test.temper) reads a stored
  preference after a private override and after removal. Its generic
  lookup uses this pattern.

  ```temper
  var present = true;
  let value = entries[key] orelse do {
    present = false;
    fallback
  };
  ```

  ```elixir
  attempt = case Map.fetch(entries, key) do
    :error -> nil
    hit -> hit
  end
  ```

  The success branch preserves `{:ok, nil}`. A computed key or receiver
  can fail before the lookup, so that evaluation stays inside recovery.

  Early returns of nullable locals and literals can share a lazy `cond`.
  When an `if` arm ends in a direct return and has no alternative work,
  the compiler can put the remaining statements on the miss path. A
  condition that binds state starts a new group there. The compiler
  limits this transformation to six guards per sequence to bound added
  nesting. Other early exits can still use `throw` and `catch`.
- The backend handles strings, interpolation, console logging, booleans,
  some nullable operations and basic numeric operations. String traversal
  uses UTF-8 byte offsets and moves by code point. Borrowed offsets inside
  a scalar align to its start. On host binaries, bytes outside valid
  UTF-8 sequences occupy one step each and survive slicing unchanged.
  Splitting on an empty delimiter returns code points. For other delimiters,
  a split followed by a filter whose sole expression is `!part.isEmpty`
  on its parameter uses `:binary.split/3` with `[:global, :trim_all]`.
  A split on a nonempty literal followed by a join that returns each
  part unchanged becomes one `:binary.replace/4` with `[:global]`. This
  preserves non-overlapping matches and evaluates the original string
  before the replacement. Shared splits keep their lists. Dynamic or
  empty delimiters keep the general join, as do callbacks with additional
  statements or a different return value.
  A presence check of the form
  `text.indexOf("literal") is StringIndex` uses `:binary.match/2` for a
  nonempty literal with no start argument. Tail disjunctions of such
  checks on the same local compile to one search with a pattern list.
  Different subjects or intervening work preserve short-circuit order.
  For a local or literal subject, a nonempty literal search at the
  default start followed by `as StringIndex orelse fallback` branches
  on `:binary.match/2`. Only the miss arm evaluates the fallback.
  Comparing `text.indexOf(needle)` directly to `String.begin` in either
  order uses `String.starts_with?/2`, including for empty or dynamic
  needles. Explicit offsets keep the general search.
  General searches return a byte offset or -1 for `StringIndex.none`.
  An equality such as `s.slice(s.step(s.end, -5), s.end) == "+json"`
  uses `String.ends_with?/2` when the indices all refer to the same
  local and the step matches the literal's Unicode scalar count.
  The corresponding prefix check, for example
  `s.slice(String.begin, s.step(String.begin, 2)) == "π🐙"`, uses
  `String.starts_with?/2` under the same conditions.
  Search starts inside a scalar advance to the next boundary. An empty
  needle beyond the end preserves the requested offset. Counts and steps
  use Unicode scalars. Code point constructors bubble on invalid scalars.
  Literal-only concatenations, including text split by escaped newlines,
  become a single quoted binary. The compiler escapes the combined text
  once for Elixir. Other concatenation chains use one sequence of `<>` operators for trailing literals and
  local reads. Shared prefixes and effectful operands keep their evaluation
  boundaries.
- Shared list, map and string builders sequence reads before later
  argument mutations. For example, `before = temper_list_size(state, xs)`
  saves the current length. A subsequent `xs.add(5)` emits
  `state = temper_list_insert(state, xs, [5], nil)`. Only operations
  producing a value alongside new state, such as removing an element,
  need both outputs locally. Threaded functions still return
  `{result, state}`, including `{nil, state}` for a final Void mutation.
- A `StringBuilder` has a tagged reference. Aliases, fields and function
  arguments share its entry in the explicit state map. Equality and type
  checks use the reference and tag alone. Each append prepends a binary
  to a reversed chunk list and updates the UTF-8 byte offset for `end`.
  `appendBetween` uses the same scalar boundaries as `String.slice`.
  Invalid code points bubble with the state after argument evaluation.
  `toString` flattens the current chunks into an immutable binary. Later
  writes and `clear` leave earlier snapshots intact.
  After copy propagation, a fresh builder followed only by up to 128
  appends of string literals or local strings and a final returned
  `toString()` becomes a binary expression. Empty and single-part builds
  return `""` and the part itself. The limit bounds compiler recursion.
  Early snapshots, intervening calls and shared handles keep explicit
  state. Those entries live as long as the threaded map.
- Nested decisions on required Boolean parameters compile to function
  clauses when the whole function consists of tests and direct returns.
  Each path must test distinct parameters. Negation changes which literal
  matches. A callback in a return expression runs only in the selected
  clause. Tests with side effects, optional arguments, receivers and
  stateful calls retain ordinary control flow.
- Immutable lists support length, indexing,
  and synchronous map and filter literals that need no mutable heap or
  writes to captured bindings. A filter with a private flag that drops
  just the first matching pair compiles to `List.keydelete/3` when the
  complete function body proves that no other code can observe the flag.
  A first-match replacement followed by an append on a miss becomes
  `List.keystore/4` only when both branches build the same pair from
  parameters, all other entries pass through and the builder is private.
  A tail branch testing an immutable list for emptiness can match
  `[]` and `[first | _]` directly when the other arm returns index zero
  of that same local, feeds it to a unary callback, or binds it as the
  first operation in the branch. Later statements can use that binding
  directly. Testing length for equality with one instead produces
  `[value]` and `_`, so duplicate entries take the fallback without
  invoking the callback. The same patterns work with a negated condition
  and reversed branches. Other indices and intervening work keep the
  original control flow.

  For standalone Boolean tests, `xs.length == 1` becomes
  `match?([_], xs)` and `xs.length >= 2` becomes `match?([_, _ | _], xs)`.
  Each inspects at most two cells. The compiler keeps a shared count when
  another operation needs it. These rules apply to immutable list locals.
  Mutable builders and computed receivers retain their original evaluation.

  A nullable `Pair<K, V>?` can narrow to `Pair<K, V>` when both type
  arguments already match. The type test checks for null. A local cast
  with `orelse` matches the tuple and evaluates the fallback on a miss.
  This does not infer the type of an arbitrary two-tuple.

  General `join` calls use `Enum.map_join/3`. The backend reverses the callback
  parameters for `reduce` and `reduceFrom` so that `Enum.reduce/2` and
  `Enum.reduce/3` pass the accumulator to the correct Temper parameter.
  A seeded fold forwarding both parameters directly to a local function
  can use `&fun/2` or `&fun(&2, &1)` according to their order.
  List slices clamp both endpoints. A private builder with one append-all
  and an immediate snapshot becomes native list concatenation when both
  lists are local. A singleton literal on the left uses a native prepend.
  A function that copies a local immutable list to a builder, calls
  `reverse()` once and immediately returns `toList()` compiles to
  `:lists.reverse/1`. The private builder never escapes, so the function
  needs no heap argument.
- Shared `ListBuilder<T>` values have reference identity. Each entry
  in the explicit state map holds its length and a reversed list. Appends
  and `removeLast` work at the head. Indexed operations, slices, copies
  and snapshots can take linear time. Insertion and replacement check
  bounds, `splice` clamps both endpoints and returns the removed elements,
  and self-insertion snapshots its input before updating the builder.
  A `Listed<T>` parameter can hold a list or a builder, so reading it
  takes the current state. Calls on known immutable lists stay pure.
  A direct callback literal can also read a `Listed<T>` without state
  when every use of the callback invokes it with an immutable list.
  Collection callbacks operate on snapshots. An inline `map` that reads
  or writes shared state uses `Enum.map_reduce/3`. Each iteration passes
  its updated state to the next, even on a local return. Other collection
  callbacks still need a body free of shared state. For local rebindings, see
  [mapping with a captured accumulator](#mapping-with-a-captured-accumulator).
  Other captured writes remain unsupported. Function values work as callbacks,
  with argument order reversed for Elixir folds.
- `sorted` returns a stable snapshot. `ListBuilder.sort` publishes the
  result to aliases after all comparisons succeed. The generated helper
  merges adjacent runs with `:lists.merge/3` from left to right in each
  pass. It calls the comparator with the right item first and keeps the
  left item on ties. Calling order is observable through logging and
  failures. Comparators requiring mutable captures remain unsupported.
- Immutable maps support construction, length, membership, lookup and
  lookup with a default. A missing key bubbles on indexed access. A
  present null value stays null even with a default. A private builder
  with one insertion and an immediate snapshot becomes `Map.put/3`.
  A branch returning the same map on a hit and inserting the same key
  on a miss becomes `Map.put_new/3` when the insertion is proven.
  Guarded removal becomes `Map.delete/2` when the same map and key
  are checked before removal. A fold inserting each pair unchanged
  becomes `Enum.into/2` for a list or `Map.merge/2` for the entries
  of another map. Only the latter fold can bypass `toList()` since
  each update key occurs once and the order is unobservable.
- `keys`, `values`, `toList`, `toListWith` and `forEach` preserve insertion
  order on a fresh `Map` or a stable local initialized by its constructor.
  For example, inserting `z=1, a=2, z=3` visits `z=3` then `a=2`. A local
  that needs traversal keeps a list of first-seen keys alongside its
  native map. The constructor input runs once. Module constants built from
  literal pairs with integer or string keys and scalar values compile to
  native map literals. Lookups and ordinary `Map` returns use native maps.
  Private traversal functions can take keys alongside the map when their
  callers supply known order directly. Public `Map` parameters, captured
  functions and reassigned maps lack that guarantee. The compiler rejects
  ordered traversal in these cases. Map identity checks remain unsupported.
- A shared `MapBuilder` is a handle into the explicit state. Its entry
  holds keys in reverse insertion order and a native map. New keys prepend
  to the key list. Replacing a value keeps its position. Removal scans the
  list and bubbles on a missing key. Removing a present null returns null.
  Aliases observe writes and clears. Snapshots and builder copies retain
  their previous contents. A `Mapped` view can carry either a builder
  handle or an ordered immutable snapshot.
- Inline `forEach` and `toListWith` callbacks can use shared state. A
  traversal snapshots the keys and values once at entry. Each callback
  receives the original entry, while explicit lookups see earlier writes.
  The compiler uses `Enum.reduce` for a stateful visitor and
  `Enum.map_reduce` for a stateful transform. Rebinding a captured local
  still requires a separate lowering.
- Named functions without mutable heap parameters or bubbles can be
  captured at full arity, including optional arguments. Indirect calls use Elixir function
  invocation. Tail chains testing local callbacks on local values or
  literals and returning simple values can use lazy `cond` clauses.
  When a function compares two string parameters to literals and
  calls a zero-argument callback only if both match, the compiler can
  emit two function heads. The other clause must return a fourth
  parameter directly. Extra statements prevent this specialization.
  A sequence of early returns can share a `cond` with a final branch
  when tests require no lifted bindings or threaded state. Each arm can
  return a local, a scalar literal or a call to a local callback that
  needs no extra bindings and cannot bubble. Only the selected arm runs.
  Nested branches can use the same form for Boolean locals combined
  with `&&` and `||`. For example, the [response cookie policy](examples/plug/src/cookies.temper)
  checks for a conflict before allowing either codec to run.

  ```elixir
  def cookie_wire(sign, encrypt, binary, plain, signed, encrypted, invalid) do
    cond do
      (sign and encrypt) -> invalid.(":encrypt automatically implies :sign. Please pass only one or the other")
      sign -> signed.()
      encrypt -> encrypted.()
      binary -> plain.()
      true -> invalid.("cookie value must be a binary unless the cookie is signed/encrypted")
    end
  end
  ```

  Indirect calls prevent common subexpression elimination of enclosing calls.
  Function literals with stable captures become native closures.
  [Direct local recursion](#direct-local-recursion) can use private
  functions with explicit capture parameters. [Stored list handlers](#stored-list-handlers)
  can update shared builders. [Counter closures](#counter-closures) can share
  writes to scalar locals. Other escaping closures that require a
  mutable heap, share reassigned bindings or reference a recursive local
  before initialization are rejected.
- Block expressions support local declarations and expression statements.
  Lazy branches and `orelse` keep effects in the selected arm. A list fold
  with an immediate break before its update can use `Enum.reduce_while/3`
  when the compiler proves the index and length are unobservable.
  Single-accumulator traversals can become nested `Enum.reduce/3` calls
  when each step is a total expression. A discarded filter with just
  that write and a literal predicate can use the same reduction.
  Returning the first matching item with a cheap, effect-free fallback
  can use `Enum.find/3`. A callback fallback remains lazy. A loop that
  returns true on a pure primitive condition and falls back to false
  uses `Enum.any?/2` to stop at the first match. This includes
  `text.indexOf(prefix) == String.begin` in either operand order when
  text and prefix are local reads or literals. Explicit search offsets
  and callbacks keep their evaluation order.
  Comparisons such as `items.length == 0` and `1 <= items.length` become
  `items === []` and `items !== []` for local immutable lists when the
  length is unshared. This avoids scanning the entire list before the first
  item can match. See the [Plug prefix benchmark](examples/plug/README.md#prefix-benchmark).
  Direct stop and step callbacks can instead use tail-recursive clauses.
  The Plug binding specializes these clauses only after matching the
  complete traversal and both callback argument lists.
  A `while` loop that tests a private accumulator with one callback and
  updates it with another can compile to a named tail call. Both calls
  must use the latest value. An extra step, early exit or reference to
  the original input keeps the general loop translation.
- Integer arithmetic wraps to signed 32 or 64 bits. Division and remainder
  by zero signal a Temper bubble that `orelse` can catch. Nonzero literal
  divisors compile to direct `div/2` and `rem/2` calls. Division by
  `-1` still wraps because negating the minimum signed integer overflows.
  Within a comparison branch, the backend can omit the wrap for an
  integer literal offset when the bound and width prove the result fits.
  For example, the positive retry counter in the generated ETS store
  decrements with `remaining - 1`. The proof uses declaration identity
  and excludes reassigned locals. Dynamic offsets retain the wrap.
  Bitwise shifts mask the distance to the operand width. Three-way comparison supports
  integers, strings, booleans and floats, including signed zero.
- [Float64 lowering](src/floats.rs) keeps finite values as BEAM floats.
  Native callers may also see `:temper_negative_infinity`, `:temper_infinity`
  and `:temper_nan`. These atoms represent values the BEAM cannot store
  as floats. Temper orders negative zero before positive zero and treats
  NaN as equal to itself and greater than infinity. Use generated Temper
  comparisons for this order. Arithmetic overflow produces a signed infinity.
  Division and remainder by either zero bubble.
  [String parsing](src/parse_float.ex) trims whitespace and accepts JSON
  numbers, `NaN`, `Infinity` and `-Infinity`. Invalid text bubbles. Checked
  Int64 conversions use the safe integer range up to 2⁵³ − 1 in magnitude.
  Unsafe float-to-integer conversions truncate and saturate, mapping NaN to zero.
  [Near](src/float_near.ex) defaults to relative tolerance 1e−9 and absolute
  tolerance zero. Rounding breaks ties toward even. Transcendental functions
  use OTP math with compensated calculations for `expm1` and `log1p`.
  Shared tests check tolerance, without guaranteeing bit-identical libm
  results on different platforms.
  The formatter uses plain notation for exponents
  from −3 through 6 and keeps up to 16 fractional digits. It corrects
  shortest-decimal midpoint rounding to match the Rust interpreter.
- Parsing signed 32-bit and 64-bit integers checks radix, whitespace and
  bounds, and bubbles on invalid input. Integer formatting uses lowercase
  digits and bubbles for bases outside 2 through 36. String casts test binary values.
- A required `@connected` declaration without a host implementation fails
  translation. An explicitly selected Temper fallback can still run.
- Classes support primary and explicit constructors with simple field-setting branches, default
  arguments, instance and static methods, fields, getters and setters.
  Empty marker interfaces support message variants with `is` and `as`
  checks against [local classes, including generic classes](#generic-class-checks).
- Interfaces support inheritance, generic dispatch, default methods and
  public field implementations of properties. See the protocol example below.
- Static-only interfaces generate ordinary modules. Interfaces that mix
  static and instance members, optional interface arguments, nonconstant
  static initializers, stateful calls through intermediate dependencies,
  imported mutable classes and runtime-initialized module storage, most core and
  standard library APIs, external async I/O and host iteration over generators
  remain open. Unsupported reachable nodes produce translation errors. Check the source location when available.

## Private module state

Each invocation of `temper_main/0` owns its state map. Private module
variables initialized with scalar literals can live in that map when
the compiler can trace every use back to initialization. For example,

```temper
var ticks = 0;
let tick(): Int { ticks += 1; ticks }
console.log("${ticks + tick()} ${tick() + ticks}");
```

The generated helper returns the new count and the updated map.

```elixir
defp tick(state) do
  ticks_2 = state.ticks
  state = %{state | ticks: temper_wrap((ticks_2 + 1), 32)}
  {state.ticks, state}
end
```

The first expression reads zero before the call increments the count.
The second calls `tick` first, then reads two. Both targets print `1 4`.
A caught failure keeps earlier writes. Each new run starts from zero.

Private helpers can read or update a slot through a default argument.
For `let g(x: Int = f()): Int { x }`, where `f` increments a private
counter, the compiler emits the following function.

```elixir
defp g(state, x) do
  if is_nil(x) do
    f(state)
  else
    {x, state}
  end
end
```

An omitted argument and a computed null each call `f` once. An explicit
integer preserves the state after evaluating the argument.

The compiler checks callers transitively, including recursive calls.
Calls before initialization and escaping functions prevent this lowering. A module variable used only in the initializer
can still become an ordinary local.

Immutable module lists of scalar literals can become zero-argument
functions such as `defp extras(), do: [1, 2]`. This requires no state
argument. Computed elements could repeat effects on each read and are
excluded from this optimization.

## Public module state

For a root module with an exported scalar variable or an exported
function using one of the module's scalar variables, `temper_main/0`
returns the state after initialization. Call it once per independent run.
Public readers take the snapshot directly. Functions that need state
accept it first and return `{result, next_state}`. A void result is `nil`.

The [shared module-state example](../temper-be-testkit/programs/module-state.temper.md)
prints two reports during initialization and starts the caller at 13.
The following Elixir calls continue from that point.

```elixir
alias Temper.ModuleState
initial = ModuleState.temper_main()
13 = ModuleState.total(initial)
{"hi 3 of 3 16", next} = ModuleState.report(initial)
{nil, ticked} = ModuleState.tick(next)
1 = ModuleState.ticks(ticked)
0 = ModuleState.ticks(next)
13 = ModuleState.total(initial)
```

Treat the map as opaque. It also carries private values. Two tasks given
the same snapshot evolve independently. For a single history, pass each
returned snapshot into the next call. The [order client](examples/plug/order_client/responses.temper)
uses this convention for two separate response histories. Module variables
must start with scalar literals. See [imported snapshots](#imported-snapshots) for calls across directory modules.

## Static properties

A scalar static property becomes a zero-argument function on the class
module. Private properties use `defp`. Static properties never add keys
to each instance. For example, this constant describes a local endpoint.

```temper
export class Endpoint(public host: String, public port: Int) {
  public static local = new Endpoint("localhost", 4000);
  public static defaultPort = Endpoint.local.port;
}
```

The compiler emits this nested Elixir module.

```elixir
defmodule Endpoint do
  defstruct [:host, :port]

  def new(host, port) do
    %__MODULE__{host: host, port: port}
  end

  def local(), do: %__MODULE__{host: "localhost", port: 4000}

  def default_port(), do: 4000
end
```

The compiler checks that the constructor copies its parameters directly
into fields, all arguments are scalar literals and no code can observe
instance identity. A field projection can reuse the literal only from an
earlier initializer in the same class. Mutable objects, calls with potential
side effects and observable identities require shared initialization semantics
and still produce a translation diagnostic.

A private static factory in the same class can also produce a constant.
The compiler substitutes scalar literal arguments by parameter identity
when the factory body consists of a single constructor return. For example,
the shared `libraries` program declares these members inside `Casing`.

```temper
private static named(name: String): Casing { new Casing(name) }
public static last = Casing.named("last");
```

The resulting accessor contains the literal struct.

```elixir
def last(), do: %__MODULE__{name: "last"}
```

The compiler drops the private factory and constructor when no runtime
code needs them. A call or function reference in a live method keeps
the corresponding definition.

## Conditional construction

An immutable constructor can set defaults and then replace fields in an
`if`. The compiler groups assignments to distinct fields when each value
is a scalar literal or local read. A later assignment that observes the
selected branch reads the updated struct.

```temper
export class Carry {
  public carrying: Boolean;
  public state: Int;
  public constructor(start: Int) {
    this.carrying = false;
    this.state = 0;
    if (start != 0) {
      this.carrying = true;
      this.state = start;
    }
  }
}
```

The generated constructor returns the selected struct directly.

```elixir
def new(start) do
  carry = %__MODULE__{carrying: false, state: 0}
  if (not (start === 0)) do
    %{carry | carrying: true, state: start}
  else
    carry
  end
end
```

An interface containing only static members needs no dispatch receiver.
Its functions use an ordinary module, including private local calls. If a
function changes a mutable argument, it receives the state map first and
returns the updated state alongside its result.

## Functional interfaces

A required, non-bubbling `@fun` signature maps to a native BEAM function.
The compiler uses the same value for a function and its functional
interface. Converting in either direction adds no allocation. For example,
the regression fixture passes a static method through a generic callback
and stores the result on a struct.

```temper
export @fun interface Transform<T>(input: T): T;
export let twice<T>(op: Transform<T>): Transform<T> {
  fn (x: T): T { op(op(x)) }
}
export let pipeline(): Pipeline { new Pipeline(twice<Int>(Scaler.triple)) }
```

The generated functions are

```elixir
def twice(op) do
  fn x ->
    op.(op.(x))
  end
end

def pipeline() do
  Pipeline.new(twice(&Scaler.triple/1))
end
```

Use `op(x)` to invoke a callback. Explicit `op.apply(x)`, classes extending
functional interfaces and arbitrary stateful function conversions remain
unsupported. A generated ExUnit test resolves a class returned
from a library factory by its declaration, even when the test never names
the class directly.

### Synchronous generators

The [functions program](../temper-be-testkit/programs/functions.temper.md)
stores two closures during each loop iteration, one before a yield and
one after it. All six run later and print `0 1 10 11 20 21`. Calling
`nextSafe()` again after exhaustion produces no further output.

Tempest's shared coroutine pass splits the body at suspension points.
A factory allocates a step closure and initial values for its local
variables. The generated Elixir passes the caller's current map to every
step. Existing entries win, so aliases resume the same instance and
changes made by the caller between steps are visible.

```elixir
defp temper_next_safe(state, {step, initial} = generator) do
  step.(generator, Elixir.Map.merge(initial, state))
end
```

A yielded value becomes `{:value, value}` and exhaustion becomes `:done`.
The synchronous [async-turns examples](../temper-be-testkit/programs/async-turns.temper.md)
exercise a callback, infinite Fibonacci sequence and finite Collatz
sequence. Taking five Fibonacci numbers and then three more yields
`5 8 13` on the second read. The generator uses no process or mailbox.
The caller must retain the updated state map. Entries for discarded
generators can outlive the generator in that map. Native `Enumerable`
interop remains open.

### Promise scheduling

Temper `async` blocks in a module share an explicit state map. At the end
of top-level execution, the runner drains ready turns. Awaiting an already
settled promise continues the same turn. Awaiting a pending promise
suspends the generator until completion. The first completion or break
wins and queues all waiters in registration order. A broken promise
enters the caller's `orelse` with the latest state.

The [ordering test](tests/functional.rs) starts two waiters on an open
gate and a third on an already completed promise. The third prints its
value before the opener runs. The opener prints after calling `complete`
and before either gate waiter resumes. The shared `async-turns` case also
checks that four increments of 10,000 reach 40,000 without interleaving.

Elixir callers can drive a generated module's ready queue explicitly.
For example, the exported `later` function doubles its input.

```elixir
alias Temper.AsyncTurns
{promise, state} = AsyncTurns.later(%{}, 21)
{{:ok, 42}, state} = AsyncTurns.temper_poll(state, promise)
```

Polling drains all ready work and returns the updated state with
`{:ok, value}`, `:broken` or `:pending`. Keep the returned state for
subsequent calls. Polling can block while a queued HTTP request runs. Long-lived state
retains promise entries. Cross-module scheduling and delivery of actor
replies through promises remain unverified.

### HTTP requests with std/net

The [Temper client](examples/plug/net_client.temper) uses a single mutable
request builder to send a GET and a form POST. Each send snapshots the
current request. Calling `post` through an alias changes subsequent sends.
The interpreter and generated Elixir both wait for a response when the
queued request runs. The host can call `temper_poll` to run those turns.

A response with status 404 resolves normally. A malformed URL or failed
connection breaks the promise. The response exposes status, optional
content type and a reusable body promise. A body containing invalid UTF-8
returns null. The [Cowboy test](examples/plug/net_client.exs) exercises
these cases against a Plug form parser.

Projects that send HTTP requests use OTP's `:inets` and `:ssl`. Standalone
scripts start those applications on demand. Each HTTP/1.1 request opens
a passive TCP or verified TLS socket and closes it after the response.
OTP parses the status and headers before the client reads the body.
Connection setup has a five-second timeout, sends have a thirty-second
timeout and response reads share a thirty-second deadline per hop.
There is no connection pool. The loopback tests cover HTTP and HTTPS,
including rejection of an untrusted issuer and an incorrect hostname.
Public HTTPS and parity on timeout remain unverified.

The interpreter's body limit is exclusive. At 10 MiB or more, the
response still exposes the status and content type, but the body promise
resolves to null. Incomplete fixed-length and chunked reads behave the
same way. Losing the connection before the headers arrive breaks the
response promise. The [body comparison](tests/net_bodies.py) checks both
clients, repeated reads and a subsequent successful request.

The client follows at most ten redirects. A missing location breaks the
promise. A POST receiving 307 or 308 breaks the promise to avoid replaying
the body, as observed in the interpreter. For 301, 302 and 303 the client
issues a fresh GET without the original body or its content type. The
[redirect traces](examples/plug/README.md#generated-http-client) check
these follow-ups against both clients. Responses with status 204 or 304
return empty text, distinct from null for an invalid UTF-8 body.

### Counter closures

In the [functions program](../temper-be-testkit/programs/functions.temper.md),
a counter starts at 10. Discarding the first result still advances it.
The second call returns 12. A fresh counter starts at 0 and returns 1,
then the original returns 13.

```temper
@fun interface Counter(): Int;
let makeCounter(start: Int): Counter {
  var count = start;
  fn (): Int { count += 1; count }
}
```

The generated function returns a closure and the updated state. Every
call to the factory allocates a fresh key. Copies of the closure retain
that key and look up its current value at invocation.

```elixir
defp make_counter(state, start) do
  count = make_ref()
  state = Map.put(state, count, start)
  {fn state ->
    result = Map.fetch!(state, count)
    state = %{state | count => temper_wrap((result + 1), 32)}
    {Map.fetch!(state, count), state}
  end, state}
end
```

This lowering covers initialized Boolean, Int32, Int64, Float64 and
String locals in a single module. A private `@fun` interface gives
its literals and calls a common state argument. A plain function
reference or a conversion across that boundary prevents the change.
Independent interfaces keep their original arity. Each key lives as long
as its entry in the explicit state map. Long-running loops that discard
many such closures can still accumulate entries.

A stateful `join` evaluates its separator once, even for an empty list.
It passes the state from one conversion to the next with
`Enum.map_reduce/3` and joins the resulting strings. Pure conversions
still use `Enum.map_join/3`.

### Mutable objects in private callbacks

A [response callback test](tests/functional.rs) passes the same function
to two sends. It captures a mutable audit object. Another local observes
the counter through an alias.

```temper
let callback: fn (): Int = fn (): Int { audit.mark() };
let status = send(first, callback) orelse 502;
console.log("reply ${status}: ${observer.count}");
let next = send(204, callback) orelse 502;
```

The closure captures the object handle. Each invocation receives the
current state. Here is the generated binding and first recovery block.

```elixir
callback = fn state ->
  Audit.mark(state, audit)
end
{status, state} = try do
  send(state, first, callback)
catch
  {:temper_bubble, state} ->
    {502, state}
end
```

The private function calls `{n, state} = mark.(state)`. A 503 bubbles
after the first increment. Recovery reports `reply 502: 1` and the next
send reports `reply 204: 2`. Starting again with 201 produces counts
one and two independently.

This works when the compiler sees every call to the private function,
every argument for that parameter is a known literal or stable binding,
and the parameter is only invoked directly. A bound callback can be
passed repeatedly to the same parameter. Pure literals passed to that
parameter use the same calling convention. Host callbacks such as Plug's
before-send hook keep their native arity.

### Captured state through an exported callback parameter

The [order producer test](examples/plug/order_client/exports.test.temper)
records which parts of a file were requested. The producer captures a
builder and the caller checks its contents after each export.

```temper
let pulls = [99].toListBuilder();
let produce(index: Int): Int {
  pulls.add(index);
  index
}
```

The public function accepts an ordinary producer of arity one. When the
compiler can trace an inline or named producer through every call, it emits
private helpers in the caller's module. Here the helpers live entirely
in the generated ExUnit module. The producer captures the builder handle
and receives the current state on every invocation.

```elixir
produce = fn index, state ->
  state = temper_list_insert(state, pulls, [index], nil)
  {index, state}
end
```

The generated recursive branch passes the updated state forward.

```elixir
{result, state} = produce.(index, state)
next = write.(current, result)
temper_callback_3_write_next(state, next, temper_wrap((index + 1), 32), count, produce, failed, write)
```

Each call can supply a different set of stateful callbacks. The compiler
tracks their parameter positions through forwarding and recursion. An
inline producer has one call site. For a named producer, every use must
pass it to the same parameter. A retry can reuse the producer even if
another callback changes from stateful to plain.

The [request ID test](examples/plug/src/middleware.test.temper) records
`size log assign put` in one string. Its four callbacks share a mutable
local. The generated test helper forwards the size callback to a private
selector and carries each update to the next operation.

```elixir
defp temper_callback_3_5_6_7_trace_request(state, conn, values, assignment, byte_length, generate, log, assign, put) do
  {id, state} = temper_callback_1_request_id(state, values, byte_length, generate)
  {_, state} = log.(id, state)
  {updated, state} = if is_nil(assignment) do
    {conn, state}
  else
    assign.(conn, assignment, id, state)
  end
  put.(updated, id, state)
end
```

The [public function](examples/plug/README.md#request-ids) keeps native
callback arities. The compiler can also specialize functions reading an
immutable list’s length or elements and calling ordinary stateless public
functions. It declines this specialization for escaping callbacks and
unproved calls. The compiler checks callback uses inside live default
expressions along with the rest of the body. Named scalar captures
must be initialized and used only by callbacks with a closed calling
convention. Existing private callback handling still applies independently.

### Supplying an optional callback

An [ETS record lookup](examples/plug/src/ets.temper) can skip the timestamp
update when the caller only needs to read the data.

```temper
let skipTouch(): Void {}

export let loadRecord<T>(record: T?, missing: T, touch: fn (): Void = skipTouch): T {
  if (record == null) {
    missing
  } else {
    touch();
    record
  }
}
```

Elixir callers can use either arity. The Plug adapter supplies a callback
that updates ETS, while a two-argument call uses the default.

```elixir
def load_record(record, missing, touch \\ nil) do
  touch = (case touch do nil -> &skip_touch/0; temper_result -> temper_result end)
  if is_nil(record) do
    missing
  else
    touch.()
    record
  end
end
```

The [generated ExUnit case](examples/plug/src/ets.test.temper) supplies
a callback that increments a captured counter. Its private helper receives
a known function. The compiler binds it directly to the resolved parameter
and omits the unreachable default, even when another function forwards it.

```elixir
defp temper_callback_2_load_record(state, record, missing, touch) do
  if is_nil(record) do
    {missing, state}
  else
    {_, state} = touch.(state)
    {record, state}
  end
end
```

If another default copies this callback into a parameter that expects
a plain function, the compiler rejects the specialization. A trailing block can skip
optional arguments on direct calls, methods, constructors and function
values. The frontend uses the instantiated signature to decide which
positions may be omitted. Explicit type arguments take no runtime slot.

In the [callback regression](tests/trailing_callbacks.temper), the constructor
defaults the base to 100 and stores a function that adds 10. The method
defaults `a` and `b` to 1 and 2 before doubling the sum, then adds 3.
The final result is 127.

```temper
let route = new Route(fn (n: Int): Int { n + 10 });
assert(route.deliver(4, fn (n: Int): Int { n * 2 }) == 127);
```

The generated ExUnit calls keep the callback in its declared slot.
Here `result_4` and `result_5` are the two functions above.

```elixir
route = Route.new(nil, result_4)
actual3 = Route.deliver(route, 4, nil, nil, result_5, nil)
```

### Recovering from a failed callback

The [response hooks fixture](tests/response_hooks.temper) passes three
callbacks to an exported function. Each records a letter on the same object.
The validator can bubble after recording its visit.

```temper
export let deliver(
    first: fn (Int): Int,
    validate: fn (Int): Int throws Bubble,
    last: fn (Int): Int,
    status: Int = 200,
): Int throws Bubble {
    let prepared = first(status);
    let checked = validate(prepared);
    last(checked)
}
```

Elixir callers get `deliver/3` and `deliver/4`. Only the private copy for
three stateful callbacks passes the updated state to each hook.

```elixir
def deliver(first, validate, last, status \\ nil) do
  status = (case status do nil -> 200; temper_result -> temper_result end)
  prepared = first.(status)
  checked = validate.(prepared)
  last.(checked)
end

defp temper_callback_0_1_2_deliver(state, first, validate, last, status) do
  {status, state} = if is_nil(status) do
    {200, state}
  else
    {status, state}
  end
  {prepared, state} = first.(status, state)
  {checked, state} = validate.(prepared, state)
  last.(checked, state)
end
```

At 499 the first hook increments the status to 500. The validator fails
and the caller observes `failed 502: PV`. Retrying at 200 produces
`retry 203: PVPVF`. The final hook ran only on the successful attempt.

A callback without mutable state keeps its native arity. If it throws
`:temper_bubble`, a caller with mutable state preserves its latest
writes for recovery. A plain validator rejecting 403 after the first
hook therefore gives `denied 401: PVPVFP`. The fixture also uses a
callback as a default expression. Only the omitted argument records `D`.
Other Elixir throws propagate. The fixture also
exports `apply/2` and `apply/3` through a default parameter. The module
excludes those arities from the Kernel import to keep local calls unambiguous.

### Stored list handlers

In the [local functions fixture](../temper-funtests/cases/functions/locals/locals.temper.md),
three callbacks capture the same list builder. Each takes a separate
copy of the loop index.

```temper
let i = i;
hub.onAction { item =>
  items.add(item + i);
}
```

The generated closure captures a builder handle and a stable index.
The last argument supplies the current state when the handler runs.

```elixir
i2 = i
handler = fn item, state ->
  {nil, temper_list_insert(state, items, [temper_wrap((item + i2), 32)], nil)}
end
{_, state} = Hub.on_action(state, hub, handler)
```

The dispatch loop passes each handler’s updated state to the next one.

```elixir
handler = :lists.nth(i + 1, temper_items(state, hub.handlers))
{_, state} = handler.(item, state)
```

Dispatching `1` produces `[1, 2, 3]`. Dispatching `10` on the same hub
leaves `[1, 2, 3, 10, 11, 12]`. A separate regression also adds an item
after registration and checks that the first handler sees it.
Without `let i = i;`, all three handlers read the same loop variable.
It holds `3` at dispatch, so the two rounds leave
`[4, 4, 4, 13, 13, 13]` on both the interpreter and Elixir.

This convention applies to a fresh private list builder held in a stable
field of an unexported class without supertypes. A single registration
method appends its sole private functional-interface parameter. Every
registration must supply a literal, and every indexed read must immediately
invoke the callback with a non-bubbling `Void` result. Length checks are
allowed. If any handler needs list state, every handler in that list uses
the extra argument. Pure lists keep the original arity. The compiler
rejects stateful registrations if it cannot check the entire path.

## Interface dispatch

A Temper method such as `public applyTo(delta: Int): Int;` on an interface
`Step` dispatches on the first argument in Elixir. The compiler follows the
effects of each local implementation. If every implementation is pure,
the signature is simply `apply_to(receiver, arg1)`. Here a mutable counter
and an immutable offset implement the same interface. The generated code
keeps the state convention consistent for callers.

```elixir
defprotocol Step do
  def apply_to(receiver, state, arg1)
end

defimpl Step, for: Counter do
  def apply_to(receiver, state, arg1), do: Counter.apply_to(state, receiver, arg1)
end

defimpl Step, for: Offset do
  def apply_to(receiver, state, arg1), do: {Offset.apply_to(receiver, arg1), state}
end
```

Inherited methods dispatch through their declaring interface. A class
that reaches the same interface through both sides of a diamond gets one
implementation. A comparison through any ancestor preserves the concrete
object identity when Temper requires it.

The compiler selects a concrete class member first, then searches the
interfaces breadth-first in declaration order, just like the interpreter.
It emits each default body once in a nested module such as `Tick.Defaults`.
Calls on the receiver inside that body still dispatch through the protocol.
For example, the following generated method uses the class override of
`next` when available and writes the result through the interface setter.

```elixir
def step(state, tick) do
  {next, state} = Tick.next(tick, state)
  {_, state} = Tick.value(tick, state, next)
  Tick.value(tick, state)
end
```

An interface getter can read a public immutable field directly. Calls through
a setter invalidate cached reads of the affected mutable field, including
through aliases. This analysis assumes one translated library. Adding a
stateful implementation can change the generated protocol arity.

### Runtime interface checks

For a local interface with dispatch methods, Elixir already knows which
values implement it. A nullable input needs a null check as well.

```temper
export interface Formatter { public format(key: String): String; }
export let accepts(value: AnyValue?): Boolean { value is Formatter }
```

```elixir
def accepts(value) do
  ((not is_nil(value)) and (not is_nil(Formatter.impl_for(value))))
end
```

A cast returns the original receiver on success and bubbles on a miss.
A computed receiver is evaluated once, including when an `orelse` handles
the failure. The shared `casts-as-expr` fixture checks both interface and
concrete class casts. Its exported `AnyValue` constants also exercise
widening a scalar literal without repeating a computed initializer.

This lookup requires a generated protocol. Marker interfaces, purely
static interfaces and functional interfaces have no such lookup.

When a test defines an implementation of a library protocol, the generated
Mix project disables protocol consolidation in the test environment so
ExUnit can load it. Production builds keep Mix defaults. A separate consuming
project that defines its own implementations in test scripts needs to
configure consolidation in its own Mix project.

## Isolated state on the BEAM

[Draft RFC 665](https://github.com/temperlang/rfcs/tree/main/rfcs/665-actors)
proposes isolated actor instances with typed mailboxes.
[The Temper source](examples/counter/src/counter.temper) defines a sealed
`Message` interface, the immutable `Add` and `Read` messages, and the
`CounterState.handle` transition. The compiler generates the classes and
uses the concrete struct type for the message check.

The experimental backend convention is an empty local interface named
`ElixirActor`. A class that implements it must expose a public, non-bubbling
`handle(message: Message): State` method returning its own type. State and
message variants must be immutable, identity-free, non-generic structs with
only Int, Int64, Boolean or String fields, including nullable forms. The adapter enumerates local classes
implementing the message interface. Only a sealed interface enables
the function clause optimization in the transition itself.

```elixir
alias Temper.Counter.{Add, CounterState}
alias CounterState.Actor

actor = Actor.start(CounterState.new(0))
%CounterState{total: 3} = Actor.await(Actor.request(actor, Add.new(3)))
:closed = Actor.await(Actor.close(actor))
```

`Actor.start/1` starts an anonymous actor. The caller sends requests with
`GenServer.cast/2` in order. Each request returns a monitor reference that
also serves as a one-use reply address. Call `Actor.await/2` in the sending
process to receive the reply or a server exit. A timeout discards the
reply address and leaves queued work in place.

The generated GenServer validates each request, runs the transition
and returns the full next snapshot while
installing it as state. The [Elixir harness](examples/counter/actors.exs)
checks independent servers, invalid requests, replies awaited out of order
and a close following additions from one sender. Closing does not guarantee
that messages from other senders have drained.

### Text in actor state and messages

The [order job tracker](examples/plug/order_client/jobs.temper) carries
a job key, nullable filename and phase. A queued job starts with a
Temper `null`, represented by Elixir `nil`. An explicitly supplied empty
filename remains a binary. Nullable fields accept only `nil` or values
that pass the same guards and UTF-8 checks as a required field.
The compiler emits a separate
`JobStatus.handle/2` clause for each of `Ready`, `Finish` and `Snapshot`.
Ordinary classes still have no server. The actor starts only when the
caller asks for one.

A generated public request clause checks the binary type in a guard and
validates UTF-8 before allocating a reply monitor.

```elixir
def request({pid, token}, %Ready{key: field_key, filename: filename} = message)
    when is_pid(pid) and is_reference(token) and is_binary(field_key) and is_binary(filename) and map_size(message) == 3 do
  if Elixir.String.valid?(field_key) and Elixir.String.valid?(filename) do
    enqueue(pid, {token, message})
  else
    raise Elixir.ArgumentError, "invalid UTF-8 in actor payload"
  end
end
```

The [actor tests](examples/plug/order_actor_cases.exs) also bypass the
public API. Elixir struct patterns match maps with additional fields.
The generated guard counts the declared fields plus `__struct__`, so a
map with an extra PID or reference fails the check. Missing fields also
fail, even when their declared type permits `nil`. Raw initialization
returns `{:error, :invalid_payload}` for a malformed shape or key and
`{:error, :invalid_utf8}` for malformed text, before registry insertion. Malformed messages through raw calls and casts return
`{:error, :rejected}` without advancing the state. Registry keys remain
opaque binaries. Composed and decomposed Unicode keys identify distinct
workers, and a job ignores events for another key.

### Named actors and supervision

One optional `ActorSystem` per generated library supervises a unique
Elixir `Registry` and a `DynamicSupervisor` on the local BEAM node. Put
`Temper.Counter.ActorSystem` in your application's children or start it
explicitly. Anonymous actors run independently of this supervisor. The
compiler appends `Runtime` to the system module name if a Temper class
already uses it.

```elixir
alias Temper.Counter.{ActorSystem, Add, CounterState}
alias CounterState.Actor

{:ok, system} = ActorSystem.start_link()
{:ok, owner} = Actor.start_named("score", CounterState.new(40))
{:ok, sender} = Actor.lookup("score")
%CounterState{total: 42} = Actor.await(Actor.request(sender, Add.new(2)))
{:error, :rejected} = Actor.await(Actor.close(sender))
:closed = Actor.await(Actor.close(owner))
:error = Actor.lookup("score")
Supervisor.stop(system)
```

* Names are binary keys scoped to an actor type. The actor registers
  itself during initialization, so competing starts yield one owner and
  `{:error, :already_registered}` for the others. A missing key yields
  `:error`. Before the system starts, lookup and named start return
  `{:error, :not_started}`.
* Registering a name opts into public local discovery. Lookup exposes
  only the send token. The creator can also call `Actor.sender(owner)`
  to obtain a send-only reference for an anonymous actor. The owner
  retains the separate authority to close or cancel the mailbox.
* Closing or cancelling releases the name before acknowledging the request. A crash
  removes the registration. Workers use `restart: :temporary` because
  their current state lives only in memory. Starting a replacement takes
  a new initial state and creates fresh references. An old reference
  stays bound to its original PID, even after the name is reused.
* Use `Process.monitor(pid)` to observe termination. Requests already
  waiting for replies report the exit reason if the actor dies. Stopping
  the system terminates its named workers. If the registry supervisor
  fails, the `:rest_for_one` strategy also retires those workers.
* During recovery a worker can start while the registry is absent or
  its partition is dead. If registration encounters missing tables or
  cannot link to the partition, `start_named/2` returns
  `{:error, :not_started}`. A lookup can return `:error` for a missing
  entry during that window. Only a successful start establishes ownership.
  The [Plug recovery tests](examples/plug/order_actor_cases.exs) exercise
  both failure windows without guessing when a supervisor will restart.

### Local cancellation and RFC 665

The [actor draft](https://github.com/temperlang/rfcs/tree/main/rfcs/665-actors)
describes failure, cancellation and completion in steps 16–18. For an
opt-in `ElixirActor`, the generated GenServer processes control messages
in its mailbox. Earlier handlers finish and can return their snapshots.
BEAM preserves order from a single sending process. Concurrent callers
can race with either control message.

| Owner request | Acknowledgement | Monitor exit reason | Pending request behind control |
| --- | --- | --- | --- |
| `Actor.close(owner)` | `:closed` | `:normal` | `{:error, :normal}` |
| `Actor.cancel(owner)` | `:cancelled` | `{:shutdown, :cancelled}` | `{:error, {:shutdown, :cancelled}}` |

Use `Actor.await/1` for the acknowledgement and a process monitor for
final termination. A send-only handle receives `{:error, :rejected}` for
either control. After termination, a new request on the old handle
returns `{:error, :noproc}` when awaited. Timing out an await abandons
the reply. The queued operation can still run.

The [upload tests](examples/plug/order_actor_cases.exs) exercise this
ordering and the effect of a worker crash on eight callers. The local
adapter uses monitor notifications for completion. It has no custom
Temper cancellation callback, deadline for interrupting a busy handler,
cross-runtime message codec or general Temper promise integration.

### What Elixir can infer

The public `request/2` has one clause per struct and no catch-all. Elixir
1.18.3 reports an incompatible argument for `:unknown` and lists both
`%Add{}` and `%Read{}` as valid alternatives. To reproduce this intentional
warning after the build, run from the repository root

```sh
elixirc -o "$(mktemp -d)" "$example/temper.out/elixir/counter/lib/main.ex" "$example/invalid_client.ex"
```

This version infers `delta: term()` in the diagnostic. Runtime guards
check integers and their ranges on both sides of the mailbox. Invalid
public argument types fail clause matching. Invalid UTF-8 in a binary
raises `ArgumentError` on public start and request calls. A raw OTP call with a bad token or
payload gets `{:error, :rejected}` and leaves the state unchanged.

This prototype is for trusted local code. A reference token does not
authenticate senders. The marker is a backend convention. RFC 665
mobility checks, codecs, authenticated references and promises remain open.
