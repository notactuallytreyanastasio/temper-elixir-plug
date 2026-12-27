# Elixir production roadmap

The backend is experimental. The active goal is a production compiler
with an independently verified Plug port. Resume from Git and Deciduous,
run the checks below, and update this matrix with each tested milestone.
Use small commits for the compiler, its regression cases and the evidence
for each architectural decision.

| Area | Current evidence | Remaining release criterion |
| --- | --- | --- |
| Language semantics | [94 shared cases](tests/conformance.tsv) with 91 interpreter and Elixir matches including all seven mandatory cases, both Float64 fixtures, [shared ExUnit results](README.md#running-generated-tests), [library and test-only variables](README.md#shared-variables-in-tests) and [both regex fixtures](README.md#pattern-matching-with-stdregex), two host-specific passes for [functions](README.md#connected-functions) and [classes](README.md#connected-classes), one IR-only match and no translation gaps | Expand coverage beyond the testkit inventory, including [HTTP client edge cases](README.md#http-requests-with-stdnet). |
| Plug interop | [358/362 host exports](examples/plug/API_COVERAGE.md) and [362/362 native exports across 60 matching modules](examples/plug/NATIVE_API_COVERAGE.md), [101 matching native function specs](examples/plug/NATIVE_API_COVERAGE.md#function-specs), 23 callback signatures, 40 public types, [31 remote types resolved without Plug](examples/plug/README.md#remote-type-resolution), 199 exported Temper functions, 220 local comparisons, fourteen pipeline tests in each of three profiles, [465 host, 247 native and eleven isolated Mix checks](examples/plug/README.md#mix-and-pinned-integration-checks), [362 replacement exports under 60 original module names](examples/plug/README.md#replacement-package), [six Cowboy integration checks each with precompiled and Mix-built plug_cowboy](examples/plug/README.md#downstream-mix-dependency), [186 final parser responses, 18 Continue responses and 36 Early Hints](examples/plug/README.md#partial-reads-over-cowboy), [480 catalog exchanges](examples/plug/README.md#catalog-negotiation-over-cowboy), [420 conditional exchanges](examples/plug/README.md#conditional-catalog-requests), [144 competing write and read responses](examples/plug/README.md#competing-writes-over-cowboy), [12 interrupted PUTs and 102 completed responses](examples/plug/README.md#interrupted-and-oversized-item-updates), [960 proxy exchanges](examples/plug/README.md#proxy-redirects-over-cowboy), [288 upload replay exchanges and 48 Continue responses](examples/plug/README.md#replaying-uploads-after-a-307), [216 authenticated pipeline responses and 24 Continue responses](examples/plug/README.md#authentication-before-upload-reads), [1,392 static file exchanges and 151 range and validator inputs per profile](examples/plug/README.md#static-files-over-cowboy), [1,656 parser responses](examples/plug/README.md#parser-exchange-totals), [18 multipart cancellations and 36 file removals](examples/plug/README.md#cancelling-multipart-uploads-over-cowboy), [36 body relays and 12 HTTP/2 follow-ups](examples/plug/README.md#relaying-request-bodies), [36 relay cancellations and 48 independent form requests](examples/plug/README.md#cancelling-a-relay), [30 completed and 12 interrupted HTTP/1.1 streaming exchanges](examples/plug/README.md#streaming-http-bodies), [18 server failures and 18 same-socket follow-ups](examples/plug/README.md#server-failure-after-the-first-chunk), [48 HTTP/2 flow-control and shutdown streams on 30 connections](examples/plug/README.md#http2-flow-control-and-cancellation), 565 upstream tests and 76 doctests across all 31 files per target on four profiles of Plug 1.18.1 | Expand application coverage beyond a path override and separately built Erlang dependencies. |
| Types and control flow | Sealed struct clauses, protocols with inherited properties and default methods, native functional interfaces, shared checks for nested host callbacks, [mutable objects in private callbacks](README.md#mutable-objects-in-private-callbacks), [recovery and lazy defaults in exported callbacks](README.md#recovering-from-a-failed-callback) and [trailing callbacks after skipped defaults on functions, methods, constructors and function values](README.md#supplying-an-optional-callback) | Cover general dispatch, stateful imported protocols and mutable classes, escaping stateful callbacks and errors. Test warnings on supported Elixir releases. |
| OTP | [Opt-in actors with nullable scalar fields and UTF-8 validation](README.md#text-in-actor-state-and-messages), [competing claims, registry restart and upload lifecycle tests](examples/plug/README.md#tracking-upload-status-with-an-opt-in-actor) and a generated Plug application with distinct upload worker and cookie cache lifetimes | Extend [local RFC 665 cancellation](README.md#local-cancellation-and-rfc-665) to custom callbacks and verify pending work under failure. |
| Code generation | Local value replacement, branch bounds for integer offsets, explicit shared state, native ExUnit | Verify aliasing and exceptional paths against the interpreter. Compare generated code with idiomatic Elixir. |
| BEAM parity | [Whole-package comparison](examples/plug/PACKAGE_BEAM.md) checks repeatability and 362 exports across 60 modules. Exact matches cover 18 lean builds and zero full builds. [Thirteen focused comparisons](examples/plug/README.md#comparing-upstream-beam-files) remain separate. | Diagnostic only. Exact BEAM equality is outside the current release criteria. |
| Delivery | Standalone scripts, generated Mix projects, path dependency test, [Sibling Hex archive installation and offline consumer](examples/plug/README.md#signed-hex-registry), pinned Linux CI, [multipart](examples/plug/README.md#multipart-body-benchmark), [dispatch](examples/plug/README.md#pipeline-benchmark) and [prefix benchmarks](examples/plug/README.md#prefix-benchmark) | Expand the CI version matrix, document migrations and test the release checklist. |

The expanded upload suite passes all nine portable order tests in the
interpreter. Both connection profiles pass 22 isolated ExUnit tests each,
including nine OTP cases and four attachment workflows. The verification checked the loaded
order module's source path and its chunk export, excluding stale consumer
BEAM files. Fresh Mix consumers passed 465 host tests and 247 native
tests with warnings treated as errors. The generated replacement also
passed 565 tests and 76 doctests from the pinned Plug 1.18.1 suite.

All 217 portable Plug tests pass in each of the interpreter and generated
Elixir with strict warnings enabled. The [profile regression](examples/plug/src/profile.test.temper)
checks a nullable JSON name with a fallback that counts invalid requests.
An explicit null leaves the counter at zero. A missing field increments
it once even though both paths ultimately return null. A second test
checks that a malformed revision preserves a newly read name while
retaining the previous revision and skipping later work on failure.

## Next Plug work

The frontend preserves concrete signatures on uncalled host-only exports.
The [alias test](tests/connected_aliases.py) calls a generated
`(String): String` function from Elixir without an internal Temper use.
[Connected typespecs](README.md#connected-typespecs) cover concrete functions
and immutable members, including the order constructor and all 19 methods. The
[BEAM check](tests/connected_specs.py) also verifies omission for mutable
wrappers and unresolved generic types. [Plug consumers](examples/plug/order_contracts.exs)
check concrete connection types for query parsing, header updates, halts,
response delivery and before-send callbacks. A single
unbounded parameter shared by inputs and result can also remain generic.
The upload handoff uses explicit mappings for both the connection and
worker. The [contract check](examples/plug/order_contracts.exs) verifies
the connection type, `pid()` and the Boolean result in each Mix profile.
Nested substitutions cover lists, nullable values, pairs and callback
signatures in the compiled BEAM checks. The compiler propagates
consistent mappings through named Temper functions and mapped identity
constructors to twelve public order client functions. Regression tests
cover recursive calls with and without a mapped input, private helpers
and conflicts across calls. Calls through function values remain unresolved.

[Connected aliases](README.md#connected-functions) select namespaced and
canonical Plug modules while preserving literal text. The compiler
lowers flat captures for query options and method override to direct calls.
Elixir compiles the nested form and multipart parser captures. The Mix
consumer checks 151 static range and validator inputs alongside six Cowboy tests. It adds
24 search, 15 multipart and 84 delivery inputs
when built with the generated order client.

The [binary entry binding](README.md#connected-classes) replaces three
handwritten lookups for query, body and merged parameters. Field reads
and key checks replace two more adapters for the HTTP method and query
key presence. The [standalone check](tests/binary_entry.py) covers
dynamic keys, nil values, missing fields and non-map errors. The compiler
rejects invalid field names, mutable receivers and mismatched signatures.
Struct entry bindings now generate both upload metadata lookups. They
check the module before projecting the content type or encoding the
filename. File reads and ownership transfer remain explicit host code.

Parser module selection runs in [Temper](examples/plug/src/parsers.temper).
Explicit custom modules bypass both callbacks. Direct comparisons cover
mixed-case shorthand, built-in replacements and local options in order.
The host supplies Unicode uppercase conversion and module construction.

[Query length errors](examples/plug/README.md#saved-search-redirects)
now come from Temper before decoding. The adapter counts bytes and supplies
the host comparison and formatting callbacks. The compiled connection
must call `query_length_error/4`. Tests exercise the exact boundary,
invalid UTF-8 and fractional and arbitrary-size limits.

Prioritize observable behavior. The [request matrix](examples/plug/README.md#request-and-response-coverage)
covers 101 parser inputs, [60 custom parser requests](examples/plug/README.md#custom-parser-chains),
[45 reader failures and 69 partial body rejection and recovery cases](examples/plug/README.md#partial-body-reader-failures),
[24 upload handoffs](examples/plug/README.md#multipart-file-ownership),
[36 rejected upload and recovery requests](examples/plug/README.md#rejected-multipart-requests),
[56 interrupted upload, retry and concurrent requests](examples/plug/README.md#interrupted-multipart-reads),
[12 overwritten upload cases](examples/plug/README.md#multipart-parameter-order),
[18 multipart conversions](examples/plug/README.md#multipart-parameter-order),
[36 custom multipart requests](examples/plug/README.md#custom-multipart-converters),
[37 connected order cases including 12 corrected callback retries and interleaved requests](examples/plug/README.md#calling-plug-from-temper),
[408 order responses and 12 Early Hints over Cowboy](examples/plug/README.md#order-requests-over-cowboy),
[84 delivery cases, 1,200 complete responses, 24 cancelled file exports and 12 HTTP/2 follow-ups](examples/plug/README.md#recovering-file-and-chunk-responses),
[51 order search adapter cases and 1,152 search responses over Cowboy](examples/plug/README.md#order-search-over-cowboy),
[71 order form adapter cases and 1,680 note previews across eight methods, cached parameters and partial reads over Cowboy](examples/plug/README.md#order-note-previews),
[28 order submission cases and 672 method override responses over Cowboy](examples/plug/README.md#order-submissions-and-method-override),
[1,308 cross-client order responses including validation failures, conditional retries, cache revalidation and 16-writer tests with and without If-Match](examples/plug/README.md#order-state-across-clients),
[360 binary attachment responses and 13 temporary file lifetimes per adapter run](examples/plug/README.md#multipart-order-attachments),
[360 queued attachment responses after request exit, worker failure and rejection](examples/plug/README.md#queued-attachment-collection),
[194 routed exchanges](examples/plug/README.md#routed-requests-and-follow-up-responses),
[40 catalog responses](examples/plug/README.md#catalog-content-negotiation),
[22 conditional catalog responses](examples/plug/README.md#conditional-catalog-requests),
[25 conditional update exchanges](examples/plug/README.md#competing-catalog-updates),
[seven item size checks](examples/plug/README.md#interrupted-and-oversized-item-updates),
[180 static file requests](examples/plug/README.md#static-file-request-matrix),
[94 session loads and retries](examples/plug/README.md#loading-a-session),
[28 session commits and subsequent reads](examples/plug/README.md#session-commit-failures),
[168 compiled session scenarios](examples/plug/README.md#session-changes-in-compiled-pipelines),
[75 overlapping request pairs](examples/plug/README.md#overlapping-session-requests),
[120 requests across session implementations](examples/plug/README.md#rolling-session-upgrades),
[144 cart requests](examples/plug/README.md#shopping-cart-sessions),
[39 profile form requests](examples/plug/README.md#profile-form-submissions),
[48 saved search exchanges](examples/plug/README.md#saved-search-redirects),
[156 mounted requests](examples/plug/README.md#mounted-applications-and-public-urls) and [19 SSL policy requests](examples/plug/README.md#https-redirects-and-hsts),
[48 request correlation cases](examples/plug/README.md#request-correlation-and-delivery),
[90 whole and chunked iodata responses](examples/plug/README.md#binary-and-nested-response-bodies),
[44 lazy GET and HEAD deliveries](examples/plug/README.md#lazy-chunk-delivery),
[58 incremental body relays](examples/plug/README.md#relaying-request-bodies)
and [36 error scenarios](examples/plug/README.md#failures-before-and-after-sending).
The matrix counts adapter cases, request pairs and live exchanges separately. [Cowboy JSON requests](examples/plug/README.md#json-requests-over-cowboy),
[typed subscriptions](examples/plug/README.md#typed-subscriptions-over-cowboy),
[native calendar dates](examples/plug/README.md#calendar-dates-over-cowboy),
[multipart uploads](examples/plug/README.md#multipart-uploads-over-cowboy),
[upload ranges](examples/plug/README.md#upload-ranges-over-cowboy),
[deployment tags](examples/plug/README.md#deployment-tags-over-cowboy),
and [URL-encoded forms](examples/plug/README.md#url-encoded-forms-over-cowboy)
cover parser errors and recovery on persistent HTTP/1.1 and HTTP/2
connections. [Cart sessions](examples/plug/README.md#cart-sessions-across-cowboy-connections)
cover 864 requests over 432 connections, switching protocols after cookie changes.
The range client pauses 108 uploads after the first 8 KiB and waits for a 103 response.
The same 1,656 requests check [request IDs and telemetry](examples/plug/README.md#request-ids-over-cowboy). [Static file delivery](examples/plug/README.md#static-files-over-cowboy)
checks byte ranges, conditional requests and HEAD on both protocols.
[Binary responses](examples/plug/README.md#binary-responses-over-cowboy)
cover 120 whole and streamed downloads across three builds, including
empty chunks, binary tails and persistent connection reuse.
[Partial reads](examples/plug/README.md#partial-reads-over-cowboy) exercise
early responses, stream resets, 100 Continue, 103 hints and follow-up requests. Cowboy
2.12 can buffer a small follow-up coalesced with a skipped request tail.
Temper selects precompressed assets using typed filesystem callbacks.
Error tests include wrapped connections and failed before-send callbacks.
Temper computes nested query group offsets, links new groups to their parents
and selects map or list entries during decoding. Plug and generated code
resume each other's saved decoder states in 4,096 handoffs.
[Profile forms over Cowboy](examples/plug/README.md#profile-forms-over-cowboy)
cover 540 requests across three builds. They follow redirects and verify
persisted state after rejected writes with ETS, signed and encrypted sessions.
[Generated JSON adapters](README.md#generated-json-adapters) encode
profile responses. All nine outputs of the shared adapter program match.
The [generated profile reader](README.md#reading-json-with-stdjson)
checks the same responses using OTP 27. [Numeric projections](README.md#numeric-json-projections)
cover checked conversions and persisted profile revisions. The shared conformance harness now
resolves std and sibling library names. All 20 outputs of the JSON syntax-tree
fixture match, including nullable integers, six diagnostics and normalized
text. The profile workflow checks that malformed preferences, stale revisions
and fractional revisions leave the session unchanged.
Debugger comparisons include editor links, missing files and zero-line annotations.
[Basic authentication](examples/plug/README.md#basic-authentication)
selects headers and splits credentials in Temper. The generated binding
retains the host Base64 codec and secure comparator. The local comparison
covers all byte values and 45 header combinations.
[Request IDs](examples/plug/README.md#request-ids) use a Temper policy
with ordinary host callbacks. The [private callback specialization](README.md#captured-state-through-an-exported-callback-parameter)
threads one captured scalar through four callbacks in the generated test.
Keep compiler performance and byte comparisons secondary.

1. [HTTP/2 tests](examples/plug/README.md#http2-flow-control-and-cancellation)
   verify independent stream progress, cancellation, connection reuse,
   connection-wide credit and graceful GOAWAY in both directions over
   cleartext and verified TLS. A [keep-alive HTTP/1.1 upload](examples/plug/README.md#listener-shutdown)
   finishes after two HTTP/2 connections drain on the same listener.
   An unfinished upload on a dedicated listener checks
   [grace period expiry](examples/plug/README.md#expired-http2-uploads).
   The [Access generator](README.md#access-error-structs) replaced the
   Unfetched template. The [formatter benchmark](examples/plug/README.md#unfetched-formatter-benchmark)
   found a 472-byte cost to embedding the revised formatter in the Access
   module. Keep the remote call. [Long conditionals](README.md#conditional-values)
   now use blocks. Both host and replacement builds reproduced all seven
   lean BEAM files from the previous generated `main.ex` byte for byte.
2. The shared `libraries` program now matches all 22 interpreter output lines.
   It covers [static factories](README.md#static-properties),
   [callback folds](README.md#reducing-a-captured-local),
   [private module state](README.md#private-module-state),
   [generic class checks](README.md#generic-class-checks) and
   [loop recovery](README.md#recovering-inside-a-loop).
   The [Empty callback](README.md#empty-values) in `functions-named-args` now matches all 21 output lines.
   Optional defaults in `functions-defaulting` match all 20 lines, including
   side effects on computed null. [Runtime interface checks](README.md#runtime-interface-checks)
   and widened constants cover all seven lines in `casts-as-expr`.
   [Function imports](README.md#function-imports) now cover `imports-functions`,
   including a direct call and reducer capture. [Imported constants](README.md#imported-constants)
   cover `imports-values` with snapshots in frontend initialization order.
   [Imported classes](README.md#imported-classes) cover `imports-types`,
   including qualified constructors and field reads.
   [Imported connected classes](README.md#imported-connected-classes)
   let the order gate import `Connection<C>` from a separate HTTP module.
   The CLI checks two typed callers, rejects mismatched callbacks and
   lists, and checks module-local host files with relative work roots.
   [Imported protocols](README.md#imported-protocols) cover all 13 output
   lines of `classes-object-literals`, including implicit constructors,
   mixed lists and structural equality. [Imported defaults](README.md#imported-defaults)
   cover all 20 lines of `defaults`, including private root state and calls
   across modules. [Optional callback arguments](README.md#optional-callback-arguments)
   preserve lazy defaults on stored imports and local functions. The shared
   dependency regression compares startup logs and two request results,
   including two explicit runs after a silent library load. [Public module state](README.md#public-module-state)
   matches all three lines of `module-state` and preserves separate histories
   across eight tasks. [Imported snapshots](README.md#imported-snapshots) match
   all eight lines of `modules`. [Sibling libraries](README.md#sibling-libraries)
   match all 13 lines of `imports-library` through the CLI and Mix. [Intermediate modules](README.md#imported-snapshots)
   share one scalar snapshot through startup and forwarded calls. A
   test-only import sees the completed library state. The Plug client
   checks each caller’s longest error streak over 26 interleaved responses.
   The four-library CLI regression shares updates through two branches,
   preserves imported values and runs ordered tests on both backends.
   The signed registry consumer uses generated scalar accessors across
   installed packages. The consumer rejects a stale producer with changed
   scalar keys even at the same arity. Independent Temper compiler runs
   and changed value types under stable keys still need coverage.
   [Error recovery](README.md#recovering-from-invalid-expressions) covers
   `semantics-broken`, `semantics-type-checked-locals` and `errors`, including
   failure after partial output and recovery from unresolved expressions.
3. Expand to arbitrary binaries, iodata and request-body parsers.
   Track remaining native dependencies in multipart and adapters explicitly.
   Measure [body scanner reductions](examples/plug/README.md#multipart-body-benchmark)
   while specializing the host callbacks. Track [fragmented reader costs](examples/plug/README.md#multipart-reader-benchmark)
   separately. The reader now specializes the checked callback loop, but
   small chunks still cost substantially more than upstream.
4. [Debugger rendering](examples/plug/README.md#debugger-rendering-and-actions)
   matches 39 complete HTML pages and 19 Markdown responses in each
   Mix consumer, including styles, nested guards and the ten-clause display
   limit. Nested exits, structured throws and three exception types now
   cover both formats. Sixteen endpoint cases verify status selection,
   propagation and single delivery, including eight prior 202 responses.
   Four wrapped failures check updated headers, callback order and
   interrupted delivery in both formats.

## Response cookie delivery

The [portable fold](examples/plug/src/callbacks.temper) preserves native
map traversal and prepends each validated cookie to the original headers.
The [benchmark](examples/plug/README.md#cookie-benchmark) checks both
sides of the 32-entry map boundary. Tests compare exact header sequences,
raw bytes, duplicate headers, the first exception and adapter messages.
The encoder callback and host exceptions remain in the binding.

## Local functions and callback state

The complete `functions-locals` fixture matches the interpreter. This
covers [captured accumulators](README.md#mapping-with-a-captured-accumulator),
[nested maps](README.md#a-map-inside-an-immediate-callback),
[direct recursion](README.md#direct-local-recursion) and
[mutual recursion](README.md#mutual-recursion-and-forward-references).
The fixture ignores its final log, so the [stored handler regression](README.md#stored-list-handlers)
also checks the shared builder after two dispatches and after a write
between registration and dispatch.

The complete `functions` program matches all 18 lines, including
[counter closures](README.md#counter-closures), recursive functions
inside branch expressions, nullable callbacks, extensions and
[generator suspension](README.md#synchronous-generators). The yielding
`control-flow-actor-run` case matches seven lines. All 15 lines of
`async-turns` match, including ordered wakeups and a final count of 40,000.
[Promise scheduling](README.md#promise-scheduling) also covers broken
promises, multiple waiters, repeated awaits and host polling. Both shared
`std/net` cases match, covering HTTP POST, 404 bodies and connection failure.
The [typed client](examples/plug/README.md#generated-http-client) covers
redirect side effects, empty bodies and HTTPS trust checks. The latest
[order scenarios](examples/plug/README.md#persistent-order-submissions)
have these verified results.

| Plug build | ExUnit tests passed | Order requests | Generated client requests |
| --- | ---: | ---: | ---: |
| Upstream 1.18.1 | 24 | 281 | 172 |
| Temper Mix replacement | 24 | 281 | 172 |

Each run includes 20 requests for competing edits and 12 for
deletion and identical recreation. Both builds passed the 12-request cache lifecycle and
nine requests around a lost guarded PATCH response. The [conditional edit
transcript](tests/net_edits.py) checks 11 outcomes and 12 wire requests,
plus a ten-request recreation sequence. All eight programs in the
[six HTTP suites](tests/net_suite.py) passed on the interpreter and generated Elixir.

The [cache transcript](tests/net_cache.py) compares 13 transitions on both
backends, including absent, duplicate and malformed response ETags. OTP sends 108 for independent header checks,
conditional writes and HEAD. One raw POST omits Content-Type.
The [conditional GET comparison](tests/net_conditional.py) checks nine outcomes
per backend, including redirect stripping and four rejected inputs. The [loopback test](tests/net_redirects.py)
verifies the same 24 requests and eight outcomes for each backend,
including fresh GET headers after POST and invalid UTF-8 labeled as text.
The [order transcript](tests/net_orders.py) compares ten typed submissions
and 20 requests per backend, including media types, UTF-8 lengths and
recovery after rejected edits. A further 20 requests per backend cover
seven committed writes with lost, truncated and invalid replies, repeated
awaits and recovery. The live Plug suite separately drops responses through
a TCP proxy and checks the saved revision. Explicit retries cover duplicate
creation, repeated unguarded appends and stale If-Match rejection.
A [14-case comparison](tests/net_bodies.py) covers the exclusive
10 MiB limit, incomplete bodies and recovery after disconnects. Both
Plug builds also split a UTF-8 character across HTTP and HTTPS chunks.
Timeout parity, connection reuse and the cost of retaining completed
promise bodies in long-lived state need further checks.
CLI tests interleave generator aliases with a second instance and caller
writes, including repeated reads after exhaustion. Mutable captures across modules, general function conversions
and reclaiming unreachable cells in long-lived state remain open.

## Cookie sessions

The generated cookie store uses Plug.Crypto with a checked adapter and
a portable policy for profile selection. The 20 upstream store tests
run on both implementations. Local tests check interoperability in both
directions. [Cookie store checks](examples/plug/cookie_store_cases.exs) compare logging,
exceptions and serializer retries after key rotation. Explicit module configuration still selects the named store.
The native stores implement the generated session store behaviour. The
host stores continue to declare Plug.Session.Store. The [cart workflows](examples/plug/README.md#shopping-cart-sessions)
check persistence through the public middleware over 24 requests per store and scheme.

## SSL coverage

All 35 upstream SSL tests run on both variants. The [configuration checks](examples/plug/README.md#ssl-option-handling)
exercise ordered results and errors. OTP filesystem operations, profile
option assembly and charlists still use an Elixir adapter. [Loopback handshakes](examples/plug/ssl_handshake_cases.exs)
compare negotiated TLS 1.2 and 1.3 sessions, binary echoes and recovery
after a version alert against upstream Plug in both Mix consumers.
File-backed credentials, tenant certificate selection and recovery after
an untrusted issuer are covered. The compiler specializes the checked
Temper `runSteps` loop for both file options and certificate pairs.
Non-list streams retain the host reducer for lazy iteration. The
[credential suite](examples/plug/README.md#ssl-option-handling) checks
mutual TLS and dynamic SNI callback traces on real connections. Encrypted
PEM retries and live SNI rotation preserve peer identity and existing
connections. Reloading a changed PEM file through OTP’s cache is untested.

## Response delivery

The [Temper selectors](examples/plug/src/callbacks.temper) distinguish
registration, callback execution and delivery mode. Literal state
comparisons generate Elixir guards, struct clauses and adapter selection
for ordinary, chunked and file sends. CLI tests reorder the selectors,
check the emitted clauses and reject incomplete or unsafe mappings.
Local comparisons verify callback order, unknown states, successful sends
and adapter failures. The [Temper cookie predicate](examples/plug/src/cookies.temper)
sets the encoded byte limit. The generated guard handles arbitrary binaries
and raises overflow before checking control bytes. Adapter argument
lists and result tags stay in the [binding generator](src/bindings.rs).
The [chunk policy](examples/plug/src/transport.temper) specializes to
head-first native clauses. The [chunk benchmark](examples/plug/README.md#chunk-benchmark)
measured a difference of at most 0.01 reductions per call from Plug
on four paths. Local checks cover 10,000 empty
elements, 500 nested lists, improper binary tails and payload changes.
A sealed `ChunkReply` selector compiles to a single adapter call with
native reply patterns. Opaque reasons and malformed replies are compared
against Plug. The host still defines adapter tuple layouts, connection
updates and owner notification.

## Early returns

Nullable credential errors compile to a lazy `cond`. The route segment
parser uses direct returns and keeps later work on the miss path.
The [guard benchmark](examples/plug/README.md#early-return-benchmark)
covers six guard paths and four delivery selections. The CLI also checks that state updated by a condition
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
A third regression exercises repeated tests, including the final failed
comparison, two updates in one comparison, a shared log, short-circuit
gating and early exits. A fourth checks that a labelled `continue`
reaches the post-test from an inner loop and that `break` skips it.
The same post-test fixture passed on the interpreter, Elixir, Python
and Rust.

Value blocks with straight-line updates now thread outer locals through
selected branches. CLI regressions check argument snapshots, shadowed
names, logging order, nested short-circuit paths, the final failed loop
test and direct assignment. The Plug quoted-token scanner exercises this
lowering with repeated escapes, a trailing backslash and Unicode input.
Field updates through local receivers also cover aliases, independent
objects, skipped writes and reads on both sides of a write. Seven more
interpreter and Elixir cases check computed receivers, right operands
that rebind the receiver, method writes, postfix increments and repeated
loop tests. Eight recovery cases cover non-bubbling local prefixes,
lazy scalar fallbacks, sibling argument order, repeated conditions,
false and empty-string successes, log writes and a failed field store.
Five additional cases cover successful nulls, null fallbacks with
shared writes, empty lists, mutable object identity and nested recovery.
When the protected and result types agree, nullable and nominal values
use a tagged success when the recovery needs a binding join. Six cases
check fallible assignments in straight-line protected blocks, including
a failed loop test, evaluation order across arguments, nullable bindings,
shared log writes and a fallback that itself fails. Generic recovery
uses a tagged success for type parameters. Five cases cover nullable
map entries, false and zero, intermediate assignments, computed keys
that fail and generic calls. Simple immutable map reads can reuse the
native success tuple from `Map.fetch/2`. Six conditional recovery cases
cover failing predicates, nested and sequential branches, an omitted
`else`, short-circuit evaluation, a failed field store and a final loop
test. The session fixture checks a generic nullable selection followed
by another lookup. Seven protected loop cases check partial writes,
failed predicates, post-test loops, nested failures, break and continue,
a total loop followed by failure, and a fallible early return. The
profile fixture checks the last accepted 64-bit revision in a batch.
[Seven more interpreter and Elixir cases](examples/recovery/README.md)
cover writes in protected predicates, short-circuiting, postfix increments,
conditional assignments and labelled jumps inside and across recovery.
The profile scan combines these operations to skip stale batches, stop
at a target revision and retain the last accepted revision on a malformed
input. Two further cases verify direct tuple returns with reordered
writes, a missing else arm and stateful log appends. The
[generated Plug scanner](examples/recovery/README.md#plug-header-whitespace)
uses the same optimization. A [tenth case](examples/recovery/README.md#jumping-from-a-predicate)
checks labelled jumps from inside the inner predicate. Both jumps
preserve the incremented check count. Only division by zero triggers
the fallback. Two more cases verify [direct tail calls](examples/recovery/README.md#direct-jumps)
and [three nested loops](examples/recovery/README.md#three-nested-loops)
with a shared log. The CLI checks for the absence of jump throws and
handlers in these twelve cases and in the post-test fixture. The
[Plug revision scanner](examples/recovery/README.md#plug-revision-batches)
returns distinct results for a stale batch, a match and normal exhaustion.
Jumps embedded in arbitrary expressions still require a separate proof.

The generated Plug library uses 31 private loop helpers and its ExUnit
module uses 24. Neither file needs anonymous self-application.
Guarded clauses cover 29 library helpers and all 24 in ExUnit.
[The remaining 17 comparisons](examples/plug/LOOPS.md) show ten bounds
before short-circuited work, two fixed list lengths and three recovery
checks. The stream callback stays in the helper body. The coroutine
has no condition to guard.
The sixteen recovery tests include
[callback traces](examples/recovery/README.md#short-circuit-callbacks)
and a [replaced list](examples/recovery/README.md#changing-list-bounds).
They also check
[fixed](examples/recovery/README.md#fixed-string-bounds) and
[changing](examples/recovery/README.md#changing-string-bounds) string
bounds, multibyte characters, a name collision and a
[first write](examples/recovery/README.md#first-write) that discards
an old value only when an iteration actually starts.
The inner revision scanner receives the outer batch index and recovery flag
so both jumps can return them. The helper regression covers a collision with
a user-defined function, two loops in one function, a method receiver and
a callback that captures an invariant argument.

## Collection coverage

The shared deque and dense bit vector cases pass. The Myers diff fixture
exercises both collections in a breadth-first search. Its four output
lines match the interpreter and the generated Elixir runs without warnings.
A branch that initializes a forward declaration on both paths can omit
the initial nil. A loop inside a returning branch can discard unused
outputs when no jump can carry them into an enclosing loop.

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
The unchanged `generics` fixture matches all 17 interpreter lines. It uses a
module-level map builder in a private helper that can bubble. A compiler
test validates the rewritten IR and refuses an early call. CLI tests cover
two forwarded handles, recursion, shadowed parameter names and escaping
functions. [Builtin type values](README.md#builtin-types-as-values) and
[tagged templates](README.md#tagged-templates) now cover both lines of
`classes-angle-call` and all 30 lines of `classes`. A native Elixir test
checks the six returned atoms. An interpreter comparison checks which
interpolations run on each branch and in what order.
Track identity-bearing static objects and interfaces with both static and
instance members separately.

## Verification from the repository root

```sh
cargo build -p tempest
cargo test -p tempest --test cli
sh crates/temper-be-elixir/tests/conformance.sh
cargo clippy -p temper-be-elixir --all-targets --no-deps -- -D warnings
examples=crates/temper-be-elixir/examples
python3 crates/temper-be-elixir/tests/net_helpers_test.py
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_suite.py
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
