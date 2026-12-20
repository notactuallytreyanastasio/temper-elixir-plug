# Elixir production roadmap

The backend is experimental. The active goal is a production compiler
with an independently verified Plug port. Resume from Git and Deciduous,
run the checks below, and update this matrix with each tested milestone.
Use small commits for the compiler, its regression cases and the evidence
for each architectural decision.

| Area | Current evidence | Remaining release criterion |
| --- | --- | --- |
| Language semantics | [94 shared cases](tests/conformance.tsv) with 45 interpreter and Elixir matches including all seven mandatory cases, one IR-only match and 48 translation gaps | Resolve or justify each gap, then check coverage beyond this testkit inventory. |
| Plug interop | 30 generated host modules, 91 portable functions, 171 local comparisons, 437 upstream tests and 76 doctests against Plug 1.18.1 | Port remaining modules and run the complete upstream suite. Remove dependence on reference implementations from the port. |
| Types and control flow | Sealed struct clauses, protocols with inherited properties and default methods, native functional interfaces, shared checks for nested host callbacks | Cover optional and bubbling callbacks, general dispatch, typed cross-module imports, stateful callbacks and errors. Test warnings on supported Elixir releases. |
| OTP | Opt-in local actor demo and a supervised Plug upload service with ownership transfer and cleanup tests | Map supported semantics to RFC 665 and test lifecycle and failure cases under concurrency. |
| Code generation | Local value replacement, branch bounds for integer offsets, explicit shared state, native ExUnit | Verify aliasing and exceptional paths against the interpreter. Compare generated code with idiomatic Elixir. |
| BEAM parity | Two small connection modules and a separate controlled comparison of builder and interpolation forms of the portable Plug encoder | Keep a reproducible comparison with pinned toolchains and report debug metadata separately from functional differences. |
| Delivery | Standalone scripts, generated Mix projects, path dependency test, pinned Linux CI, [dispatch](examples/plug/README.md#pipeline-benchmark) and [prefix benchmarks](examples/plug/README.md#prefix-benchmark) | Verify Hex registry consumption, expand the CI version matrix, document migrations and test the release checklist. |

## Next Plug work

1. Resolve the `types-list-operations` conformance gap at the `Listed`
   callback. Prove when callback arguments can only be immutable lists.
   Test aliasing through builders and keep explicit state where needed.
   A second case in the same fixture maps lists to sorted mutable builders.
   Preserve each returned handle and the updated state across iterations.
2. Move more connection transitions out of Elixir templates. Support
   shared mutable captures and outer assignments in block expressions
   beyond the private accumulator cases.
3. Expand to ordered map traversal, arbitrary binaries, iodata and request-body parsers.
   Track remaining native dependencies in multipart and adapters explicitly.
4. Exercise routing, uploads, additional session stores and remaining modules with upstream
   tests. Delegate cryptographic operations to established host libraries.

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
