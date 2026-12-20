# Elixir production roadmap

The backend is experimental. The active goal is a production compiler
with an independently verified Plug port. Resume from Git and Deciduous,
run the checks below, and update this matrix with each tested milestone.
Use small commits for the compiler, its regression cases and the evidence
for each architectural decision.

| Area | Current evidence | Remaining release criterion |
| --- | --- | --- |
| Language semantics | [94 shared cases](tests/conformance.tsv) with 20 interpreter and Elixir matches including all seven mandatory cases, one IR-only match and 73 translation gaps | Resolve or justify each gap, then check coverage beyond this testkit inventory. |
| Plug interop | Six generated host modules, fifteen portable functions, 27 local comparisons, 77 upstream tests and six doctests against Plug 1.18.1 | Port remaining modules and run the complete upstream suite. Remove dependence on reference implementations from the port. |
| Types and control flow | Sealed struct clauses, checked host arguments and results, callback diagnostics | Cover protocols, general dispatch, typed cross-module imports, stateful callbacks and errors. Test warnings on supported Elixir releases. |
| OTP | Opt-in local actor demo with registry and lifecycle tests | Map supported semantics to RFC 665 and test lifecycle and failure cases under concurrency. |
| Code generation | Local value replacement, explicit shared state, native ExUnit | Verify aliasing and exceptional paths against the interpreter. Compare generated code with idiomatic Elixir. |
| BEAM parity | Two small connection modules compared byte for byte under controlled conditions | Keep a reproducible comparison with pinned toolchains and report debug metadata separately from functional differences. |
| Delivery | CLI builds and standalone Elixir scripts | Reproducible Mix package, CI version matrix, performance baselines, migration notes and a tested release checklist. |

## Next Plug work

1. Support function literals and block expressions in the shared matrix.
   Verify capture and evaluation order against the interpreter before
   using these features in Plug pipelines. The HTML scanner already
   matches exact iodata for all byte pairs. Cookie encoding, file and
   chunked delivery still use Plug.
2. Replace upstream pipeline runners in the port. Generated halt already
   passes idempotence and adapter checks under Plug.Builder and Plug.run/3.
   Keep both upstream runners as independent references.
3. Expand to maps, arbitrary binaries, iodata and request-body readers.
   Track replacements for Plug.Builder, the parser and adapters explicitly.
4. Exercise routing, uploads, sessions and remaining modules with upstream
   tests. Delegate cryptographic operations to established host libraries.

## Verification from the repository root

```sh
cargo build -p tempest
cargo test -p tempest --test cli
TEMPER_REQUIRE_CHECKERS=1 TEMPER_ELIXIR_NET=1 cargo test -p temper-be-elixir -- --nocapture
cargo clippy -p temper-be-elixir --all-targets --no-deps -- -D warnings
examples=crates/temper-be-elixir/examples
TEMPER_STRICT_WARNINGS=1 target/debug/temper test -w "$examples/plug" -b interp -b elixir
elixir "$examples/plug/compare.exs"
"$examples/plug/upstream.sh"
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
