# Elixir production roadmap

The backend is experimental. The active goal is a production compiler
with an independently verified Plug port. Resume from Git and Deciduous,
run the checks below, and update this matrix with each tested milestone.
Use small commits for the compiler, its regression cases and the evidence
for each architectural decision.

| Area | Current evidence | Remaining release criterion |
| --- | --- | --- |
| Language semantics | [94 shared cases](tests/conformance.tsv) with 49 interpreter and Elixir matches including all seven mandatory cases, one IR-only match and 44 translation gaps | Resolve or justify each gap, then check coverage beyond this testkit inventory. |
| Plug interop | 33 generated host modules, 104 portable functions, 182 local comparisons, 502 upstream tests and 76 doctests against Plug 1.18.1 | Port remaining modules and run the complete upstream suite. Remove dependence on reference implementations from the port. |
| Types and control flow | Sealed struct clauses, protocols with inherited properties and default methods, native functional interfaces, shared checks for nested host callbacks | Cover optional and bubbling callbacks, general dispatch, typed cross-module imports, stateful callbacks and errors. Test warnings on supported Elixir releases. |
| OTP | Opt-in local actor demo and a supervised Plug upload service with ownership transfer and cleanup tests | Map supported semantics to RFC 665 and test lifecycle and failure cases under concurrency. |
| Code generation | Local value replacement, branch bounds for integer offsets, explicit shared state, native ExUnit | Verify aliasing and exceptional paths against the interpreter. Compare generated code with idiomatic Elixir. |
| BEAM parity | [Four upstream Plug comparisons](examples/plug/README.md#comparing-upstream-beam-files) with stable exports and exact Plug.Head bytes when docs, debug info and line numbers are disabled, two small connection modules and equivalent portable encoder builds | Keep a reproducible comparison with pinned toolchains and report debug metadata separately from functional differences. |
| Delivery | Standalone scripts, generated Mix projects, path dependency test, pinned Linux CI, [dispatch](examples/plug/README.md#pipeline-benchmark) and [prefix benchmarks](examples/plug/README.md#prefix-benchmark) | Verify Hex registry consumption, expand the CI version matrix, document migrations and test the release checklist. |

## Next Plug work

1. Continue the shared `functions-locals` fixture. A direct
   [map with a captured accumulator](README.md#mapping-with-a-captured-accumulator)
   passes interpreter comparisons including branching, loops, wrapping,
   empty input and builder snapshots. The first nine outputs of the shared
   fixture now match, including [nested maps](README.md#a-map-inside-an-immediate-callback),
   [direct and nested local recursion](README.md#direct-local-recursion)
   and [mutual recursion](README.md#mutual-recursion-and-forward-references).
   The remaining event handlers capture a stable builder handle and
   a loop-local value. Dispatching `1` and then `10` on the same hub
   produces `[1, 2, 3, 10, 11, 12]` in the interpreter. Check both
   snapshots explicitly because the fixture ignores the final log.
   Preserve the native function convention for pure handlers.
2. Move more connection transitions out of Elixir templates. Support
   shared mutable captures and outer assignments in block expressions
   beyond the private accumulator cases.
3. Expand to arbitrary binaries, iodata and request-body parsers.
   Track remaining native dependencies in multipart and adapters explicitly.
4. Cover the remaining CSRFProtection and Debugger test files.
   Delegate cryptographic operations to established host libraries.

## Cookie sessions

The generated cookie store uses Plug.Crypto with a checked adapter and
a portable policy for profile selection. The 20 upstream store tests
run on both implementations. Local tests check interoperability in both
directions. Explicit module configuration still selects the named store.
The native adapter and dependency on Plug's store behaviour remain.

## SSL coverage

All 35 upstream SSL tests run on both variants. The [configuration checks](examples/plug/README.md#ssl-option-handling)
exercise ordered results and errors. OTP filesystem operations, profile
option assembly and charlists still use an Elixir adapter. The coverage
does not include live TLS negotiation.

## Response delivery

The [Temper selectors](examples/plug/src/callbacks.temper) distinguish
registration, callback execution and normal response delivery. Literal
state comparisons generate Elixir guards and struct clauses. A CLI test
changes the selector and checks that the resulting clauses change with it.
Local comparisons verify callback order, unknown states, successful sends
and adapter failures. The [Temper cookie predicate](examples/plug/src/cookies.temper)
sets the encoded byte limit. The generated guard handles arbitrary binaries
and raises overflow before checking control bytes. Adapter calls, cookie
assembly and owner notification still use [host code](src/send_resp.ex).

## Early returns

Nullable credential errors compile to a lazy `cond`. The route segment
parser uses direct returns and keeps later work on the miss path.
The [guard benchmark](examples/plug/README.md#early-return-benchmark)
covers six paths. The CLI also checks that state updated by a condition
reaches both the selected branch and fallthrough without executing when
an earlier test succeeds.

## Local assignment coverage

The shared constness fixture matches 16 interpreter lines and compiles
under `elixirc --warnings-as-errors`. A nested-loop CLI regression checks
branch selection, a live outer counter, an unused exit index and a shared
builder write after the loop. The shared labelled-loop fixture matches
all 30 interpreter lines under the same strict compiler check. Two CLI
regressions exercise eager argument snapshots, successive increments
and decrements, and nested short-circuit updates with a shared log.
Postfix effects inside repeated conditions, other lazy value expressions
and general assignments inside expression blocks remain open.

## Collection coverage

The shared list operations fixture matches all 68 interpreter output lines.
The shared map fixture matches all 47 lines with strict warnings enabled.
CLI regressions cover shared builders, aliases, nulls, duplicate keys,
copies, immutable snapshots and callbacks that update the source during
iteration. Ordered scalar reads precede subsequent argument writes.
Void builder mutations return only updated state internally. Tests check
tail returns, recovery after a mutating key expression and native ExUnit
read isolation. Arbitrary native maps lack insertion order. Ordered traversal
across public `Map` parameters remains unsupported.
The generated Plug library still uses native `Map.put`, `Map.merge` and
`Enum.into` for connection updates. See the [ABI limits](README.md)
before passing a map through a function boundary.

## Remaining class coverage

Both static property fixtures match the interpreter. Shared list builders
now work through fields, aliases and `Listed` parameters in CLI regressions.
The `classes` fixture reaches `TypeValue` and the `generics` fixture reaches
`BlockValue`. Neither fixture has passed end to end.
Track identity-bearing static objects and interfaces with both static and
instance members separately.

## Verification from the repository root

```sh
cargo build -p tempest
cargo test -p tempest --test cli
TEMPER_REQUIRE_CHECKERS=1 TEMPER_ELIXIR_NET=1 cargo test -p temper-be-elixir -- --nocapture
cargo clippy -p temper-be-elixir --all-targets --no-deps -- -D warnings
examples=crates/temper-be-elixir/examples
TEMPER_STRICT_WARNINGS=1 target/debug/temper test -w "$examples/plug" -b interp -b elixir
target/debug/temper build -w "$examples/counter" -b elixir
(cd "$examples/counter/temper.out/elixir/counter" && mix test --warnings-as-errors)
"$examples/plug/verify.sh"
ERL_FLAGS='+S 2:2' elixir "$examples/plug/benchmark.exs"
ERL_FLAGS='+S 2:2' ERL_COMPILER_OPTIONS='[deterministic,no_line_info]' elixir "$examples/plug/guard_benchmark.exs"
target/debug/temper build -w "$examples/connections" -b elixir
elixir "$examples/connections/compare.exs"
deciduous audit
deciduous sync --check
```

The CLI can skip checks when tools are missing. Verify that Elixir actually
ran. The Plug script needs Hex on the first run or a configured Plug 1.18.1
on the code path. The connection comparison uses matching module names and
source positions. A byte match on that example says nothing about full Plug
coverage.
