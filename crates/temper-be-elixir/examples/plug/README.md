# Plug interoperability

[Compare Temper with generated Elixir loop helpers](LOOPS.md) for
multipart parsing, headers, routing, revision scans, ExUnit and streaming.

The example targets [Plug 1.18.1](https://github.com/elixir-plug/plug/tree/v1.18.1).
The code under `src` runs with either the Temper interpreter or the Elixir
backend. From this directory, run the following with the experimental
Tempest CLI, Elixir 1.18 or newer, Mix and Hex installed. The integration
tests exercise the built-in `JSON` module. Applications can supply their
own decoder.

```sh
temper test -w . -b interp -b elixir -v
elixir compare.exs
./upstream.sh
```

The second command installs Plug 1.18.1 with Mix when Plug is absent from
the code path. It needs network access on the first run. The generated
portable library in `lib/main.ex` runs independently. The default `lib/bindings.ex`
requires Plug. The native fixture also supports an isolated Mix consumer. The script also works in a project
that has already loaded and configured Plug 1.18.1.

## Generated HTTP client

The [Temper client](net_client.temper) sends two requests from a shared
builder. [Cowboy](net_client.exs) runs a Plug pipeline with the URL-encoded
parser. The GET returns 404. The form POST returns 201 and the decoded name
José, even though the client changes the builder again before polling.
Additional checks cover repeated reads, missing content type, invalid
UTF-8, a malformed URL, a closed listener and an unrelated caller message.
The pinned verification script runs the same 24 ExUnit tests against
upstream Plug and the generated replacement. The client returns an
`Exchange` struct. The harness checks fields directly, so a null body
remains distinguishable from the literal response `"none"`.

| Server response | Next request observed by Plug | Client result |
| --- | --- | --- |
| 301, 302 or 303 | GET with resolved relative path and query, no form or content type | Final response |
| 307 or 308 to GET | GET with the resolved path and query | Final response |
| 307 or 308 to POST | None | Broken promise |
| 204 or 304 | None | Empty string on each body read |
| 302 without Location | None | Broken promise |
| Redirect loop | Ten follow-ups per send | Broken promise |

The POST replay check caught OTP's default behavior of sending the form a
second time after 307 and 308. The interpreter refused those replays.
The interpreter also used to send a GET with the previous POST's length
and content type after 301 and 303. The server could wait indefinitely for
the missing bytes. Both clients now construct a fresh GET.

The [loopback comparison](../../tests/net_redirects.py) runs this same
Temper client through the interpreter and generated Elixir. Each makes
24 requests in eight exchanges. The server records method, path, query,
content type, content length and POST bytes. The test checks both traces
against independent expectations and limits each run to 30 seconds.
An invalid UTF-8 body labeled as text returns null in both clients.
Run from the repository root with direct access to localhost.

```sh
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_redirects.py
```

The HTTPS test uses a temporary CA in an isolated VM. It checks that
the server receives no HTTP request before the issuer is trusted or
when the requested IP differs from the certificate's DNS name. It then
checks a successful GET and POST over verified localhost TLS. Both the
HTTP and HTTPS listeners split the two UTF-8 bytes of the final character
in José across chunks. The client decodes the complete body and a second
read returns the same text.

The [response body comparison](../../tests/net_bodies.py) uses a separate
HTTP/1.1 loopback server to control truncation and framing. The same
Temper program runs on both backends and reports the HTTP status,
content type and character counts for two body reads. The fixture uses
ASCII for byte boundaries.

| Input | Observable result |
| --- | --- |
| Fixed or chunked, 10 MiB minus one byte | 10,485,759 characters |
| Fixed or chunked, 10 MiB or 10 MiB plus one byte | Null body |
| Oversized 404 or truncated 200, 206 or 404 | Original status and content type, null body |
| Disconnect before headers | Broken response promise |
| Close-delimited body or successful follow-up | Three characters on each read |

```sh
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_bodies.py
```

### Persistent order submissions

The [order tests](net_orders.exs) send 281 HTTP requests per Plug build.
The generated client sends 172 of them. An independent OTP HTTP client
sends 108 to inspect response headers and exercise conditional writes and HEAD. One raw
POST omits Content-Type entirely, which std/net cannot express.
The generated client returns a `Submission` with two `OrderReply` values.
It waits for the form POST and its body before reading the order with GET.
A rejected write can therefore return an error alongside the last saved
order. Polling the same promise twice must leave both the result and the
request count unchanged.

| Scenario | Requests | Observable behavior |
| --- | ---: | --- |
| Two callers sharing an order book | 37 | 13 reads and 12 writes with follow-up reads. Duplicate and malformed submissions preserve state. Cancellation and recreation affect only the selected order. |
| Conflicting form and query fields | 20 | Ten submissions and reads verify that only the form supplies the note and method override. Repeated scalar fields use the last value. Missing, empty, nested and invalid UTF-8 notes leave state unchanged. |
| Content-Type | 18 | Eight typed POSTs and one POST without a header, each with a readback. Check parser errors, method overrides and recovery on a valid UTF-8 edit. |
| Dropped responses | 5 | A proxy discards either the POST reply or the following GET reply. Polling twice reports the same broken promise. A separate GET finds the committed order at revision one. |
| Explicit retries | 10 | Lose the first response, submit an identical request again and read the committed revision. A duplicate creation returns 409. An unguarded append repeats. A stale conditional append returns 412. |
| Lost conditional DELETE | 14 | Direct DELETE and POST with method override each lose the successful reply. Retrying returns 404 while absent and 412 after identical recreation. A final read confirms the replacement ETag. |
| Read thresholds | 7 | Cowboy accepts a complete 65-byte form. A 65-byte query returns 414 on both requests. A clean GET confirms the rejected delete had no effect. |
| Eight concurrent appends | 19 | Each write returns its own revision. Each reader sees that revision or a later one. Revision nine contains every note exactly once. |
| Conditional edits and cache checks | 46 | Read and compare ETags across GET, HEAD, creation, cancellation and recreation. Reject stale edits even when the recreated note is identical. |
| Generated conditional reads | 8 | Replay GET with wildcard, matching, weak, list and stale validators. Check four empty 304s, two 404s and two 200s, including an identical recreation. |
| Generated cache lifecycle | 12 | Six refreshes and three submissions with readback cover a missing order, creation, two cache hits, an edit and deletion. Each refresh uses the previous response directly. |
| Generated conditional retry | 9 | Create and read an order, learn its ETag, lose the PATCH reply, retry with the old tag, refresh, then append with the current tag. |
| Generated conditional delete | 12 | Drop the acknowledgement, retry while absent, recreate the same note and retry with the old tag. Verify 412 and revalidate the replacement. |
| Generated competing edits | 20 | Eight clients share one learned tag. One PATCH wins, seven fail and all eight readbacks must show the same winning revision. |
| Combined write preconditions | 13 | Correct an excluded append, replay it, and verify that a failed DELETE leaves both the body and ETag unchanged. |
| Conflicting conditions and invalid input | 21 | Reject eight requests, verify each saved revision and ETag, then append with the current tag. |
| Eight edits using one ETag | 10 | One append succeeds. Seven return 412. A GET with the old validator returns the winning body and a fresh validator. |

For each of the 80 independent conditional edit, cache, retry and validation
requests, the server records exactly one incoming request and one
before-send event. A POST carrying `_method=DELETE` records POST on
arrival and DELETE on the response, including when the status is 412.
The client checks the audit header on every response. Invalid UTF-8
prevents the effective-method callback from being registered, so the
client also checks that the corresponding header is absent.

A broken promise leaves the write outcome uncertain. Polling again sends
no traffic. Calling `submitOrder` again starts a new request. In the retry
test, an unguarded PATCH appends `more` twice, advancing the order from
revision one to three. With the original `If-Match` header, the first PATCH
advances to revision two and the second fails. A GET with the old
`If-None-Match` returns revision two and its new ETag. The independent OTP test
checks the response headers. A second test uses only generated client
calls. It gets the validator from `refreshOrder`, sends a form POST
with `editOrder` and loses the acknowledgement. Retrying with the same
validator returns 412 and reads back exactly one append. Refreshing the
tag permits a different edit at revision three.

On this form-only route, a missing Content-Type leaves the body unparsed.
The application returns 422 for the missing note. An empty or unsupported
type raises `UnsupportedMediaTypeError`, which the endpoint maps to 415
before method override runs. A charset parameter does not disable UTF-8
validation. A subsequent mixed-case form type with a quoted charset
successfully appends a coffee symbol.

The tests record the incoming method and the audit and effective-method
headers before each response. The generated client sends PUT, PATCH and DELETE
through POST with `_method`. The raw transport suite covers OPTIONS.
Upstream Plug uses the Elixir reference handlers. The replacement runs
generated Temper orders and middleware. The transport build maps `OrderPlug` to
`Plug` through [connected aliases](../../README.md#connected-functions).
The side-by-side build maps it to `Temper.Plug`. Both compile identical
Elixir host expressions. The [connection contract check](order_contracts.exs)
compares the compiled `put_header/3`, `halt/1` and `transfer_upload/3` specs
with the connection struct created by the consumer. The upload spec also
requires a `pid()` worker and returns `boolean()`, matching the public
Temper wrapper around `Plug.Upload.give_away/2`.
The same check reads twelve inferred caller specs from the compiled order,
search and notes modules. They cover order validation and auditing,
submission preparation and completion, attachment delivery and handoff,
search and note preview, including requests with an already fetched query
or parsed form. The harness also checks the original and updated
headers and halt flags. It checks the wrapper type and 20 compiled signatures
by count, with exact checks on the constructor, query parser, before-send
callback and response method. A request to `/orders?name=tea` starts with
no `x-name` response header. The callback adds `x-name: tea` on delivery
of the 200 response with body `saved`.

The packaged Mix tests also exercise 24 search inputs, 15 multipart uploads
and 16 [delivery recovery cases](#recovering-file-and-chunk-responses)
through `Plug.Test` outside the HTTP counts.
Both use the same Elixir ETS adapter for persistence. The generated
`submissionChange` reads the effective method and asks the connected
`bodyText` getter for a string in `body_params`. The preview endpoint
reads merged parameters through `paramText`, and search uses `queryText`.
All three use the compiler's [binary entry binding](../../README.md#connected-classes). The adapter supplies the
committed validator to `finishSubmission` in [Temper](order_client/main.temper).
GET and HEAD responses, including 304, and successful creation carry
the validator. Transformed PUT and PATCH responses omit it. Clients
read the order again to get its new validator.

### Running all HTTP comparisons

Run all six suites from the repository root with the same command as CI.

```sh
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_suite.py
```

By default each suite checks the interpreter and generated Elixir.
Use `--backend interp` or `--backend elixir` to isolate a failure. The
individual scripts accept the same options. Each check uses its own
temporary Temper project and loopback server. Client subprocesses ignore
HTTP proxy variables so the test traffic stays on localhost.

On Linux, the standalone runner waits for orphaned helper processes
after each check. This protects containers where PID 1 does not reap
Erlang helpers. A helper that remains alive for five seconds fails
the check. The runner cannot collect helpers from earlier invocations.

### Interpreter comparison for order submissions

The [order transcript](../../tests/net_orders.py) runs the same
`submitWithType` client through the interpreter and generated Elixir.
For each backend, a scripted loopback server checks ten POSTs and ten
follow-up GETs against expected method, path, query, Content-Type,
byte length and body. Both clients must report the expected write and
read status and text, including a multiline note and a 404 after deletion.
A raw `café` form checks that Content-Length counts UTF-8 bytes.

A second server stores each submitted note before sending its response.
Seven writes generate 20 requests per backend. It drops connections before
headers, truncates bodies and sends invalid UTF-8, separately during POST
and GET. Each promise is awaited twice. A disconnect before headers breaks
the submission. An unreadable body preserves the HTTP status and produces
a null body. A clean read after each attempt confirms exactly one revision
per write. The final submission succeeds without a fault.

The [conditional transcript](../../tests/net_conditional.py) checks nine
outcomes per backend. Six requests reach the server, including a redirect
that drops the validator. Empty values, CRLF, NUL and non-ASCII input
break the promise before transmission. A final valid request still works.

The [cache transcript](../../tests/net_cache.py) passes a Temper
`CachedOrder` from one `refreshOrder` call to the next. Thirteen transitions
check the outgoing If-None-Match field, status, cached text and validator.
A 304 keeps the previous text and falls back to the previous tag when
the server omits it. Changing the URL forces a fresh read. A 404 or
unreadable body clears the validator. Duplicate and malformed tags never
trigger conditional reads.

The [conditional edit transcript](../../tests/net_edits.py) checks 11
outcomes over 12 requests per backend. The server verifies the UTF-8
form bytes, Content-Type and If-Match. A 303 becomes a GET without
the validator or body. A 307, 308 or lost reply breaks the promise
without a replay or follow-up read. Invalid validators produce no traffic.

A second script in the same test starts with an existing order. Ten
requests cover a lost deletion reply and identical recreation. Polling the
broken promise twice must send just one DELETE override. An explicit retry
gets 404 while absent and 412 after recreation. Refreshing first with the
old tag and then with the new one must produce 200 followed by 304.

These requests are separate from the live Plug counts above. The scripted
responses isolate client behavior. Cowboy verifies persistence and parser
behavior. The six loopback comparisons use the interpreter via
`temper run` and execute the Elixir build's `run.exs` directly.

```sh
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_orders.py
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_conditional.py
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_cache.py
TEMPER="$PWD/target/debug/temper" python3 crates/temper-be-elixir/tests/net_edits.py
```

## Mix and pinned integration checks

Run `./verify.sh` after building to reproduce the Linux CI checks.
The script builds a [parser profile](#parser-exception-selection), a
[native connection profile](#native-connection-profile) and a
[replacement package](#replacement-package) in a temporary
directory. It uses `temper` on the path or the absolute
compiler path supplied in `TEMPER`.
It checks SHA-256 digests of nine Hex archives, Rebar3 and the upstream
source archive, runs a [registry check](#signed-hex-registry),
compiles five Mix consumers with local path dependencies,
then runs local comparisons and four upstream variants. The default consumer
loads the compiled middleware application and runs its 211 generated tests
plus five [connected order client checks](order_client_cases.exs),
eight [response delivery checks](order_delivery_cases.exs),
two [idempotency key checks](key_policy_cases.exs),
three [order search checks](order_search_cases.exs),
four [order form checks](order_form_cases.exs),
one [order submission check](order_submission_cases.exs),
eight [order state checks](order_book_cases.exs),
two [generated conditional order tests](order_client/conditions.test.temper),
four [generated chunk sequencing tests](order_client/exports.test.temper),
two [generated response counter tests](order_client/responses.test.temper),
one [generated job transition test](order_client/jobs.test.temper),
four [attachment lifecycle checks](order_attachment_cases.exs),
nine [job actor checks](order_actor_cases.exs),
nine [TLS and credential checks](ssl_handshake_cases.exs),
two [request pipeline checks](request_pipeline_cases.exs),
nine [custom parser checks](parser_chain_cases.exs),
nine [multipart pipeline checks](upload_pipeline_cases.exs),
four [route pipeline checks](route_pipeline_cases.exs),
five [catalog checks](negotiation_cases.exs),
two [saved search checks](search_pipeline_cases.exs),
five [mounted application checks](mounted_pipeline_cases.exs),
six [static file checks](static_pipeline_cases.exs),
eight [range and validator checks](static_range_cases.exs),
three [request correlation checks](correlation_pipeline_cases.exs),
three [form workflows](form_pipeline_cases.exs),
nine [error pipeline checks](error_pipeline_cases.exs),
six [lazy stream checks](stream_pipeline_cases.exs),
three [iodata checks](iodata_cases.exs),
three [body relay checks](relay_pipeline_cases.exs),
six [session load checks](session_load_cases.exs),
six [cookie store checks](cookie_store_cases.exs),
six [session commit checks](session_commit_cases.exs),
three [ETS store checks](ets_store_cases.exs),
one [compiled session pipeline check](session_pipeline_cases.exs),
three [overlapping session checks](session_overlap_cases.exs),
three [session upgrade checks](session_handoff_cases.exs),
six [cart workflows](cart_pipeline_cases.exs), three [Cowboy checks](cowboy_cases.exs), five [router checks](router_cases.exs), two [MIME checks](mime_cases.exs),
two [multipart budget checks](multipart_budget_cases.exs),
three [multipart body checks](multipart_body_cases.exs),
four [multipart header checks](multipart_header_cases.exs),
three [multipart builder checks](multipart_builder_cases.exs),
four [multipart content checks](multipart_content_cases.exs),
two [CSRF exception checks](csrf_exception_cases.exs),
four [CSRF state checks](csrf_state_cases.exs),
four [CSRF token checks](csrf_token_cases.exs),
four [CSRF host checks](csrf_host_cases.exs),
three [CSRF middleware checks](csrf_middleware_cases.exs),
twenty-two [Debugger checks](debugger_cases.exs)
and sixteen integration tests covering consolidated protocols, legacy imports, task assignment and server push, generated and reference transports,
error handling, binary file ranges, nested routing, pipeline dispatch, structured JSON, buffered multipart
reads, streamed uploads, worker and application restarts, form decoding with path precedence and an ETS
session round trip using generated request, cookie and session helpers. The reference VM sees only dependency BEAMs.

The native consumer compiles a separate Mix dependency with Plug's test
status overrides for 418 and 998. Its 247 tests include the same five order client checks, eight response delivery checks, two idempotency key checks,
three order search checks, four order form checks, one order submission check, eight order state checks, two generated conditional order tests, four generated chunk sequencing tests, two generated response counter tests, one generated job transition test, four attachment lifecycle checks, nine job actor checks, nine TLS and credential checks, two request pipeline checks,
nine custom parser checks,
nine multipart pipeline checks,
four route pipeline checks, five catalog checks, two saved search checks, five mounted application checks, fourteen static file checks, three form workflows, three correlation checks, nine error pipeline checks, six lazy stream checks, three iodata checks, three body relay checks, six session load checks, six cookie store checks, six session commit checks, three ETS store checks, one compiled session pipeline check, three overlapping session checks, three session upgrade checks, six cart workflows, three Cowboy checks, five router checks,
two MIME checks, sixteen multipart checks, seventeen CSRF checks, twenty-two Debugger checks, six connection cases, consolidated exception and Inspect dispatch and
a negative type check. Elixir 1.18.3 diagnoses a host struct passed to
`Temper.Plug.Conn.assign/3`. The test compiles that one invalid call inside
`Code.with_diagnostics/1`, checks the warning and checks that execution
raises `FunctionClauseError`. The consumers treat other warnings as errors.

A third [Mix consumer](isolated_mix.sh) builds the same native project
without Plug on the code path. Its [eleven tests](isolated_cases.exs) check
application startup and uploads, a routed form POST, Access-based method
overrides, header validation,
exception status and actions, missing adapter diagnostics and a two-request
ETS session. A cookie round trip checks that changing the secret rejects both
signed and encrypted values, then restoring it recovers `nil` and `false`
from the original request. The tests also run custom parser and store modules and check multipart
file bytes and invalid UTF-8. The last test checks every remote type in
the compiled library. This consumer runs separately from the upstream
comparison VMs, which need the reference package to run their tests.

The fourth consumer installs the generated application as `:plug`. It checks
all 362 exports, runs six checks with the previously compiled Cowboy BEAMs
and runs the pinned suites without redirecting Plug module identities.

For offline runs pass an archive directory to `./verify.sh` containing
`plug-1.18.1.tar`, `mime-2.0.6.tar`, `plug_crypto-2.1.1.tar`,
`telemetry-1.3.0.tar`, `plug_cowboy-2.7.4.tar`, `cowboy-2.12.0.tar`,
`cowboy_telemetry-0.4.0.tar`, `cowlib-2.13.0.tar`, `ranch-1.8.0.tar`,
`rebar3-3.22.0` and `plug-1.18.1.tar.gz`. Mix and Hex must
already be installed. To exercise normal Hex resolution in a fresh
consumer, use `./mix_smoke.sh` without arguments.

### Signed Hex registry

[The registry check](hex_registry.py) builds a temporary copy of the Temper
source with [test package metadata](../../README.md#hex-packages). It runs
`mix hex.build` for `temper_middleware` version `1.2.3`, `temper_policy`,
`temper_key_validation` and `temper_web_label`. The label library imports
the middleware’s HTML escaper and the policy’s response recorder.
Python 3 serves a temporary Hex registry on loopback. OpenSSL generates a disposable signing
key. Mix uses separate configuration and cache directories with the installed
Hex archive. The check requires downloads of Plug 1.18.1, Plug.Crypto 2.1.1,
Telemetry 1.3.0 and MIME 2.0.6. It then stops the server and runs
`mix deps.get --check-locked` and `mix test --warnings-as-errors` offline.
The middleware declares all four dependencies directly. A fresh consumer
declares only `temper_web_label`. Hex downloads all eight packages, including
the exact middleware version required by the label library. The test removes
the temporary Temper sources and generated projects before compiling the
consumer offline. It checks the bundled Plug notice, starts the upload
service and serves a query through the generated connection functions.
The request `/?label=hello+%26+world` returns `hello &amp; world` after
query decoding and HTML escaping across the package boundary.
The consumer records that response and a rejection through the label
library. The installed policy reports two responses, the validator reports
one rejection and the initial snapshot still reports zero rejections.

Telemetry's Hex package selects Rebar3 even though its unpacked source
tree also supports Mix. For offline runs cache the
[Rebar3 executable](https://builds.hex.pm/installs/1.15.0-rc.0/rebar3-3.22.0)
as `rebar3-3.22.0`. The verifier checks the digest before use. The registry,
its signing key and the synthetic metadata exist only in the temporary
test directory. The check never publishes a package.

## Upstream tests

The third command downloads Plug v1.18.1 from GitHub with curl and
checks the archive using sha256sum before extracting it with tar.
For a local checkout, run `./upstream.sh /path/to/plug`. Both paths
verify the source digest of all 31 test files, the connection, status, HTML, cookie, query, session store and
utility modules and the ExUnit helper.
The Hex package alone lacks these files.

The runner checks that its suite list exactly matches the checkout’s
`test/**/*_test.exs` files. It compiles the assertions in separate Elixir
processes. One uses Plug directly. The other redirects imports and
middleware aliases to generated modules. It checks the BEAM import
tables for the expected targets, requires the stated counts and fails
on a skipped, excluded or failing test. All other calls still use Plug.
The full `verify.sh` run adds a third process using the packaged native
connection build. It redirects constructors, imports, generated marker
and parser exception aliases, the upload struct and the connection name
in header diagnostics. It reads BEAMs from the Mix application and rejects
direct calls to upstream Conn, Test, Router, Builder, Parsers, Upload or
Session in the application and compiled test modules. Dynamic calls and
other host dependencies remain outside that check.

The replacement process loads the generated `:plug` application and verifies
that its modules come from the same directory as `Temper.Middleware`.
It leaves the generated status table in place. The consumer supplies the
upstream test settings for 418 and 998 at compile time. The same fixture
preparation and extracted doctests apply in this process. The test source
continues to call the original `Plug.*` names.

All four runs schedule the upload suite synchronously. Its shutdown test calls
the shared termination callback, which can delete multipart files while
another suite is opening them. Worker processes inside the ownership tests
still run concurrently.

| Plug 1.18.1 source | Passing on each target | Selection |
| --- | ---: | --- |
| plug_test.exs | 6 | All run and forward tests |
| head_test.exs | 3 | All tests |
| method_override_test.exs | 8 | All tests |
| request_id_test.exs | 7 | All tests |
| rewrite_on_test.exs | 13 | All tests |
| basic_auth_test.exs | 10 | All parsing, encoding, authentication and challenge tests |
| ssl_test.exs | 35 | Configuration, HSTS, forwarded headers and redirects |
| telemetry_test.exs | 5 | All tests including the crashing pipeline |
| debugger_test.exs | 36 | All tests including editor links, source windows and signed actions |
| error_handler_test.exs | 5 | All tests including the invalid callback warning |
| logger_test.exs | 5 | All tests including the Builder halt case |
| html_test.exs | 8 | Both tests and all six doctests |
| csrf_protection_test.exs | 27 | All tests including host checks, failure modes and session lifecycle |
| conn_test.exs | 135 | All cases, including inspection and unfetched fields on generated test connections |
| adapters/test/conn_test.exs | 18 | All test adapter cases, including setup, metadata and mailbox assertions |
| parsers/json_test.exs | 16 | All JSON decoder, reader, nesting and error tests |
| parsers_test.exs | 32 | All dispatcher tests, including fallthrough, pass rules and multipart uploads with the generated parser |
| static_test.exs | 45 | All file selection, cache, encoding, range, header and pipeline tests |
| builder_test.exs | 7 | All pipeline order, initialization, override, halt and error tests |
| router_test.exs | 51 | All route, forwarding, dispatch, error and telemetry tests |
| router/utils_test.exs | 25 | All 15 tests and ten doctests including quoted match patterns |
| upload_test.exs | 4 | All ownership transfer, process exit and termination tests |
| session/cookie_test.exs | 20 | All store tests, including rotation and serializers |
| session/ets_test.exs | 4 | All store tests |
| session_test.exs | 15 | All 13 middleware tests and both Plug.Session.Store doctests |
| conn/adapter_test.exs | 1 | Complete adapter constructor test |
| conn/cookies_test.exs | 16 | All 13 tests and three doctests |
| conn/utils_test.exs | 41 | All doctests for media types, content types, parameters, tokens and lists |
| conn/query_test.exs | 29 | All 15 tests and 14 doctests |
| conn/wrapper_error_test.exs | 2 | All tests including throw and exit |
| conn/status_test.exs | 12 | All tests with Plug's test configuration |

Each target runs the same 565 tests and 76 doctests. These are separate
from the 220 local comparisons.
The query suite's `decode_pair` group calls its own helper built from the
streaming API. Two local tests exercise the deprecated
`Plug.Conn.Query.decode_pair/2` directly. The
connection suite redirects the adapter module name in inspection and
upgrade error expectations. In the default build Plug provides the connection struct,
its Inspect implementation and the default unfetched fields. The connection, session and
test adapter suites import the generated test client. Other suites may still
use Plug.Test during setup.

## Whole-package byte comparison

[The checked matrix](PACKAGE_BEAM.md) covers all 60 modules in the
checksum-verified Plug 1.18.1 Hex package. Run `./verify.sh` for the
integration tests and the comparison. To repeat just the byte check from
this directory, provide an unpacked Hex package and a Mix build directory
whose `lib` contains compiled `mime`, `plug_crypto` and `telemetry` apps.

```sh
work=$(mktemp -d)
elixir native_parser_profile.exs "$work/replacement" replacement
temper build -w "$work/replacement" -b elixir
./compare_package.sh /path/to/unpacked/plug "$work/replacement" /path/to/build/lib
```

[The script](compare_package.sh) exposes only those three dependencies
and starts fresh compilers twice per implementation and profile. It
compiles the upstream multipart module with `erlc` before compiling
each library with `elixirc`. The upstream legacy adapter warns about
the absent optional Cowboy dependency. Generated code must compile
without warnings. Both packages use the original module names and
retain their own source paths and line positions.

* Full uses `ERL_COMPILER_OPTIONS=deterministic`.
* Lean uses `ERL_COMPILER_OPTIONS='[deterministic,no_line_info]'` and
  `elixirc --no-docs --no-debug-info`.

[The checker](package_beam.exs) rejects unstable files, including the
sixteen extra generated modules. It checks the 362 upstream public exports
and compares the matrix with the committed version. Review any change
under the pinned CI toolchain before appending `--write` to the command
and inspecting the resulting Git diff.

Of 60 modules, 18 match byte for byte in lean builds and none in full
builds. One additional lean module, the `Plug.Exception` protocol, differs
only in its retained `Dbgi` chunk and matches after `:beam_lib.strip/1`.
The other 41 have different `Code` chunks. Even identical instructions can
refer to different literals and imports, so behavior needs its own tests.

For example, `Plug.Conn.Status` had equal instructions but a different
order of inferred clauses in the Elixir checker chunk (`ExCk`). Iterating
the default and custom maps directly preserves the upstream order and
produces an exact lean match. Full builds still differ in documentation,
debug information and line numbers.

## Comparing upstream BEAM files

After testing behavior, `./verify.sh` runs [a separate comparison](compare_upstream_beam.exs)
using the same checksum-verified Plug 1.18.1 source. Each build profile
runs in a fresh VM and compiles every module twice per implementation
under the same filename with deterministic compilation. The generated
outer module loses its `Temper.` prefix so the module names agree.
The comparison preserves dependency references, function bodies and
source lines. The first profile retains docs, debug info and line numbers.

The check fails on unstable output or differing public exports. It reports
full byte equality, equality after `:beam_lib.strip/1`, and individual
chunk differences. The `Code` chunk includes indices into other tables.
Changing the string returned by a clause can change the literal table
while leaving the instructions identical. For files with several top-level
modules, the runner slices the original text using the Elixir parser's
source positions and preserves the starting line. For nested exceptions,
it compiles the enclosing source intact and selects each nested module
from the compiler output. With metadata enabled,
CI requires exact bytes for `Plug.Router.InvalidSpecError` and `Plug.UploadError`.
For the other five exceptions and `Plug.Head`, only the `Dbgi`, `Docs` and
`Line` chunks may differ.

| Module | Upstream bytes | Generated bytes | Exact | Stripped | Code | Debug info |
| --- | ---: | ---: | --- | --- | --- | --- |
| Plug.Application | 2332 | 2352 | Different | Different | Equal | Different |
| Plug.Head | 3324 | 3260 | Different | Different | Equal | Different |
| Plug.Conn.Unfetched | 5208 | 4356 | Different | Different | Different | Different |
| Plug.MethodOverride | 5400 | 7232 | Different | Different | Different | Different |
| Plug.HTML | 3924 | 3876 | Different | Different | Different | Different |
| Plug.BasicAuth | 8932 | 7116 | Different | Different | Different | Different |
| Plug.BadRequestError | 3332 | 3284 | Different | Different | Equal | Different |
| Plug.TimeoutError | 3280 | 3248 | Different | Different | Equal | Different |
| Plug.CSRFProtection.InvalidCSRFTokenError | 3604 | 3576 | Different | Different | Equal | Different |
| Plug.CSRFProtection.InvalidCrossOriginRequestError | 3636 | 3580 | Different | Different | Equal | Different |
| Plug.UploadError | 3100 | 3100 | Equal | Equal | Equal | Equal |
| Plug.Router.InvalidSpecError | 3200 | 3200 | Equal | Equal | Equal | Equal |
| Plug.Router.MalformedURIError | 3272 | 3268 | Different | Different | Equal | Different |

The second profile uses `ERL_COMPILER_OPTIONS='[deterministic,no_line_info]'`
with `docs: false` and `debug_info: false`. It compares compiler output
directly. No chunks are removed after compilation for the exact check.
CI requires byte equality for `Plug.Head` and all seven exceptions in this profile.

| Module | Upstream bytes | Generated bytes | Exact |
| --- | ---: | ---: | --- |
| Plug.Application | 1320 | 1332 | Different |
| Plug.Head | 2316 | 2316 | Equal |
| Plug.Conn.Unfetched | 3076 | 2708 | Different |
| Plug.MethodOverride | 3272 | 5648 | Different |
| Plug.HTML | 1880 | 2080 | Different |
| Plug.BasicAuth | 4504 | 4372 | Different |
| Plug.BadRequestError | 2092 | 2092 | Equal |
| Plug.TimeoutError | 2072 | 2072 | Equal |
| Plug.CSRFProtection.InvalidCSRFTokenError | 2236 | 2236 | Equal |
| Plug.CSRFProtection.InvalidCrossOriginRequestError | 2244 | 2244 | Equal |
| Plug.UploadError | 1996 | 1996 | Equal |
| Plug.Router.InvalidSpecError | 2036 | 2036 | Equal |
| Plug.Router.MalformedURIError | 2080 | 2080 | Equal |

These measurements use Elixir 1.18.3 and OTP 27. Sizes cover the individual
modules only. The application has matching instructions in both profiles.
Its atom and literal tables still refer to `Temper.Plug.Keys` and
`Temper.Plug.Upload`, so the complete bytes differ. Generated modules can call portable functions in a separate
BEAM file. For example, `Temper.Plug.Conn.Unfetched` calls the portable
formatter while upstream Plug formats the error locally. The table measures neither the total application size nor
runtime performance.

### Unfetched callback comparison

The focused comparison prints byte counts for the code, import, literal
and local function tables. It also disassembles the four Access functions.
These are the lean profile results on the pinned toolchain.

| Implementation | Code | ImpT | LitT | LocT | Whole file |
| --- | ---: | ---: | ---: | ---: | ---: |
| Plug 1.18.1 | 686 | 88 | 275 | 64 | 3,076 |
| Previous template | 511 | 124 | 186 | 52 | 2,708 |
| Generated Access binding | 508 | 112 | 211 | 52 | 2,708 |

Each implementation has eight disassembled instructions in `fetch/2`
and `pop/2` and nine in `get/3` and `get_and_update/3`. Equal counts
do not imply equal operands. Plug passes a function and arity tuple to a
private helper and formats hints locally. The generated callbacks pass
operation strings to a helper that calls the Temper formatter.
This removes an atom conversion and adds string literals. The size of
the separately compiled formatter is outside this measurement.

### Unfetched formatter benchmark

The formatter now selects the hint before building the final error string.
This avoids copying a complete message prefix when a hint is present.
The [benchmark](unfetched_benchmark.exs) compiles each generated formatter
twice in isolation with the same module and virtual file name. It checks
the resulting bytes for repeatability and compares output across versions.
The figures below are median process reductions across seven samples of
20,000 calls on Elixir 1.18.3 and OTP 27. They include loop overhead and
exclude key inspection, exception handling and HTTP processing.

| Key bytes | Aspect | Before | Hint first |
| ---: | --- | ---: | ---: |
| 3 | `:cookies` | 60,391 | 60,399 |
| 3 | `:params` | 60,393 | 60,143 |
| 3 | `"cookies"` | 60,210 | 60,145 |
| 1,024 | `:cookies` | 100,384 | 80,405 |
| 1,024 | `:params` | 100,386 | 80,223 |
| 1,024 | `"cookies"` | 80,143 | 80,150 |

The isolated lean formatter shrank from 1,500 to 1,472 bytes. The Access
module stayed at 2,708 bytes. As an experiment the benchmark also embeds
the generated body in an anonymous function at the call site. It checks
the messages for all four operations and seven aspects. That variant
increased the marker to 3,208 bytes before the change and 3,180 bytes
afterwards. The public formatter must remain available in both builds,
so the backend keeps the remote call. The whole-package parity totals
are unchanged.

Run from this directory with the baseline commit available locally.

```sh
work=$(mktemp -d)
for side in before current; do
  dir="$work/$side"
  mkdir -p "$dir/src"
  cp src/config.temper.md "$dir/src/"
  if [ "$side" = before ]; then
    git show b3fd8f1:crates/temper-be-elixir/examples/plug/src/unfetched.temper > "$dir/src/unfetched.temper"
  else
    cp src/unfetched.temper "$dir/src/"
  fi
  echo '[{"kind":"unfetched","module":"Temper.Plug.Conn.Unfetched","function":"unfetchedMessage"}]' > "$dir/src/elixir.bindings.json"
  temper build -w "$dir" -b elixir
done
ERL_COMPILER_OPTIONS='[deterministic,no_line_info]' elixir unfetched_benchmark.exs "$work/before" "$work/current"
```

## Matching a connection field

The [Temper function](src/middleware.temper) returns the original method
when the literal test fails.

```temper
export let head(method: String): String {
  if (method == "HEAD") { "GET" } else { method }
}
```

The binding reads and updates the same field. The compiler can match
that field directly and preserve the whole connection on a miss.

```elixir
def call(%Plug.Conn{method: "HEAD"} = conn, []), do: %{conn | method: "GET"}
def call(conn, []), do: conn
```

The portable function remains available to other callers. The optimization
requires one string input, a literal equality against that parameter, a
literal replacement and a fallback returning the parameter unchanged.
Additional statements, computed results and updates to another field keep
the policy call.

With one extra body parameter, the compiler can still skip the call on
a miss. It accepts either argument order and checks that the comparison
and the identity branch refer to the parameter representing the updated
field. The comparison can be negated. A side effect before the test or
in the identity branch prevents this optimization.

The first branch of `methodOverride` returns `method` unchanged when
`method != "POST"`. The generated callback matches the positive case
before validating the body value.

```elixir
def call(%Plug.Conn{method: "POST", body_params: %kind{}} = conn, []) when kind in [Plug.Conn.Unfetched, Temper.Plug.Conn.Unfetched], do: conn
def call(%Plug.Conn{method: "POST", body_params: params} = conn, []) do
  case params["_method"] do
    value when is_binary(value) ->
      if String.valid?(value), do: %{conn | method: Temper.Middleware.method_override(conn.method, value)}, else: conn
    _ -> conn
  end
end
def call(%Plug.Conn{} = conn, []), do: conn
```

A body parameter can come from a struct that implements Access. Reading
`params["_method"]` invokes its fetch callback exactly once. GET and
unfetched fields skip the lookup entirely. A list with a binary key or a
struct without Access raises the same error as upstream. The fallback
requires a connection for this binding. Plug.Head retains its unrestricted
fallback. The portable function still owns ASCII case folding and the
allowed verbs. The upstream harness checks that the callback calls it.

## Streaming multipart bodies

The generated reader calls `Temper.Plug.Multipart.parse_body/2`. The
[Temper policy](src/multipart_body.temper) chooses which search to run.
The [Elixir binding](../../src/multipart_body.ex) matches binary prefixes
and passes nullable 64-bit byte offsets into the policy. No UTF-8 decoding
or conversion to lists is required.

An immediate boundary returns `:done`. A delimiter after a body consumes
only the CRLF before the boundary. The next header read receives the two
dashes and boundary. If a full delimiter is absent, a partial one can begin
at most `byte_size(boundary) + 3` bytes before the end of the current chunk.
The scanner retains everything from the first carriage return in that
window and releases the earlier bytes.

```elixir
iex> Temper.Plug.Multipart.parse_body(<<255, 13, 10, 45, 45, 97, 98>>, "abc")
{:ok, <<255>>, "\r\n--ab"}
iex> Temper.Plug.Multipart.parse_body("\r\n--abc--", "abc")
{:done, "", "--abc--"}
```

[Mix comparisons](multipart_body_cases.exs) cover all 21,844 combinations
of four boundaries and streams of zero through six bytes drawn from CR,
LF, dash and 0xFF. Separate cases resume at every split of sixteen fixtures
and exercise a 1 MiB binary. The upstream harness checks the reader's
compiled import and direct binary searches. The compiler emits the Temper
policy as a private function in the scanner when its operations are local
and each signed arithmetic intermediate fits Int64 for binary lengths.
The public function retains signed wraparound. Policies calling external
helpers or requiring unchecked bounds keep the ordinary module call.

### Streaming multipart headers

The [Temper policy](src/multipart_headers.temper) distinguishes a leading
boundary from one found after a preamble. If the leading boundary matches
but the fields are incomplete, `:more` tells the caller to keep the whole
chunk. After a preamble, the scanner can instead return the suffix after
the delimiter. Temper calls the search and split callbacks only as needed.
All offsets are 64-bit byte counts.

The [Elixir binding](../../src/multipart_headers.ex) reads binary fields,
lowercases ASCII names, unfolds continuation lines and returns duplicates
in reverse wire order. The remaining body stays binary throughout.

```elixir
iex> Temper.Plug.Multipart.parse_headers("--b\r\nKey: val\r\n ue\r\n\r\nbytes", "b")
{:ok, [{"key", "value"}], "bytes"}
iex> Temper.Plug.Multipart.parse_headers("--b--tail", "b")
{:done, "tail"}
```

[Mix comparisons](multipart_header_cases.exs) split 48 inputs at every
byte and retry incomplete scans with the retained data. They also cover
all 256 byte values in names and values, malformed fields and a 192 KiB
folded value. The two scanner bindings work without Plug.

### Multipart construction

The [Temper framing function](src/multipart_builder.temper) maps each
header pair to four items in wire order. Its generic element type keeps
binary names, values and boundaries opaque. Only framing literals use
Temper strings. The generated Elixir uses `Enum.map/2` without mutable
state. The [binding](../../src/multipart_builder.ex) folds the rows into
one nested list with a trailing blank line.

```elixir
iex> Temper.Plug.Multipart.first_part("b", [{"X", <<255>>}])
["--", "b", "\r\n", ["X", ": ", <<255>>, "\r\n", "\r\n"]]
iex> Temper.Plug.Multipart.close("b")
["\r\n--", "b", "--"]
```

The `multipart_builder` binding checks the frame function and the
`boundary` policy. Temper requests 48 random bytes. OTP supplies the
bytes and Elixir encodes them with standard Base64. A standalone Mix
project declares `:crypto` and needs no Hex dependency for these functions.

[Mix checks](multipart_builder_cases.exs) compare exact iodata and encoded
bytes with Plug, including a 4,096-field case. Each random boundary must
decode to 48 bytes and encode back to the original string. Both parsers
read the same generated message. CI also builds and parses a message
without Plug on the code path. All ten `:plug_multipart` exports now
have generated equivalents in both profiles.

### Multipart content headers and form data

The [Temper policies](src/multipart_content.temper) locate media tokens,
scan parameter ranges with 64-bit byte offsets and distinguish fields from
files. The [Elixir binding](../../src/multipart_content.ex) reads bytes,
slices binaries, folds only ASCII letters and unescapes quoted values.
A list of pairs preserves order and duplicate names. The first matching
name and filename win. The lower-level `form_data/1` treats an empty
filename as a file. The higher-level `Plug.Parsers.MULTIPART` skips it.

```elixir
iex> Temper.Plug.Multipart.parse_content_type("TEXT/Plain; X=one; x=two")
{"text", "plain", [{"x", "one"}, {"x", "two"}]}
iex> Temper.Plug.Multipart.form_data([{"content-disposition", "form-data;name=x;filename="}])
{:file, "x", "", "text/plain", "7bit"}
```

The `multipart_content` binding validates the signatures named by
`function`, `parameter` and `form`. [Mix checks](multipart_content_cases.exs)
cover all byte values, malformed inputs, long values and duplicate keys.
After building the example, run `elixir multipart_differential.exs` from
this directory for [40,000 seeded comparisons](multipart_differential.exs)
against Plug 1.18.1. The comparison checks return terms, exception classes
and unmatched values for match errors. Stack traces are implementation
specific.

### Multipart body benchmark

Run `elixir benchmark.exs --multipart-only` with Plug 1.18.1 available.
The benchmark compares exact return values and alternates the execution
order. These are median BEAM reductions per call over nine samples of
20,000 calls on Elixir 1.18.3 and OTP 27 with two schedulers. Inputs are
built outside the measured loop. Each body contains 1,024 bytes plus any
delimiter fragment. The immediate case starts at the boundary.

| Input | Plug | Before | With inline policy |
| --- | ---: | ---: | ---: |
| Immediate boundary | 4.01 | 5.03 | 4.01 |
| Whole chunk | 18.03 | 29.07 | 22.03 |
| Partial delimiter | 18.05 | 30.09 | 23.05 |
| Complete delimiter | 18.04 | 23.06 | 21.04 |

These measurements exclude adapter reads and file writes. Repeating
the reader benchmark with the inline policy at `1eab8c8` used 20,137
reductions and 31,840 heap words for the 256-byte chunk case.

### Multipart reader benchmark

After building the [host Mix consumer](#mix-and-pinned-integration-checks)
with a retained `MIX_BUILD_PATH`, run the following in this directory.

```sh
ERL_FLAGS="+S 2:2" ERL_LIBS="$MIX_BUILD_PATH/lib" elixir multipart_reader_benchmark.exs
```

The [benchmark](multipart_reader_benchmark.exs) starts with a parsed
boundary and a synthetic adapter carrying 256 KiB of binary data. The
whole case includes the delimiter in one read. Fragmented cases read
the delimiter separately. Prefix cases append a carriage return to each
chunk so each refill must preserve a possible delimiter. The last carriage
return starts the delimiter. The benchmark checks the bytes, buffered
remainder, read count, options and returned connection against Plug 1.18.1.

Each cell shows **reductions / allocated heap words** per body, rounded.
Reductions use the median of seven alternating samples of 32 reads of
the whole body. A separate 32-body pass uses OTP 27 `:call_memory` tracing.
Heap words exclude off-heap binary storage. Elixir 1.18.3 ran with two
schedulers. The baseline used commit `d041465` and the new reader used
`28d0de9`. Wall times varied with concurrent builds.

| Chunk | Plug | Before | Specialized |
| --- | ---: | ---: | ---: |
| Whole | 3,555 / 145 | 3,555 / 128 | 3,554 / 116 |
| 64 KiB | 3,597 / 261 | 3,990 / 420 | 3,632 / 352 |
| 64 KiB + prefix | 3,981 / 362 | 4,026 / 496 | 4,006 / 459 |
| 4 KiB | 4,454 / 2,121 | 5,934 / 4,861 | 5,162 / 4,012 |
| 4 KiB + prefix | 4,872 / 3,720 | 6,105 / 6,141 | 5,752 / 5,804 |
| 256 bytes | 17,148 / 31,882 | 36,904 / 75,898 | 30,413 / 62,568 |
| 256 bytes + prefix | 20,410 / 57,476 | 45,409 / 96,387 | 37,027 / 91,240 |

A prototype that counted bytes separately and flattened reversed iodata
allocated more heap words on all six fragmented inputs. The reader keeps
binary append. The largest remaining gap is frequent small reads. The
[scanner measurement](#multipart-body-benchmark) isolates work repeated
for each chunk.

### Multipart header benchmark

The same command measures header parsing separately. The folded case
uses two fields with the same name, a continuation line and a binary
value. The preamble adds 1,024 bytes and CRLF before that message.

| Input | Plug reductions | Generated reductions |
| --- | ---: | ---: |
| Closing boundary | 4.02 | 14.08 |
| Incomplete field | 5.02 | 14.07 |
| Folded fields | 30.08 | 42.22 |
| Preamble and folded fields | 59.18 | 72.24 |

The largest relative cost appears on a closing boundary. Plug handles
that case in a single pattern match. The generated scanner calls the
Temper policy, checks the closing marker and invokes a result callback.
Any specialization must still respect the supplied policy and avoid
searching the remainder after a closing marker.

## Optional Cowboy transport

The [binding manifest](src/elixir.bindings.json) uses `optional_delegate`
to generate five definitions with eight public arities. Each entry names an
external `target`, a function `name` and unique `params`. Setting
`default_options` defaults the last parameter to `[]`. The compiler reserves
both arities. Setting `deprecated` emits the replacement call in the docs.

The generated function checks `Code.ensure_loaded?(Plug.Cowboy)` at call
time. If the package is missing, [missingCowboy](src/cowboy.temper) returns
a checked `Pair<String, String>` containing the warning and exit reason.
Otherwise the wrapper calls the target directly. This preserves the
`UndefinedFunctionError` from legacy `child_spec/3` and `child_spec/4` calls
against plug_cowboy 2.7.4, which only provides `child_spec/1`.

The host and namespaced native Mix consumers check the missing package and load a test module to
compare every call against Plug. In a separate VM, [three transport tests](cowboy_http.exs)
use the pinned Cowboy packages and the host connection profile. Each adapter
starts a listener on an ephemeral loopback port. A form POST passes through
the generated parser and router, returns `201` with decoded fields, and an
unmatched request returns `404`. The suite also checks shutdown and child
specs. HTTPS repeats both requests with an ephemeral OTP test CA and a
localhost certificate. The client verifies the peer and hostname. Cowboy
still expects the host connection struct on both sides of the handler.

A [separate VM](cowboy_native.exs) compiles the pinned plug_cowboy source
against the native package. The test redirects the Elixir aliases for
`Plug.Conn` and its submodules, `Plug.SSL` and `Plug.Exception` to their
generated peers. It rejects compiler diagnostics, checks the adapter
behaviour and the actual request struct, then runs the same three checks.
This establishes source compatibility for the namespaced build.

The [replacement test](cowboy_replacement.exs) runs in its own VM. It loads
the original Cowboy BEAMs compiled against upstream Plug and checks their
paths. The generated `Plug.Conn` has the identity required by Cowboy's
handler. The router leaves the 201 response in `:set` so the handler must
call the generated `send_resp/1`. It also sends a 400 response using a
query exception and a 404 response for a missing route. The HTTP and
verified HTTPS tests also send a form POST with `_method=pAtCh`. The
[router](cowboy_router.ex) parses it, changes the method before matching
and returns `PATCH:42:edited` from the PATCH route. Both listeners shut
down after the requests.

### JSON requests over Cowboy

The [test application](cowboy_router.ex) accepts JSON, URL-encoded forms and multipart uploads.
Its parser error handler uses `Plug.Exception.status/1` to choose a status,
returns that number in a JSON error object and halts. The response format
is an application choice. The [client](cowboy_http.exs) checks status,
content type, byte length and decoded JSON on every response.

Each connection sends the following nine POST requests to
`/json/a%2Fb?id=query&value=default` in order. Successful responses show
the decoded route ID `a/b` and retain the query default unless the body
overrides it.

| Input | Expected outcome |
| --- | --- |
| JSON object with conflicting ID, Unicode and a mixed list | 200 with route ID, body value and list |
| Vendor JSON array | 200 with the array under `_json` |
| Truncated object | 400 |
| JSON with charset parameter | 200 with a boolean false overriding the query |
| Invalid UTF-8 in a vendor JSON string | 400 |
| JSON null | 200 with null under `_json` |
| Empty text/plain request | 415 |
| Empty application/json request | 200 with only route and query values |
| Nested vendor JSON object | 200 with the nested value intact |

### Typed subscriptions over Cowboy

Each connection then posts twelve requests to `/subscriptions?_json=ignore`.
The [router](cowboy_router.ex) reads only the parsed body, so a query
parameter cannot stand in for decoder output. Plug wraps the decoder's
encoded string in `_json`. The handler returns it directly as JSON.

Both replacement builds use [Temper’s generated Subscription adapter](src/subscription.temper).
All three fields are required. The reference app uses Elixir's
`JSON.decode/3` with an object callback that keeps the final value for
a repeated key, matching Temper. Elixir's default decoder kept the first
value in the duplicate-key probe. The generic JSON route is unchanged.

| Input | Expected response |
| --- | --- |
| Unicode, repeated topics, false alerts, a null alias and an extra field | 200 with ordered topics, false and null intact, omitting the extra field |
| Null topic | 422 |
| Vendor JSON, empty lists and null alerts | 200 |
| Missing alerts, numeric alerts, numeric alias, top-level null | 422 for each |
| Truncated JSON | 400 |
| Empty JSON body | 422 because Plug skips the decoder and the required fields are absent |
| Empty text/plain body | 415 |
| Duplicate alerts, first false then true | 200 with true |
| Valid JSON after the errors | 200 with the expected fields |

The client checks the JSON error object, status, content type, length,
request ID and telemetry for failures. The 216 subscription responses
across three builds are included in the parser totals below.

### Calendar dates over Cowboy

The next twelve POST requests exercise `/anniversaries`. The router
takes `start` and `asOf` from JSON body parameters. A competing query
value for `start` cannot override them. The [Temper handler](src/anniversary.temper)
accepts canonical `YYYY-MM-DD` dates, including year zero. The router
matches two native Elixir `%Date{}` values before encoding the response.
The upstream reference uses Elixir's ISO parser directly.

A request with `{"start":"2020-02-29","asOf":"2021-02-28"}` returns
200 with the following JSON fields.

```json
{"start":"2020-02-29","asOf":"2021-02-28","weekday":6,"years":0}
```

March 1 raises the year count to one. The reverse interval returns
negative two. Tests also cover a two-digit year padded with zeroes,
year zero, the leap centuries 2000 and 2400, and a successful request
after failures. Invalid leap days in 1900 and 2100, a short month,
a timestamp and a null start each return 422. The 216 calendar exchanges
across the three builds are included in the totals below.

### Multipart uploads over Cowboy

On the same socket the client sends six multipart requests to
`/upload/42?id=query&keep=yes`. The handler reads the temporary file
during the request and returns its name, content type and complete data
encoded as Base64. Only this small test application echoes the file.
The client checks all fields, including the decoded route ID and retained
query value, without relying on a particular temporary path.

| Input | Expected outcome |
| --- | --- |
| Repeated tags and a conflicting form ID | Tags in order, including π, with the route ID taking precedence |
| Binary file between repeated tags | All bytes preserved, including an incomplete delimiter |
| Named zero-byte file | Upload metadata and empty data |
| Invalid UTF-8 in a text field | 400 followed by a successful upload on the same connection |
| 24 KiB file with a UTF-8 extended filename | Decoded π.bin name, all 256 byte values repeated 96 times and both trailing tags |
| Empty filename | No file parameter and the caption intact |

A final JSON request to `/json/after` returns only its own route ID.

### Upload ranges over Cowboy

Next, twenty requests to `POST /ranges` send octet-stream bodies.
[Temper](src/range.temper) advances an opaque adapter cursor and counts
each chunk, including the final one. Only the latest connection and the
byte count survive a read. The reference counts bytes with a recursive
Elixir function and parses Content-Range independently with Regex.

This example endpoint validates a window without storing the payload.
Its 32 KiB limit is an application choice. Temper checks each chunk
against the remaining allowance before adding, so the counter cannot
wrap. After exceeding the limit, the loop still drains this request
before replying with 413. Oversize takes precedence over a missing
header. A valid one-byte request then succeeds on the same socket.

| Content-Range | Body | Response |
| --- | --- | --- |
| `bytes 0-2/9` | Three bytes including 0 and 255 | 200 with first 0, last 2, total 9 and size 3 |
| `bytes 3-6/*` | 🌍 | 200 with first 3, last 6, null total and size 4 |
| `bytes 0-0/*` | 🌍 | 422 because the window covers one byte |
| `bytes 07-08/9` | ok | 200 with first 7 and last 8 after prior errors |

Missing or duplicate headers, other units, reversed bounds, a total
equal to the last offset, an empty body and values above the signed
32-bit limit return 422 with `{"error":422}`.

Six requests per connection pause after 8,192 bytes. The client waits
for a 103 Early Hints response from the first partial read before sending
the tail. This forces multiple reads even if the transport buffers data.

| Body size in bytes | Expected result |
| --- | --- |
| 8,193 and 32,767 | 200 with complete byte count |
| 32,768 | 200 for matching bounds and 422 for a one-byte mismatch |
| 32,769 and 49,153 | 413 with and without a Content-Range header |

The HTTP/2 client tracks connection credit across successive streams,
including WINDOW_UPDATE frames received while reading response headers
and data. Each request fits Cowboy's initial stream window. Across all
builds, the 360 range responses include 108 staged uploads. Their 108
interim responses are counted separately from final parser responses.

A separate adapter test returns two bytes followed by a timeout or closed
read. It checks the 408 or 400 JSON response and requires the response
callback to receive the adapter state from the first read. A closed
socket cannot reliably deliver a response, so these are in-process checks.

### Deployment tags over Cowboy

The next eight requests POST JSON to `/releases?tag=other`. Only the
body supplies the deployment tag. The [Temper parser](src/release.temper)
returns ordered pairs so clients can observe field order directly.
For example, `{"tag":"web@1.2.3+004"}` returns 200 with this payload.

```json
[["service","web"],["version","1.2.3"],["build","004"]]
```

The missing channel leaves no placeholder. The build stays a string.
A channel such as `-rc` appears between version and build when present.
This application accepts lowercase service and channel names, three
numeric version components and an optional numeric build. Empty suffixes,
a channel after a build and a null tag return 422. A fully populated tag
then succeeds on the same connection. The reference derives these pairs
from positional captures in Elixir.

### URL-encoded forms over Cowboy

Each connection ends with 24 POST requests to `/forms/a%2Fb`. The
router returns the effective HTTP method and four separate maps for
the query, body, path and merged parameters. The checks cover the full
response, including the fields that lose a conflict in the merged map.

For example, send `user%5Bname%5D=Ada+Lovelace` with the query
`id=query&value=default&user%5Bkeep%5D=yes&_method=DELETE`.
The response contains these fields.

```json
{
  "method": "POST",
  "query": {"id":"query","value":"default","user":{"keep":"yes"},"_method":"DELETE"},
  "body": {"user":{"name":"Ada Lovelace"}},
  "path": {"id":"a/b"},
  "merged": {"id":"a/b","value":"default","user":{"name":"Ada Lovelace"},"_method":"DELETE"}
}
```

The merge replaces the whole nested user map. The route ID wins even
when the body supplies another ID. Only a string in the body can override
POST. Tests include mixed case, duplicate methods and a list-valued method.

| Input | Plug 1.18.1 outcome |
| --- | --- |
| `tags[]=x&tags[]=y&tags[]=x` | Ordered list with both occurrences of x |
| `lines[][sku]=a&lines[][qty]=1&lines[][sku]=b&lines[][qty]=2` | One map with sku b and qty 2 in a list |
| `a=b&a[c]=d` and the reverse | Last shape wins |
| `a%26b=a%3Db%26c` | Key `a&b` with value `a=b&c` |
| `v=%&p=%GG&short=%A` | Literal percent sequences survive |
| Invalid UTF-8 in a key, value or query | 400 |
| Query strings of 128 and 129 bytes | 200 and 414 with this route's 128-byte limit |

A final valid form returns π and 🌍 after the rejected inputs. The 432
form exchanges include fixed-length and chunked requests and HTTP/2 streams.

### Parser exchange totals

The 92 requests run on each of three connections over cleartext and
verified TLS. HTTP/1.1 uses one connection with content lengths and
another with chunked requests. HTTP/2 uses successive streams and retains
header compression state. The large upload spans multiple request and
response DATA frames.

Plug 1.18.1 and both replacement builds (precompiled and Mix-built
plug_cowboy) each run 552 exchanges. Across all builds this gives 162 initial
JSON and error cases, 216 subscription cases, 216 calendar cases, 108 multipart
cases, 18 follow-ups, 360 upload windows, 144 deployment tags and 432 forms.
Of these 1,656 requests, 1,104 use HTTP/1.1 and 552 use HTTP/2. The in-process matrix and
streaming scenarios below are counted separately.

### Request IDs over Cowboy

The 1,656 parser exchanges above also check request correlation. Each
40-request connection cycles through no ID, a client ID, a short ID and
a 200-byte client ID. TLS shifts that cycle by one place so every input,
including each 400, 415 and 422, runs with a supplied and a generated ID.
The client checks all 40 IDs are distinct on the connection.

The router runs RequestId and Telemetry before parsing. For every response
the test compares the single wire header with the connection assign and
Logger metadata captured by the request process at both start and stop.
Both events must name the same process and path. The stop status must
match the wire status. Across all three builds this checks 828 supplied IDs,
828 generated IDs and 3,312 telemetry events without adding any requests.

### Cancelling multipart uploads over Cowboy

The [client](cowboy_http.exs) starts two file parts at `/upload/pending`
and withholds the final boundary. For this route the [router](cowboy_router.ex)
uses short reads so the parser can allocate both files while the upload
is incomplete. Each run uses a private upload directory. The test checks
that the first file contains exactly `00 ff 0d 0a 2a` in hex and the second
exists with no bytes yet visible. It monitors the request process identified
by the parser start event.

| Protocol | Cancellation | Progress and recovery |
| --- | --- | --- |
| HTTP/1.1 | Close before reaching the declared content length or sending the terminal chunk | A new connection to the same listener returns 201 for a form POST |
| HTTP/2 | Send `RST_STREAM(CANCEL)` on stream 1 | A form on stream 3 returns 201 while the files exist. Stream 5 returns 201 after cleanup on the same socket |

The worker must exit with `:shutdown` without a response stop event.
The test waits for both paths to disappear before the follow-up. Across
cleartext and verified TLS on upstream Plug and the two replacement
builds, this covers 12 HTTP/1.1 disconnects, six HTTP/2 resets and 36
file removals. These interrupted requests are separate from the 1,656
completed parser exchanges.

### Catalog negotiation over Cowboy

The [Cowboy client](cowboy_http.exs) sends each of the [20 Accept
inputs](catalog_cases.exs) as a HEAD followed by a GET to
`/catalog/%CF%80`. It sends repeated Accept values as separate fields.
The [reference scorer](reference_offers.exs) uses Plug's parsers and both
replacement builds call [Temper](src/negotiate.temper). All three use the
same [response selection and rendering](catalog.ex).

Each connection carries all 40 requests. The client verifies status,
`Vary`, content type and byte length. HEAD advertises the full GET length
but carries no payload. The next response must begin with the expected
HTTP/1.1 status line or HTTP/2 stream headers. The client checks the exact
UTF-8 bytes for GET and continues after 406 responses.

| Across three builds | Connections | HEAD | GET | Of which 406 |
| --- | ---: | ---: | ---: | ---: |
| HTTP/1.1 over TCP and TLS | 6 | 120 | 120 | 72 |
| HTTP/2 over TCP and TLS | 6 | 120 | 120 | 72 |

The 480 exchanges include 144 rejections. The last GET on each connection
returns plain text, confirming successful delivery after earlier rejections.

### Conditional catalog requests

A separate connection replays the [conditional sequence](catalog_cases.exs).
The client saves the ETags it receives for JSON and plain text. The
[catalog](catalog.ex) uses a quoted media type and SHA-256 digest of the
response bytes separated by a comma. The comma belongs to the tag.
[Temper](src/negotiate.temper) scans for delimiters outside quotes and
compares the selected strong tag with either strong or weak validators.
The reference application checks the same cases with a regular expression.
These rules belong to this example's GET and HEAD routes.

| Request | Expected response |
| --- | --- |
| Same representation with a matching tag, weak tag, list member or repeated field | 304 with the saved tag, `Vary: accept` and no body |
| JSON validator with a text request, or the reverse | 200 with the selected representation's distinct tag |
| Stale validator | 200 with the current tag |
| Wildcard with an acceptable representation | 304 |
| Wildcard with only an unsupported media type | 406 without an ETag |

Each Mix consumer checks 17 GET and 17 HEAD responses against
Plug. Each Cowboy connection adds a final GET for text using the JSON
validator. Its two-byte UTF-8 body must arrive intact after HEAD. Across
three builds, HTTP/1.1 and HTTP/2, TCP and TLS, these 420 additional
responses comprise 156 successes, 240 bodyless 304s and 24 rejections.

### Competing writes over Cowboy

Two clients use separate persistent sockets to update one binary item.
The [wire test](cowboy_http.exs) pauses the second client after Cowboy
responds with `100 Continue`. The first client then commits a change
and reads it back. This puts the change between the second client's
headers and body without a sleep or a server-side test hook.

| Step | Observable result |
| --- | --- |
| Read the initial item and try missing and weak preconditions | The first client gets 428 and 412. Its next GET returns the original four bytes and tag. |
| Read on the second socket and start a conditional PUT | The second client sees the same tag, sends headers and waits after 100. |
| Replace the item on the first socket | A bodyless 204 returns a new tag. GET returns the UTF-8 bytes for `茶`. |
| Finish the pending PUT | The second client sends 20,480 bytes, gets 412 and reads back `茶` with the new tag. |
| Retry with both the old and fresh validators in separate fields | The retry returns 204. Both clients read the same new tag and all 20,480 bytes, including NUL and invalid UTF-8. |

Each pair completes seven GETs and five PUTs. Across HTTP/1.1 and HTTP/2,
cleartext and verified TLS, upstream Plug and both replacement builds,
24 sockets carry 144 final responses and 12 interim responses. The
client checks that 204 carries neither a body nor a Content-Length field.
The [adapter races](#competing-catalog-updates) separately force a
conflict after both requests have passed validation.

### Interrupted and oversized item updates

The [catalog example](catalog.ex) limits an item to 24 KiB. This is an
application setting. The [Temper reader](src/range.temper) counts every
chunk, including the final one. For buffered items it stops at the first
chunk over budget. The range endpoint uses the same loop and continues
draining after overflow. Only a complete item within budget reaches the
conditional write.

Each Mix consumer checks seven exchanges against Plug. The client reads
the initial item, tries 24,577 and 49,152 bytes, and reads the original
bytes and tag after each 413. A 24,576-byte PUT succeeds with 204, and
the final GET must return the full binary.

The [Cowboy client](cowboy_http.exs) sends 8 KiB of a declared 24 KiB
PUT. A 103 response confirms a partial read before a second client checks
the original bytes and ETag. The writer disconnects on HTTP/1.1 or resets
the stream on HTTP/2. The test waits for request process termination and
checks the stored value again. A new HTTP/2 stream also reads the original
item on the connection that carried the reset.

The writer then uses a new connection for a one-byte overflow and an
exact-limit retry. The reader verifies that the 413 left the item intact.
Both clients verify the full replacement and its new tag after 204.

| Across three builds and both transports | Aborted PUTs | Interim 103s | Completed responses |
| --- | ---: | ---: | ---: |
| HTTP/1.1 | 6 | 6 | 48 |
| HTTP/2 | 6 | 6 | 54 |

### Proxy redirects over Cowboy

The [loopback router](cowboy_router.ex) models four SSL policies on
separate mounts. The `/edge` route enables forwarded host, scheme, port
and client IP rewrites. The `/fixed` and `/quiet` routes accept only
forwarded host, scheme and port. The `/direct` route ignores all four.
The test client plays the trusted proxy. Production deployments
must restrict access to trusted proxies and strip untrusted forwarded
headers before adding their own.

The [client](cowboy_http.exs) sends 80 requests on each connection.
For GET, HEAD, POST and PATCH it sends a forwarded HTTP request, checks
the redirect, then sends the HTTPS version on the same connection.
Both paths retain their trailing slash or encoded slash and repeated
query keys. POST and PATCH have empty request bodies.

| Input | Observed result |
| --- | --- |
| Forwarded HTTP with port 8080 | GET and HEAD get 301, POST and PATCH get 307. Location uses the public host without port 8080. No HSTS or mount headers. |
| Forwarded HTTPS | The mounted handler sees the public URL and first client IP. HSTS includes subdomains. HEAD reports the length of the suppressed response and sends no body. |
| Forwarded port 8443 or invalid port | The URL includes 8443 or falls back to the default HTTPS port. |
| Direct request with misleading forwarded values | HTTP redirects to localhost. TLS reports the loopback peer and localhost URL with the direct HSTS policy. |

A secure follow-up checks that the direct request did not affect
the next response. Plug 1.18.1 and the two replacement builds run over
HTTP/1.1 and HTTP/2, cleartext and TLS. The **960 exchanges on 12
connections** include 312 redirects and 648 mounted responses.

The [shared forwarding cases](proxy_inputs.exs) exercise GET and HEAD.
They pin how Plug 1.18.1 treats values after the adapter reads them.

| Forwarded input | Plug.Test | Cowboy on HTTP/1.1 and HTTP/2 |
| --- | --- | --- |
| One X-Forwarded-For field with IPv6 followed by IPv4 | First IPv6 address | First IPv6 address |
| Same addresses in separate fields | Original peer | First IPv6 address |
| Invalid first address or bracketed IPv6 with a port | Original peer | Original peer |
| Two X-Forwarded-Host fields | Original host | Both names joined by a comma and space |
| Multiple ports or protocols, combined or repeated | Original port or scheme | Original port or scheme |
| Uppercase HTTPS | Original scheme | Original scheme |

The combined host appears verbatim in the computed URL. This is a
compatibility observation, and the client never navigates to that URL.
Configure the trusted proxy to replace forwarded host values with a
single validated host. The direct mount ignores the forwarding fields.

#### Fixed redirect hosts and exclusions

The last 36 requests per connection exercise twelve configurations with
HEAD, POST and GET. The client keeps the same connection while switching
mounts. It checks the encoded slash and repeated query values in the
Location or the URL reported by the handler.

| Input | Observed behavior |
| --- | --- |
| `localhost` on `/edge` | The default exclusion skips both the redirect and HSTS. |
| `localhost` on `/fixed` | The atom `:localhost` in the list does not match the host string. HTTP redirects and HTTPS sets HSTS. |
| `health.example.org` on `/fixed` | Exact match after rewriting. The handler sees the forwarded scheme and port, including HTTP port 8080. No HSTS. |
| `HEALTH.example.org` or `shop.example.org` over forwarded HTTP on `/fixed` | GET and HEAD return 301 and POST returns 307. Location uses `https://login.example.org:9443`. |
| Forwarded HTTPS on `/fixed` for the shop | The handler retains the shop origin. HSTS is `max-age=120; preload; includeSubDomains`. |
| `/quiet` with empty exclusions and HSTS disabled | HTTP still redirects, even for localhost. HTTPS reaches the handler without HSTS. |

The last request returns to the shop on `/fixed` and checks that HSTS
is present again. These 432 exchanges are included in the proxy total.

### Replaying uploads after a 307

The client sends POST and PATCH requests to a mounted upload endpoint.
For each method it first sends the entire binary, then tries a separate
request with only 13 bytes of the declared body. Both receive a 307
before the handler starts reading. The redirect preserves the encoded
slash and repeated query keys. The test client checks the exact Location
and explicitly resends the same method and all bytes through the trusted
HTTPS route.

* HTTP/1.1 finishes sending the declared body before reusing the socket.
* HTTP/2 requires a NO_ERROR reset on the unfinished stream. With a
  complete upload, Cowboy may also reset the redirected stream if the
  final DATA arrives after the response. The client accepts that reset
  only for the recorded stream before reading the replay response.

The handler reports one read and one delivery with the original method,
absolute URL and payload. The client checks the 201 echo byte for byte,
including every possible byte value, then performs a GET on the same
connection. This verifies one delivery for each tested sequence with
one explicit replay. It does not guarantee deduplication of retries.

#### Withholding the body until 100 Continue

The same POST and PATCH cases also run with `Expect: 100-continue`,
both with a known length and without one. The first response to the
insecure request must be 307. The client sends no body bytes.

* HTTP/1.1 closes that socket with its body outstanding. The client
  replays on a separate persistent connection, using chunked transfer
  when the length is unknown.
* HTTP/2 sends only the initial HEADERS without END_STREAM. Cowboy
  resets that stream with NO_ERROR after the redirect. Replay uses
  the same connection, omitting Content-Length for unknown lengths.

The secure route starts its read before the client receives 100. At this
point the test checks that no delivery occurred. Only then does it send
the payload and check the 201 and subsequent GET. The HTTP/2 client
returns connection credit for consumed response bytes so that successive
echoes can cross the initial 65,535-byte receive window.

The unprotected route runs eight sequences per build, protocol and transport. Across all
three builds, **288 final responses** comprise 96 redirects, 96 successful
replays and 96 follow-up reads. The 48 interim Continue responses are
counted separately. There are 12 persistent connections and 24 additional
HTTP/1.1 connections for redirects with an outstanding body.

#### Authentication before upload reads

The protected fixture adds `Plug.BasicAuth` after `Plug.SSL` on the
`/edge/protected` mount. Each POST and PATCH sequence sends
`Expect: 100-continue` and a declared length. The client waits for the
server before sending any bytes.

| Request | Response | Handler effect |
| --- | --- | --- |
| Forwarded HTTP without credentials | 307 with Location and no challenge | No read |
| Forwarded HTTPS with missing credentials, Bearer, invalid Base64, no separator or wrong password | 401 with `Unauthorized`, one `Basic realm="Uploads"` challenge and HSTS | No read or Continue |
| Valid fixture credentials with a colon in the password | 100 then 201 with HSTS and no challenge | One read and one delivery of the original bytes |
| GET on the same connection without credentials | 401 with the same challenge | No credentials carried over |
| GET of the public endpoint | 200 with the expected absolute URL | No duplicate upload |

There are **216 additional final responses** across 24 sequences.
These include 24 redirects, 120 rejected uploads, 24 successful uploads,
24 subsequent challenges and 24 public reads. The 24 interim Continue
responses are separate. HTTP/1.1 uses 72 additional short-lived sockets
for requests with outstanding bodies. The successful requests and
follow-ups reuse the persistent replay connections. The test credentials
are fixed loopback data.

### Static files over Cowboy

Each connection requests a full 18,432-byte binary, then HEAD, then a
six-byte range crossing from byte 255 to byte 0 with gzip requested. A
second HEAD checks the partial length. Both HEAD responses must leave
the next response readable. The original ETag then triggers a bodyless
304. A four-byte suffix, a real gzip sidecar and a versioned URL check
range boundaries, encoded bytes and cache policy. A missing file falls
through to the router's 404, followed by a one-byte download of NUL.

Another [13 inputs](static_range_inputs.exs) run as HEAD followed by GET
on that same connection. A six-byte binary and an empty file make the
endpoints observable. Every request accepts gzip. The tests check the
body, exact Content-Length, Content-Range and Content-Encoding, including
the absence of those fields when appropriate.

| Range on the six-byte file | Status | Representation |
| --- | --- | --- |
| No Range field | 200 | Gzip sidecar |
| `bytes=5-` or `bytes=-1` | 206 | Last byte, `bytes 5-5/6` |
| `bytes=4-999999999999999999999` | 206 | Last two bytes, `bytes 4-5/6` |
| Full or oversized suffix, reversed interval or comma-separated ranges | 200 | Original six bytes |
| Two Range fields | 200 | Cowboy combines the fields, so the combined value bypasses gzip. Plug.Test preserves two fields and selects gzip. |

On the empty file, both `bytes=0-0` and `bytes=-1` return 200 with zero
length. The following valid two-byte request checks that the client can
still read the next response. The 36 requests per connection run against
Plug 1.18.1 and the replacement with both precompiled and Mix-built
Cowboy over HTTP/1.1 and HTTP/2, cleartext and TLS. That gives **432
exchanges across 12 connections**.

A second connection learns the identity and gzip ETags from actual
responses. It sends 26 HEAD/GET pairs using those tags. These are the
observed results for Plug 1.18.1 with gzip accepted and `Range: bytes=1-2`.

| Additional input | Status | GET result |
| --- | --- | --- |
| Identity ETag in If-None-Match | 304 | Empty, no Content-Length or Content-Range |
| Gzip ETag in If-None-Match | 206 | Bytes 255 and 1, identity ETag |
| Weak identity tag or `*` in If-None-Match | 206 | Same two bytes |
| Either tag in If-Range | 206 | Same two bytes |
| Identity tag in If-None-Match and `?vsn=2` | 206 | Immutable cache policy without an ETag |
| Identity tag in If-None-Match and `?x=1&vsn=2` | 304 | Empty, followed by a successful range read |

Without Range, gzip requests validate against the gzip ETag. HEAD checks
the corresponding GET length for 200 and 206 without reading a body.
These 624 exchanges run on 12 more connections.

A third connection sends 14 HEAD/GET pairs while the files change.
The client saves the original identity and gzip tags, replaces the
six-byte original with eight bytes and revalidates both variants.
A client with the old gzip tag still gets 304. An unconditional gzip
request still downloads the old compressed bytes. Removing the sidecar
makes the same gzip request return the new identity bytes and tag.
Restoring a freshly compressed copy changes the gzip tag again. Range
requests keep returning bytes 128 and 0 with `bytes 1-2/8` unless the
new identity tag matches, in which case Plug returns 304.

Both replacements change size so this check can run without waiting
for a timestamp change. These 336 exchanges bring static delivery to **1,392 exchanges
on 36 connections**.

The [adapter tests](static_range_cases.exs) exercise the same 106 requests
plus eight EOF and 37 cache policy inputs per profile (151 total). A 304 skips
the configured file headers callback and runs before-send once in
`:set`. File responses run both callbacks and reach before-send in
`:set_file`.

Plug 1.18.1 reports a zero-length 206 with `bytes 6-5/6` for `bytes=6-`. Beyond EOF,
the before-send hook still observes 206. GET then raises `MatchError`
with `{:error, :badarg}` and sends no notification. HEAD skips the read
and sends one notification. These inverted ranges describe pinned
Plug.Test behavior. They are excluded from live socket tests.

#### Matching static validators

The `plug_static` binding accepts an optional `match_etag` export with
signature `(List<String>, String): Boolean`. The [Temper policy](src/static.temper)
shares `staticExact` with the path filter. The generated code calls
`Temper.Middleware.static_exact(validators, tag)` on the values returned
by `get_req_header`. Older manifests retain the inline membership check.

Plug 1.18.1 compares each complete field. In Plug.Test an exact tag in
either of two If-None-Match fields triggers 304. A single comma-separated
field containing that tag returns 200. Weak tags, a wildcard and a change
in case also return 200 for the fixture's strong tag. These rules apply
to Plug.Static. The catalog has its own conditional request policy.

On both HTTP/1.1 and HTTP/2, Cowboy combines repeated fields before
Plug sees them. The clients use tags learned from the responses. Here
`A` names the selected representation and `B` names the other one.

| If-None-Match input | Static via Plug.Test | Static via Cowboy | Catalog via either adapter |
| --- | --- | --- | --- |
| One field with A | 304 | 304 | 304 |
| Separate fields A and B, in either order | 304 | 200 | 304 |
| Separate fields A and A | 304 | 200 | 304 |
| One field containing A and B, comma-separated | 200 | 200 | 304 |

With a byte range and separate gzip and identity tags, Plug.Test returns
304 for the matching identity tag. Cowboy returns 206 with bytes 255 and
1. A single comma-separated field produces 206 on both paths. The catalog
also checks that a JSON tag paired with a stale tag cannot validate text.
The clients verify bodyless 304 framing and subsequent full reads.

#### When an edit preserves size and modification time

The adapter rewrites six bytes and restores the timestamp. With the
original tag in If-None-Match, the result depends on the cache policy.

| Policy | GET | GET with `Range: bytes=1-2` |
| --- | --- | --- |
| Default metadata tag | 304 | 304 |
| Tag computed from file contents | 200 with updated bytes | 206 with bytes 128 and 255 |
| ETag caching disabled, even with a matching content tag | 200 without a tag | 206 without a tag |

An unconditional read still returns the edited file with the original
metadata tag. A client that needs to detect these edits can supply
`:etag_generation` or use versioned URLs that change on each release.
The tests repeat full and partial reads with HEAD and check for empty bodies.

The callback receives the selected file path, including the gzip suffix
when appropriate. A leading `vsn=` query or disabled ETag caching skips
the callback. If the generator raises, GET and HEAD propagate the error
before file headers or before-send callbacks run. No response is sent.

### Profile forms over Cowboy

Both replacement builds encode the profile through [generated `@json`
adapters](src/profile.temper). The reader uses the smaller `Profile` schema
and ignores extra fields. A separate projection checks the revision.
A fresh state map belongs to each response.
The reference uses Elixir’s JSON encoder. The client decodes the result
and checks the fields, including an explicit null name before sign-in
and after dropping the session. For each replacement the client also
calls generated `read_profile/1` and `profile_revision/1` on those same
bytes and compares the name, token and integer revision with Elixir’s
JSON decoder. The revision progresses through 0, 1, 1, 1, 1, 1, 2 and 0. A rejected
edit leaves it unchanged and logout resets it. Eight reads per
store on four connections give 96 comparisons per replacement. They
reuse the GETs below.

The [client](cowboy_http.exs) requests an anonymous profile, then posts
a name containing Unicode, spaces, a plus sign and an ampersand. It sends
the CSRF token from the last GET and follows the Location returned by
the [router](cowboy_router.ex) on each 303. The client checks the name
after form decoding and session persistence.

| Requests | Observable result |
| --- | --- |
| 1–3 | The first GET sets a session cookie. A POST saves the name, and the redirected GET returns it. |
| 4–5 | A blank PATCH submitted via method override returns 422 without redirecting or replacing the cookie. The saved name survives. |
| 6–7 | A PATCH with a new name and malformed preferences returns 422 with the fixed body `invalid preferences`. A GET confirms the original name and revision. |
| 8–9 | A PATCH with stale `if_revision=0` returns 409. The next GET still shows the original name at revision 1. |
| 10–11 | A fractional revision of 1.5 returns 422. The next GET confirms no write. |
| 12–13 | A valid PATCH with `if_revision=1` redirects to the updated profile. The handler validates the JSON preferences without storing them. |
| 14–15 | A DELETE via method override expires the cookie. The redirected GET starts a new anonymous session. |

The optional `if_revision` form field contains JSON. Omission and JSON null
allow an unconditional edit. This fixture checks the revision in the
current session. It does not guarantee atomic writes across concurrent
requests or detect replay of an older signed cookie.

Each cookie must have the /account path, HttpOnly and SameSite=Lax.
The Secure flag appears only over TLS. The client checks Max-Age zero
on expiry and carries the actual cookie value between requests. The
fixture implements one cookie per workflow and checks the attributes
directly. It does not emulate a browser’s cross-site policy.

Each persistent connection runs fifteen requests with each of ETS, signed
cookies and encrypted cookies. HTTP/1.1 and HTTP/2 over cleartext and
verified TLS give 180 requests per build. Upstream Plug and both generated
replacement builds account for 540 requests on 12 connections.

### Binary responses over Cowboy

Each connection downloads the same nested iodata as a whole response
and through the three-step stream loop. The 18,439 bytes include NUL,
255, UTF-8 text, 72 repetitions of every byte value and a binary tail
containing CR, LF and 128. The client compares the complete output with
an independently constructed binary. An empty fragment between the two
nonempty writes must leave the tail readable.

The [router](cowboy_router.ex) serves whole, empty, streamed and
all-empty streamed bodies, followed by another whole download. The
[client](cowboy_http.exs) sends HEAD then GET for each. It verifies
content type, length for whole responses, body suppression and HTTP/1.1
chunked framing. HTTP/2 reuses the same header compression tables. The
pinned Cowboy version sends a final empty DATA frame after final headers
on streamed HEAD. The client checks its stream ID and empty payload
before reading the next response.

Ten requests on each of HTTP/1.1 and HTTP/2 over cleartext and TLS
produce 40 exchanges per build. Plug 1.18.1 and both replacement builds
account for 120 exchanges on 12 connections. The malformed fragments
in the [test adapter suite](#binary-and-nested-response-bodies) stay
outside this network matrix.

### Partial reads over Cowboy

The [two-stage parser](cowboy_router.ex) reads the first two bytes
(`00 ff`) and passes the updated connection to the next stage. The
[client](cowboy_http.exs) waits for a response before sending more bytes.
A declined media type on the pass list echoes the prefix with 202. An
explicit size rejection returns 413. An unsupported type returns 415.

| Transport | What happens after the early response |
| --- | --- |
| HTTP/1.1 with a content length | Cowboy skips the remaining 4,096 bytes. The client sends a form POST with 128 KiB of padding and checks the 201 echo on the same socket. |
| HTTP/1.1 with chunked encoding | The client withholds the final chunk. Cowboy closes the socket because the remaining length is unknown. |
| HTTP/2 | Cowboy completes the response and resets just that stream with `NO_ERROR`. The next stream returns a 201 echo using the existing HPACK tables. |

**Known limitation in Cowboy 2.12.** In an upstream probe over both TCP
and TLS, a small follow-up sent in the same write as the skipped tail
timed out. Cowboy can leave the next request buffered until another
transport read. The padded form exercises recovery across multiple reads.
The suite does not establish immediate recovery for a coalesced small POST.

A fourth case consumes the entire body. The parser sends 103 Early Hints
with a Link header. The client then sends the last five bytes and expects
all seven bytes back with 201. The hint must stay out of the final headers.
A short form POST succeeds on the same connection in this case.

#### Expect and informational responses

With `Expect: 100-continue`, the client sends only the headers and waits
for 100 before sending the two-byte prefix. It waits for 103 before
sending the remaining five bytes. Only the 103 carries the Link hint.
The final 201 echoes all seven bytes. A short form request follows.

For unsupported `text/plain`, the first response must be 415. The client
never sends the body. The HTTP/1.1 client explicitly requests closure.
HTTP/2 resets just the unfinished stream with `NO_ERROR` and accepts
another form request on the same socket.

Each build runs 19 HTTP/1.1 and 12 HTTP/2 requests over each transport.
Across upstream Plug and both replacement builds, cleartext and verified
TLS yield 186 final responses, 18 Continue responses and 36 Early Hints.
These counts are separate from the JSON, multipart and streaming tests.

### Relaying request bodies

The [Temper relay](src/stream.temper) forwards a request whose number
of chunks is unknown. Each read supplies the connection for the write.
Each successful write supplies the connection for the next read. A
final `:ok` read can carry data, including an empty binary. A read or
write error ends the relay with that exact error.

The [adapter tests](relay_pipeline_cases.exs) compare the generated
function with a recursive Plug implementation in both Mix consumers.
Ten successful POST and HEAD requests cover empty inputs, partial reads,
empty intermediate and final reads, and arbitrary bytes. Another 48
requests reject either a read or a write at each of four positions.
The tests check the complete trace through the first failure, including
adapter options, write payloads and the single sent notification.

On [Cowboy](cowboy_router.ex), the `/relay` route asks for two bytes
at a time. The [client](cowboy_http.exs) waits for each of four echoes
before sending more. This catches implementations that collect the
whole upload before writing. HTTP/1.1 covers fixed and chunked requests.
HTTP/2 covers empty and one-byte final DATA frames and follows each
upload with a form request on the same connection. Across cleartext
and verified TLS, upstream and the two replacement builds exercise
24 HTTP/1.1 relays, 12 HTTP/2 relays and 12 follow-up requests.
The small read size is specific to this synchronization test.

#### Cancelling a relay

The client cancels after receiving two or four echoes. The router
reports every read and write through synchronous telemetry. Before
disconnecting, the test checks the alternating operations and bytes
in order, including the start of the next read. It then monitors the
request worker. The worker must exit with `:shutdown` within five
seconds. Since the worker sends its own trace events, the monitor
notification lets the test check for extra operations without a sleep.

| Across three builds and both transports | Cancellations | Other requests |
| --- | ---: | --- |
| HTTP/1.1 fixed length | 12 | 12 fresh connections |
| HTTP/1.1 chunked | 12 | 12 fresh connections |
| HTTP/2 | 12 | 12 concurrent and 12 subsequent streams |

The HTTP/1.1 client closes without supplying the remaining bytes or
terminal chunk. A new form POST to the same listener must return 201.
For HTTP/2, stream 3 completes a form POST while stream 1 is still
waiting for data. The client sends `RST_STREAM(CANCEL)` on stream 1,
waits for the worker to exit and completes another POST on stream 5.
Both requests reuse the socket and header compression state.

### Streaming HTTP bodies

The [wire tests](cowboy_http.exs) run the same `/stream` route against
upstream Plug 1.18.1 and both builds of the replacement. Each listener
receives both payload sizes with a content length and with chunked
transfer encoding. HTTP and verified HTTPS exercise eight combinations
per build, for 24 exchanges plus six keep-alive uploads during
[listener shutdown](#listener-shutdown).

Upstream drives the route with `Enum.reduce_while/3`. Both replacements
use [the generated Temper loop](cowboy_stream.ex). They send the first
bytes, verify an empty nested chunk leaves the connection unchanged,
then read the remaining request and send the final chunk. The read
runs only after the earlier writes succeed.

The client sends two bytes, then waits for their echo before sending
the rest of the request. This forces `read_body/2` to return `:more` and proves
that the server can send a response while the request is still arriving.
The router threads the returned connection through `send_chunked/2`,
`chunk/2` and the final read. It checks that empty nested iodata leaves
the connection unchanged, then appends two bytes to the final payload.

The client checks the status, content type, chunked transfer encoding,
absence of content length, and the exact contents of both response
frames followed by one terminating zero chunk. The small case sends four
more bytes including NUL, CRLF and invalid UTF-8. The large case sends
128 KiB containing every byte value repeated 512 times. With chunked
requests the client splits that tail into eight 16 KiB chunks. The server
appends two bytes, so the expected final data frame contains 6 or 131,074
bytes. Socket reads may split or combine the frames. The first complete
frame coordinates the exchange without sleeps.

The same listeners also receive 12 interrupted uploads across the three
builds. For each framing and transport, the client waits for the first
echo. The test router emits a telemetry event from the request worker
before reading the rest of the body. The test checks the worker’s
`:monitored_by` list to confirm monitor registration, then closes the socket
without completing the upload.
Cowboy must stop the worker with `:shutdown` within five seconds. A fresh
form POST to the same port must return 201 with the expected body.

#### Server failure after the first chunk

The upstream application and both generated builds run the same
`/stream?fail=after_echo` request over cleartext and verified TLS. The
client reads the first two echoed bytes and confirms that the worker
monitor is active. Only then does it send the remaining request bytes,
letting the worker exit with `:producer_failed`. The client checks the
exit reason and sends another form POST on the **same socket**.

| Protocol | Failure cases | What arrives after the echo | Follow-up |
| --- | ---: | --- | --- |
| HTTP/1.1 with fixed or chunked uploads | 12 | A single terminating zero chunk | 201 and `next:ok` |
| HTTP/2 | 6 | `RST_STREAM(INTERNAL_ERROR)` on stream 1 | 201 and `3:hello world` on stream 3 |

With Cowboy 2.12 the HTTP/1.1 response looks complete to the client
even though the application failed before sending its final payload.
HTTP/2 signals the failed stream explicitly. The follow-up uses the
existing HPACK tables. These 18 failures and 18 successful follow-ups
are counted separately from cancellation and flow control below.

### HTTP/2 flow control and cancellation

The same three builds accept cleartext HTTP/2 with prior knowledge and
verified TLS with `h2` negotiated via ALPN. Each build runs four scenarios
over each transport. Five connections carry eight request streams per run,
for 30 connections and 48 streams across all six runs. Parser, multipart cancellation, static file and server failure connections are counted separately.
The [wire client](cowboy_http.exs) uses the pinned Cowlib frame and header
codecs. It keeps both HPACK tables across streams on the same socket and
reads frame lengths independently of TCP and TLS boundaries.

The first connection checks per-stream flow control and cancellation.

| Stream | Client action | Expected result |
| --- | --- | --- |
| 1 | Start a binary upload with a zero initial response window | Receive 200 headers and a PING acknowledgement while the echo is pending |
| 3 | Grant credit only to this form POST | Receive 201 and `3:hello world` while stream 1 is still alive |
| 1 | Grant two bytes, then send `RST_STREAM(CANCEL)` after the echo | Receive exactly `00 ff` in hex and observe the worker exit with `:shutdown` within five seconds |
| 5 | Send a new form POST on the same connection | Receive 201 and `5:hello world` |

The zero window makes the stalled response deterministic. Stream 3
demonstrates independent progress before the reset. Stream 5 checks that
the reset preserves the connection and its header compression state.

#### Connection credit and client shutdown

The second connection grants each stream 131,070 bytes while the connection
starts with 65,535 bytes. Stream 1 echoes two bytes, then 65,530 more and a
two-byte suffix. This leaves one byte of credit so Cowboy can flush its
empty final DATA frame. The client checks every byte even when the response
spans several frames.

Stream 3 sends `ok`. Only `o` arrives. The client increases the stream window
and sends a PING. The acknowledgement arrives before any more response data.
Increasing the **connection** window by one byte releases `k`. This checks
the cause of the stall without relying on a sleep or an expired read timeout.

The client sends GOAWAY with last server stream 0. Cowboy replies with last
client stream 3 and no error. The client grants four bytes of credit and
finishes the upload with `!`. The response ends with `21 00 ff` in hex.
The test observes a normal worker exit and socket closure.

#### Listener shutdown

The third and fourth connections each open stream 1 on the same listener.
A third client starts a chunked HTTP/1.1 upload with keep-alive on that
listener. The test waits for all three initial echoes and monitors the
request workers. A separate task calls the adapter’s `shutdown/1`.
On each HTTP/2 socket
Cowboy 2.12 sends two GOAWAY frames with no error, first with the maximum
stream ID and then with the last accepted stream ID 1.

The client finishes one upload with `first` and checks the echo, the
`00 ff` suffix, normal worker exit and socket closure. At this point the
second worker must still be alive and the shutdown task must still be
waiting. The client finishes the second upload with `second`, checks its
own response and worker exit, and confirms the socket closes.

With both HTTP/2 connections closed, the HTTP/1.1 worker must still be
alive and shutdown must still be waiting. The client sends `third` and
the terminating chunk. It checks the echoed bytes, the `00 ff` suffix,
one terminating chunk, socket closure and normal worker exit. The
adapter must return `:ok`.

#### Expired HTTP/2 uploads

A separate listener accepts the fifth connection with a 50 ms initial
GOAWAY timeout and a 250 ms completion timeout. The client leaves the
request body open. After both GOAWAY frames the test requires the worker
to exit with `:shutdown`, the socket to close without further response
bytes and the adapter to return `:ok`. At least 250 ms must have elapsed
since shutdown began. The two-second wait for the worker after the second
frame allows scheduling slack while checking that the shorter completion
timeout took effect. The normal drain tests retain Cowboy's defaults.

These six runs cover 12 HTTP/2 and six HTTP/1.1 uploads completed during
listener shutdown and six unfinished HTTP/2 uploads closed on expiry. The frame sequences reflect the
pinned Cowboy 2.12 build.

### Downstream Mix dependency

[The production Mix consumer](cowboy_mix.sh) runs the same six tests
with a freshly compiled adapter and router. It also runs the eight range
and validator checks against the packaged test adapter. It copies only the unmodified
`mix.exs` and `lib` from plug_cowboy 2.7.4. Its dependency on Plug is
still `{:plug, "~> 1.14"}`. The consumer selects the local implementation
with `{:plug, path: middleware, override: true}`. This is an explicit
source override. A normal Hex resolution of the stable requirement
would exclude the prerelease `1.18.1-temper.0`.

The fixture uses offline path dependencies for MIME, plug_crypto and
telemetry. It reuses the pinned Erlang builds of Cowboy and cowboy_telemetry
and exposes only Ranch and Cowlib via `ERL_LIBS`. Neither Plug nor
Plug.Cowboy may be loadable before Mix starts. Mix prints the dependency
tree, builds the consumer with warnings as errors and starts its applications.
[Runtime checks](cowboy_mix.exs) verify the adapter's dependency declaration,
the resolved source directories, application ownership and loaded BEAM
paths before issuing requests. This exercises the downstream Elixir build.
The Erlang dependencies are compiled separately by `verify.sh`.

Run this check alone with the same generated replacement, unpacked
dependency sources and compiled transport used by the
[replacement package](#replacement-package).

```sh
./cowboy_mix.sh "$work/replacement" /path/to/dependencies /path/to/transport
```

Pass the generated client's Mix directory as a fourth argument to include
the HTTP client tests. This adds the client as a path dependency and lets
Mix start its declared OTP applications.

## Legacy MIME calls

The optional `legacy_mime` binding exposes Plug 1.18.1's four deprecated
functions for existing callers. New code can use MIME directly. The host
library handles byte strings, extension tables, parameters and structured
suffixes. The [Temper policy](src/mime.temper) only needs the resulting list.

```temper
export let validMime(extensions: List<String>): Boolean {
  !extensions.isEmpty
}
```

The generated binding calls `Temper.Middleware.valid_mime(MIME.extensions(type))`
after writing the deprecation warning. Here is the generated policy.

```elixir
def valid_mime(extensions) do
  (not (extensions === []))
end
```

For example, MIME returns `["json"]` for `application/vnd.tempest+json`.
An unknown type with no recognized suffix returns an empty list. The
compiler checks the policy signature and adds the MIME dependency. This
binding alone can run without Plug.

[Two tests](mime_cases.exs) in each Mix consumer compare all four exports,
deprecation metadata, results or exceptions, warning text and the first
caller frame. The 52 calls per implementation include invalid bytes and
non-binary input. BEAM imports verify direct calls to MIME and the portable
policy. A [separate compilation check](mime_config.exs) compares the
migration warning for obsolete `:plug, :mimes` configuration against the
pinned source.

## Serving static files

The [Temper policy](src/static.temper) accepts GET and HEAD, strips the mount
prefix and filters the first remaining segment. It checks the decoded
components before the [Elixir binding](../../src/static.ex) looks up a file.
The compiler checks the full predicates for empty and dot components and
the four forbidden delimiters. The host retains Plug.Static.InvalidPathError,
URI decoding, filesystem metadata, MIME lookup and callback invocation.

Temper tries configured encodings in server order. The binding extracts
each coding from its tuple and probes the filesystem only for matches.
Missing files let the next candidate run. Plug 1.18.1 uses case-sensitive
substring matching, so both `x-gzip` and `gzip;q=0` can select gzip while
`GZIP` alone cannot. A wildcard accepts any configured coding. If every
probe misses, Elixir looks up the original file.

A single Range header selects the uncompressed file. The host parses the
endpoints and the portable policy computes inclusive bounds using Int64.
A full span returns 200. A partial span returns 206 using the generated
connection's byte offsets. The portable cache selector gives a leading
`vsn=` priority when version caching is enabled. Conditional ETag hits
return 304 without reading the file body.

### Static file request matrix

Both Mix consumers run the [static file tests](static_pipeline_cases.exs)
against Plug 1.18.1. Each test creates a temporary asset tree and shares
the files between the reference and generated pipelines. The comparisons
check the halt flag and the complete status, header list and body sent
by the test adapter. A downstream handler returns 404 on fallthrough.

| Requests per consumer | Coverage |
| ---: | --- |
| 44 | GET and HEAD with 11 ranges and two accepted encodings. Check binary slices, suffixes, open and oversized ends, malformed ranges and compression bypass. |
| 80 | Two files, five encoding preferences and two methods. Check original and gzip bytes, a missing gzip sidecar, conditional ETag hits and the position of the version query flag. |
| 20 | GET and HEAD with ten sets of encoding headers. Check custom priorities, repeat headers, missing sidecars, wildcard and substring matching. |
| 27 | Nine paths or filter configurations across GET, HEAD and POST. Check encoded Unicode, spaces, plus signs, raw allowlists, directories, missing files and other mounts. |
| 5 | Read, replace and delete a file. Check stale validators, disabled version caching and the default private cache policy when ETag caching is disabled. |
| 4 | Delegated header callbacks on GET and HEAD. Check the custom content type and that 304 skips both callbacks. |

A header callback can return another module, function and argument tuple.
The binding passes the same connection to each callback until it receives
headers to merge. The previous implementation attempted to enumerate the
second callback and raised a protocol error.

The Mix test sends a binary range through a generated builder and checks
that a successful response halts before the fallback. Local comparisons
cover GET and HEAD, gzip, ETags and wide range endpoints. The upstream
test runner places the Plug application directory fixture in its temporary
workspace, leaving installed dependencies untouched.

### Prefix benchmark

Run `ERL_FLAGS='+S 2:2' elixir prefix_benchmark.exs` after building the
example. Pass a saved generated `lib/main.ex` as the sole argument to
measure an earlier build. Each run checks the selected path for first,
last and absent matches at four list sizes. It excludes filesystem and
adapter work.

The [Temper allowlist](src/static.temper) now compiles to this Elixir.

```elixir
defp static_prefix(prefixes, first) do
  Enum.any?(prefixes, fn prefix -> String.starts_with?(first, prefix) end)
end
```

Indexing each successive element of a linked list made misses quadratic.
The generated traversal now visits each element at most once. An earlier
empty-list check in `static_path/5` also changed from computing both
lengths to `(only === []) and (prefixes === [])`.

Median BEAM reductions per selection on Elixir 1.18.3 and OTP 27 over
seven samples, rounded to the nearest reduction. The baseline is
`798b425`, and `e781bec` adds the traversal optimization alone.

| Prefixes | Match | Baseline | Enum.any? | Plus empty-list checks |
| ---: | --- | ---: | ---: | ---: |
| 8 | First | 49 | 45 | 45 |
| 8 | None | 141 | 74 | 74 |
| 64 | None | 2,642 | 302 | 298 |
| 512 | None | 135,540 | 2,122 | 2,090 |
| 2,048 | First | 307 | 175 | 46 |
| 2,048 | Last | 2,115,025 | 8,362 | 8,234 |
| 2,048 | None | 2,114,960 | 8,363 | 8,235 |

## Request and response coverage

Both Mix consumers run the [same request matrix](request_pipeline_cases.exs)
against upstream Plug 1.18.1 and the generated library. Each side uses its
own test connection, HEAD middleware, parsers, method override and response
adapter. Every request carries a query string with repeated tags and a
route parameter that conflicts with the query. Successful requests return
the merged parameters as JSON and expose the effective method in a header.

| Inputs per consumer | Cases | What callers observe |
| --- | ---: | --- |
| Seven HTTP methods × twelve content types or bodies | 84 | Empty HEAD response, method overrides, path precedence, nested fields, repeated keys, multipart fields, vendor JSON, invalid encoding and unsupported media |
| CSV with three pass rules | 3 | Rejection or successful pass through |
| Form and JSON with limits below, at and above the UTF-8 byte count | 6 | 413 or successful response |
| Four JSON shapes with nesting enabled and disabled | 8 | Scalar, null, array and object placement under `_json` |

The 101 comparisons check status, headers, response body, method, query
and merged parameters on success. For failures they compare exception
status and message. Separate assertions pin 400, 413 and 415 responses,
HEAD suppression, PATCH, PUT and DELETE overrides and selected field values.
These are in-process requests. Cowboy transport tests run separately.

### Custom parser chains

The [parser chain](parser_chain_cases.exs) initializes three stages and
records each call. The first reads two binary bytes, stores them in an
assign and sets a response header. The second can consume the rest of the
body, decline, reject the size, raise, throw or return an invalid result.
The last stage runs only if the second declines.

| Requests per consumer | What each comparison checks |
| --- | --- |
| 24 | Six second-stage outcomes with a valid or malformed content type and two pass policies. Compare initialization options, call order, media parameters, query values, errors and the response. |
| 14 | Missing content type, a previously parsed body or a method outside the body parser. No stage reads the body. |
| 12 | Query validation on POST, GET and previously parsed POST requests. The 128-byte boundary succeeds, invalid UTF-8 raises a 400 error and an oversized query raises a 414 error before decoding. |
| 10 | PATCH and DELETE with five media pass lists. Check exact matches, type wildcards, case differences and a universal wildcard mixed with another entry. |

A successful parser reconstructs the binary body and leaves no unread
bytes. If all three decline and the media type passes, the application
can still read the suffix. Failures produce no sent response. A separate
initialization check verifies that an exception in the second stage
prevents initialization of the last stage.

### Partial body reader failures

A [custom reader](parser_chain_cases.exs) drives the real test adapter
through zero, one or two two-byte reads. The next adapter call returns
an error. The reader forwards that error to the form, JSON or structured
`+json` parser. Each Mix consumer compares 45 such requests with Plug.

| Adapter reason | Exception | Response |
| --- | --- | --- |
| `:timeout` | `TimeoutError` | 408 |
| `:closed`, `:econnreset`, `"timeout"`, `{:timeout, 1}` | `BadRequestError` | 400 |

The tests check the exact bytes read, unread suffix, timeout option,
exception message, callback order and response headers and body.
The error handler sends once with the body still unfetched. The JSON
decoder never runs. The reader consumes intermediate `:more` results.
The same three media types cover 69 additional cases per Mix consumer.

| Cases | How the application handles a partial read | Expected result |
| ---: | --- | --- |
| 30 | The reader returns `:more` to the parser in an error-handling pipeline. | One read, one before-send callback and one 413 response. The decoder stays idle. |
| 30 | The application calls `parse/5` directly, then reads from the returned connection. | `{:error, :too_large, next}` preserves the exact unread suffix. The next read after that returns an empty binary. No response is sent. |
| 9 | The application calls `parse/5` again on `next` with a limit matching the remaining form or JSON document. | The second parse returns `%{"name" => "tea"}`. The discarded prefix never reaches the decoder. |

The first two groups exercise every partial split of a ten-byte binary,
including a zero-byte read. The last group uses prefixes containing NUL,
invalid UTF-8 or a line break. The test adapter stores the remaining bytes
in the connection, so the original test connection still reads the entire
input. A live socket does not promise that replay behavior.

### Multipart file ownership

The [upload pipeline](upload_pipeline_cases.exs) posts three files to
`/jobs` and checks the parsed filenames, media types and bytes on disk.
The request gives a background task one upload by struct and another by
path. A second attempt by the old owner must return `{:error, :unknown_path}`.
A request that finishes normally sends `202 queued`.

Each consumer compares eight cases against Plug 1.18.1. Either task can
finish normally or be killed, and either can exit first.

| First task to exit | What the surviving task can still use |
| --- | --- |
| Request | After the request's temporary file disappears, the worker reads both transferred files, including NUL, invalid UTF-8 and CRLF bytes. |
| Worker | Both transferred files disappear while the original request's third file remains readable. |

The test checks removal of all remaining files after the second task exits.
It polls for missing files because the upload service processes exit
notifications independently. Generated paths vary across runs.

Another 16 cases per consumer submit two files named `job[file]` with
the same filename. Only the last file appears in the parsed parameters.
The request gives that file to a worker and loses permission to transfer
it again. If the request exits first, the worker reads the replacement
after the hidden file disappears. If the worker exits first, the hidden
file remains readable after the replacement disappears. Both paths
must be gone when both tasks exit. The matrix covers `multipart/form-data`
and `multipart/mixed` with the same exit orders and modes as above.

### Rejected multipart requests

Each Mix consumer sets `PLUG_TMPDIR` to a private directory and runs the
[upload tests](upload_pipeline_cases.exs) synchronously. This lets the test
inspect files after a parser raises, even when the caller never gets the
upload struct. Every request starts by uploading four binary bytes.

| Requests per consumer | Input and expected outcome |
| ---: | --- |
| 8 | Invalid UTF-8 in the next field or encoded filename. The exception protocol returns 400. |
| 8 | A six-byte total with a limit of five or six bytes. Plug requires a positive remaining budget and returns a 413 exception. |
| 16 | A valid retry after each rejection above. A seven-byte budget permits a 201 response with the original four bytes. |
| 4 | A second file of 128 KiB exceeds a 70,000-byte budget. Both consumers compare the retained bytes against Plug before cleanup. |

The first two rows cover read lengths of 1 and 1,024 bytes. For the larger
file, a 1,024-byte read length leaves a prefix on disk and a 128 KiB read
length leaves the second file empty. The comparisons include exception
names, messages and status codes. A parser failure must leave the adapter
without a sent response. The tests check that all files disappear after
either normal exit or forced termination of the failed request. Successful
retries run in fresh tasks and exit normally.

### Interrupted multipart reads

The [upload pipeline](upload_pipeline_cases.exs) injects adapter timeouts,
closed connections and premature EOF at four points. It holds each
request open after the error handler responds so the test can inspect
the files before the owner exits.

| Last input delivered | Files visible before exit |
| --- | --- |
| Incomplete first boundary | None |
| First file and part of the next header | Original four bytes |
| Second file header and a short buffered prefix | Original file and an empty file |
| Two 64 KiB blocks and a buffered tail | Original file and exactly 128 KiB |

Plug 1.18.1 wraps both adapter errors in a `ParseError` with a
`MatchError` cause. Premature EOF wraps a `RuntimeError`. All three
produce one 400 response, including the timeout that would produce
408 in a form or JSON reader. The tests check the header and body
timeouts separately, the exception message and the before-send callback.
Normal exit and forced termination give 24 failures per consumer.
Each has a successful 201 retry after the previous files disappear.

Four more pairs of requests pause while both writers are open. The
adapter signals when it needs the final boundary. The test kills one
worker, waits for its file to disappear and verifies the surviving
file before resuming the other worker. Only the survivor sends a response.
Its 201 body includes the buffered tail, and its file disappears on exit.
These eight requests bring the total to 56 per consumer. The tests use
real files and a scripted adapter to control when each read finishes.

### Multipart parameter order

Plug passes parts to the converter newest first. The default converter
restores their original order, so repeated scalar names keep the last
value and array elements keep their positions. Only a missing name is
skipped. Custom converters still see the original parts.

The [Temper implementation](src/multipart.temper) keeps each upload opaque.
The generated Elixir passes the original tuple to the query decoder callback.

```elixir
defp wire_order(parts) do
  :lists.reverse(parts)
end

def multipart_params(parts, initial, name_of, add) do
  Enum.reduce(wire_order(parts), initial, fn part, decoder ->
    name = name_of.(part)
    if is_nil(name) do
      decoder
    else
      add.(decoder, name, part)
    end
  end)
end
```

The [pipeline tests](upload_pipeline_cases.exs) compare nine inputs under
both `multipart/form-data` and `multipart/mixed`. They check the body and
merged query parameters, including absent and empty names, repeated keys,
nested fields, arrays of maps and files that share names with text.
Upload comparisons use filenames and file contents because paths vary.

A second test checks what happens to the temporary files when a later
field replaces a file, a list of files or an entire nested object.
Each Mix consumer runs 24 requests across three field orders, two
multipart subtypes, two exit modes and both implementations. Both files
remain readable while the request lives, even when neither appears in
the final parameters. All 48 paths disappear after normal exit or a kill.

### Custom multipart converters

The [custom converter tests](upload_pipeline_cases.exs) cover nine outcomes
under both multipart subtypes with normal and forced request termination.
Each Mix consumer compares 36 requests with Plug. The callback receives
extra arguments, the original part headers and four values in reverse
order. The unnamed field remains visible. An empty filename skips a part.

| Outcome | Observable behavior |
| --- | --- |
| Success | The converter updates an assign and a response header. Its parameters override the matching query key, preserve an unrelated key and produce a 201 response. |
| Converter rejects the size | One callback invocation followed by a 413 exception. |
| Invalid batch | A 400 parse error retains the original argument error. |
| Encoding or storage failure | The original exception passes through with status 400 or 500. |
| Throw or exit | The caller receives the original kind and reason. |
| Exact size limit or invalid final field | The parser raises a 413 or 400 exception before calling the converter. |

The four values total 20 bytes. A 21-byte budget permits conversion.
No failed request sends a response. The tests check the uploaded bytes
while the request is alive and verify removal after it exits.

### Routed requests and follow-up responses

The [route tests](route_pipeline_cases.exs) compile one application against
each router. Each Mix consumer compares 194 additional in-process responses
with Plug, including every hop in the multi-request cases. The tests compare
the status, headers and body returned by each test adapter.

| Exchanges | Inputs and expected behavior |
| ---: | --- |
| 126 | Nine path segments with and without a trailing slash across seven methods. Decode once, preserve literal plus signs, distinguish query from route values and suppress HEAD bodies even on 404. |
| 9 | Host prefixes, encoded suffixes, wildcard paths, empty segments and missing routes. |
| 24 | Six four-request cookie sequences over HTTP and HTTPS. Set a locale, follow a 303, delete the cookie and read the default. Check Secure and expiry headers. |
| 35 | Five methods across four forwarded scheme inputs, plus 15 HTTPS follow-ups. Check 301 or 307, raw location including query, absence of premature cookies, halt behavior and HSTS on delivery. |

The SSL cases explicitly enable forwarded scheme rewriting in the test
pipeline. The cookie sequences use each library's test client to recycle
cookies. They exercise the server response and client helper, without
simulating a browser's cookie policy.

### Catalog content negotiation

The [catalog route](negotiation_cases.exs) serves `/catalog/%CF%80` as
JSON or plain text. This is an application policy. Plug supplies the
header parsers, router, HEAD middleware and response adapter. The
reference application uses `Plug.Conn.Utils.list/1` and `media_type/1`.
The generated application calls [offerQuality](src/negotiate.temper)
for each representation, using the existing Temper parsers.

An exact range takes precedence over a type wildcard, then the universal
wildcard. At equal specificity the first range wins. The route prefers
JSON when both offers have equal positive quality. Quality is measured
in thousandths. The example considers only the parsed `q` parameter
and does not negotiate charset or other media parameters.

| Accept | GET status | Response body |
| --- | ---: | --- |
| Absent | 200 | `{"sku":"π"}` |
| `application/json;q=0, */*` | 200 | `π` |
| `text/plain;q=0.501, application/json;q=0.5` | 200 | `π` |
| `image/png, application/xml` | 406 | `not acceptable` |

Each consumer tests 20 inputs with GET and HEAD, including repeated
fields, empty values and invalid weights. All 40 responses must match
Plug in status, headers and bytes. Separate assertions check the chosen
content type, UTF-8 charset, `Vary: accept` and empty HEAD bodies.

### Competing catalog updates

The [in-process routes](negotiation_cases.exs) serve an existing binary
item at `/items/%CF%80`. GET returns the exact bytes and a strong ETag.
The [Temper update function](src/negotiate.temper) returns a pair
containing the status and next value. The [Elixir application](catalog.ex)
owns the ETS table. It replaces a row only if the bytes still match those
read before validation. If another writer won, it checks the precondition
again against the new bytes.

| PUT condition | Status | Observable result |
| --- | ---: | --- |
| Missing `If-Match` | 428 | The application requires a precondition. The stored bytes stay unchanged. |
| Weak or stale tag | 412 | A subsequent GET returns the current bytes. |
| Matching strong tag, including in a list or repeated field | 204 | The response has an empty body and the ETag of the new bytes. |
| `*` on this existing item | 204 | The supplied bytes replace the item. Restoring earlier bytes restores their tag. |

Each Mix consumer compares eleven sequential requests and two seven-request
races with Plug. Both writers pause after checking the same version. The
test chooses which commits first, then repeats with the other writer.
The losing writer gets 412, fetches the winner's bytes and ETag, retries
and verifies its own bytes with a final GET. These 25 exchanges use the
test adapters. [Cowboy tests](#competing-writes-over-cowboy) cover writes during an outstanding request.

### Saved search redirects

The [search application](search_pipeline_cases.exs) accepts a URL-encoded
form or JSON, merges it with query defaults and returns a 303 with a
bookmark. A fresh GET follows that Location, parses the query and sends
the filters as JSON. Ten input sets cover ordered tags, nested prices,
Unicode keys, escaped delimiters, blank fields, repeated values, literal
brackets and a 40-entry map. Both submission formats must yield the same
Location and reconstructed values.

Those 40 exchanges and eight error or boundary cases give 48 comparisons
per consumer. Malformed inputs return 400 and unsupported media returns
415. The byte limit applies before decoding. The query `q=%CF%80` needs
eight bytes, so a limit of seven returns 414. An empty query fits a zero
limit. The comparisons include the full header sequence and body.

The `fetch_query` binding selects [queryLengthError](src/query.temper)
through the optional `length_error` setting. The adapter counts raw bytes
and passes the size, limit and two callbacks to the generated function.

```elixir
if message = Temper.Middleware.query_length_error(size, limit, &Kernel.>/2, &String.Chars.to_string/1) do
  raise Plug.Conn.InvalidQueryError, message: message, plug_status: 414
end
```

Temper formats the diagnostic only when the comparison rejects the query.
The callbacks preserve Elixir's comparisons for fractional limits and arbitrary-size
integers, including values outside Temper's integer range. For `x=%FF`,
a four-byte limit raises 414 before UTF-8 validation. A five-byte limit
allows decoding to report 400. A cached query bypasses both checks.
The [direct comparisons](compare.exs) verify the status and exact error
text against Plug 1.18.1. Older manifests without `length_error` retain
the inline Elixir check.

### Mounted applications and public URLs

The [mounted application](mounted_pipeline_cases.exs) forwards through a
module at `/shop` and a function at `/v2`. The handler and before-send
callback see both mount segments in `script_name`. Returning from each
forward restores the caller's path while preserving assignments, the sent
response and the halt. The absolute URL retains the raw request path,
including repeated slashes, encoded separators, Unicode and repeated query
keys. HEAD sends no body.

Four methods and three paths run through five proxy configurations for
60 direct deliveries. Changing the scheme to HTTPS before applying port
80 produces an explicit `:80`. Reversing those rules switches HTTP port
80 to the HTTPS default and omits it. Other cases exercise a custom port,
standard HTTPS and a host excluded from SSL handling.

Two additional HTTP configurations give 24 redirects and 24 follow-ups
using the returned Location. The tests check 301 for GET and HEAD, 307
for POST and PATCH, and no handler calls before the redirect. Another 48
comparisons exercise the [shared forwarding cases](proxy_inputs.exs)
under HTTP and HTTPS, bringing the total to 156 per consumer.

### Request correlation and delivery

The [correlation tests](correlation_pipeline_cases.exs) use fresh processes
to run RequestId before and after Telemetry. Four inputs cover a missing ID,
a 20-byte Unicode ID, a short first value followed by a valid one and a
200-byte first value followed by another valid one. Each consumer runs
48 comparisons against Plug 1.18.1 across those inputs and six outcomes.

Twelve more cases combine unsent and sent connections with six assignment
keys. Both `nil` and `false` skip assignment. An atom can replace an existing
value or create an entry. Invalid keys raise before the response header
write, including on a sent connection. Every failure leaves the selected
request ID in Logger metadata.

| Endpoint | Events in order | Adapter response |
| --- | --- | --- |
| GET | start, stop, sent | 200 with body |
| HEAD | start, stop, sent | 200 without body |
| Halt without sending | start | None |
| Reject and halt | start, stop, sent | 422 with body |
| Callback registered after Telemetry raises | start, interruption | None |
| Callback registered before Telemetry raises | start, stop, interruption | None |

Before-send callbacks run in reverse registration order. A stop event
can therefore occur even if delivery fails. The tests check the adapter
independently. At start, only an earlier RequestId plug supplies an ID.
At stop, the response header, logger metadata and connection assign must
all agree. The tests validate generated IDs before comparing the remaining
headers, status and body.

### Profile form submissions

The [profile application](form_pipeline_cases.exs) runs 13 requests for
each of ETS, signed cookies and encrypted cookies. Both consumers compare
all 39 responses with Plug 1.18.1. Each request runs in a fresh process.
The client uses the test adapter to recycle cookies, extracts the hidden
field from the HTML and follows the actual Location after each 303.

| Requests | Expected result |
| --- | --- |
| 1–3 | Render the form, submit a URL-encoded name containing Unicode, plus and ampersand, then read the exact name after redirect. |
| 4–5 | A missing form token gives 403. The saved name survives. |
| 6–8 | Submit a blank name through a PATCH override. Validation gives 422 and the profile stays unchanged. |
| 9–10 | Correct the form and follow the redirect to see the new name. |
| 11–13 | Submit a DELETE override and follow the redirect to an anonymous profile. |

The comparisons keep the effective method, status, header order, cookie
attributes and response body. The two clients each use their own generated
cookie and hidden field values. These are test adapter requests without a
browser or network connection.

### Binary and nested response bodies

The [iodata comparisons](iodata_cases.exs) wrap the Plug and generated
test adapters. They record the body seen by the before-send callback,
the raw fragments reaching the adapter, the response bytes and the
delivery notification. Each consumer checks 90 cases.

| Cases | Input and observation |
| --- | --- |
| 40 | Ten valid bodies across GET and HEAD, whole and chunked. They include every byte value, Unicode, empty nested lists and binary tails. Empty chunks skip the adapter. |
| 32 | Eight malformed lists across the same four paths. GET fails at conversion and can retry from the last accepted connection. HEAD skips conversion. |
| 16 | A before-send callback replaces each malformed whole body on GET and HEAD before the adapter processes it. |
| 2 | A probe returns a closed error for one chunk on each method. The caller retains its prior connection and can pass a different chunk to the test adapter. |

Whole responses notify the owner after delivery. Chunked responses
notify at the start, before individual writes. The simulated rejection
checks the caller’s state. It makes no guarantee that a closed network
socket can accept another write.

### Lazy chunk delivery

The [Temper producer](src/stream.temper) requests one item at a time
from a synchronous generator. The caller supplies its initial result,
a writer and a predicate that allows the next pull. The loop returns
the first rejected result unchanged. Neither the bytes nor the error
terms need conversion to strings.

[Six Mix tests](stream_pipeline_cases.exs) compare 44 scenarios in each
consumer with upstream Plug and `Enum.reduce_while/3`. GET and HEAD
each cover six successful exchanges, twelve adapter rejections and
four producer exceptions. Each trace includes the before-send callback,
206 status and headers, the owner's sent message, every pull, each
adapter write and the response body or error after each chunk.

Empty nested iodata reaches the writer and skips the adapter. HEAD
still exercises delivery but its test transport retains an empty body.
A rejected write returns `:closed`, `:timeout` or a nested transport
error. The next pull would raise, so an extra read fails the test.
The [Cowboy wire tests](#streaming-http-bodies) check the same generated
loop with a client that waits for its first echo.

### Failures before and after sending

The [error pipeline](error_pipeline_cases.exs) raises a custom exception,
throws a term or exits. Each failure runs twice against both implementations.
Before delivery the error handler sends a 422 for the custom exception and
a 500 for the other two failures. After delivery the original 202 and
body survive and the handler never runs. The caller observes the original
failure in all six cases.

Two more scenarios exercise recovery. A wrapped exception retains the
updated response header and the supplied stack. A callback raising while
preparing a 202 prevents delivery. The handler then sends a single 422
from the original connection without running the failing callback again.

Six nested scenarios check what happens when rendering the error page
itself fails. The inner handler throws `:render_failed` for each original
failure. If it throws before sending, the outer handler sends a 500
without the inner handler’s header. If it throws after sending, the
inner body, header and original 422 or 500 reach the client. The caller
observes `:render_failed` in both paths.

Another 18 scenarios exercise GET and HEAD when a chunk producer raises,
throws or exits. Each failure happens just after the headers, after a
binary chunk, or after three writes including empty and improper iodata.
The test adapters accumulate bytes in `resp_body`. GET retains each
accepted prefix and HEAD stays empty. The checks compare snapshots,
verify the per-request ETS buffer is gone and ensure the handler
requeues the sent notification without sending a second response.

Four adapter cases return `{:error, :closed}` or `{:error, :timeout}`
on the first or second nonempty write. Empty chunks consume no write
budget. The producer stops immediately with three or one unread entries
and releases the buffer. The sent notification keeps its original place
in the mailbox because no exception handler runs. These cases simulate
transport errors at the adapter boundary. See [streaming HTTP bodies](#streaming-http-bodies)
for socket tests.

Both ordinary callbacks write the same header. The second callback runs first, so
the first callback supplies the final value. Each test compares the delivered response or stream
snapshots and event order and checks for exactly one sent notification.

### Reading session values

Plug reads the session from the private map, then looks up the normalized
key in that session. The same [Temper function](src/maps.temper) handles
both lookups. Its key can be a host atom or a binary and its fallback can
be any host term.

```temper
export let getEntry<K extends MapKey<K>, V>(
  source: Map<K, V>, key: K, fallback: V,
): V {
  source.getOr(key, fallback)
}
```

The compiler checks the parameter types and verifies that the function
passes all three original arguments to `getOr` in order. The generated
Elixir preserves a stored `nil` or `false` and returns the fallback only
when the key is absent.

```elixir
def get_entry(source, key, fallback) do
  Map.get(source, key, fallback)
end
```

The [consumer tests](session_load_cases.exs) distinguish two errors.
A private map with no fetched session raises `ArgumentError`. An invalid
private field such as a keyword list raises `BadMapError`, even if the
list contains a `:plug_session` entry. Elixir bracket access would
accept that list.

### Loading a session

A connection can be unconfigured, already fetched or pending. Plug stores
that distinction in a private map. The adapter uses `Map.fetch/2` because
even a present `nil` counts as a configured entry. The [Temper resolver](src/sessions.temper)
decides when to read cookies and call the entry.

```temper
export let resolveSession<T>(
  conn: T, configured: Boolean, done: Boolean,
  cookies: fn (T): T, fetch: fn (T): T, missing: fn (): T,
): T {
  if (!configured) {
    missing()
  } else if (done) {
    conn
  } else {
    fetch(cookies(conn))
  }
}
```

The generated Elixir calls the cookie reader only on the pending path.

```elixir
def resolve_session(_, false, _, _, _, missing) do
  missing.()
end

def resolve_session(conn, true, true, _, _, _) do
  conn
end

def resolve_session(conn, true, false, cookies, fetch, _) do
  fetch.(cookies.(conn))
end
```

A missing entry raises `ArgumentError`. A present `nil`, `false` or `:error`
raises `BadFunctionError` with the original term. A callback that throws
after reading the decoded cookie runs once and its throw reaches the caller.

The [Temper loader](src/sessions.temper) checks for a cookie before
calling the store. It preserves the store identifier and overlays the
connection's private values. An explicit `nil` replaces a stored value,
and a nested map replaces the whole entry. The compiler emits the
following Elixir for the loader and overlay.

```elixir
def load_session(present, fetch, absent, overrides) do
  record = if(present, do: fetch.(), else: {absent, %{}})
  {elem(record, 0), overlay_map(elem(record, 1), overrides)}
end

def overlay_map(source, updates), do: Map.merge(source, updates)
```

[The Mix consumer](session_load_cases.exs) compares 90 combinations
of six cookie inputs, three sets of private entries and five actions
(read, write, renew, ignore and drop). Missing cookies skip the store.
Empty and populated cookies can resolve to tuple identifiers. Other
inputs resolve to `0`, `false` or `nil`. A write preserves the exact
identifier. A renewal or drop deletes a record for `0` but skips deletion
for `false` and `nil`, following Elixir truthiness. Each request checks
a second fetch and the number of registered callbacks. Each trace records the
store identifier, data passed to the store, cookie headers and delivery
notification. Four more cases cover a raised exception, a thrown term,
a malformed tuple and invalid session data. Each retries the original
connection with a working cookie.

### Reserving and replacing ETS records

The [Temper write policy](src/ets.temper) accepts an opaque identifier.
Only a missing identifier requests a new one. Existing identifiers include
`false`, zero, empty binaries and references. The generated Elixir returns
the identifier after the replacement succeeds.

```elixir
def save_record(id, reserve, replace) do
  if is_nil(id) do
    reserve.()
  else
    replace.(id)
    id
  end
end
```

The [ETS tests](ets_store_cases.exs) force collisions without changing
the random generator. The table uses the second element of each row as
its key, so every candidate with the same payload conflicts with the
existing row. After 100 attempts, `catch` sees `:error, :function_clause`
and the occupied row is intact. Temper counts rejected candidates and
passes that count to the failure callback. The generated adapter uses
`fn attempts -> put_new(data, table, attempts) end`. A compiler regression
builds the policy with a limit of three and verifies the raw failure
arguments against a real ETS table.

The [direct comparisons](compare.exs) check success on the last allowed
candidate, exhaustion after exactly 100 rejections and a claim that throws
on its first call. Only exhaustion invokes the failure callback.

A second process can read a protected table. A miss returns an empty
session. A hit tries to update the timestamp and raises `ArgumentError`.
The test checks that this failure and rejected writes leave the original
row unchanged.

### Session commit failures

`Plug.Session.call/2` matches the store, store configuration and cookie key
before it installs a fetch callback. Missing any of those fields raises
`MatchError` even if the application never fetches a session. Cookie options
can wait until the response needs a cookie.

A later callback can remove `:plug_session` before the store runs.
The generated middleware reads the current value inside the save callback.

```elixir
data = Temper.Middleware.get_entry(conn.private, :plug_session, nil)
value = config.store.put(conn, id, data, config.store_config)
```

The store receives `nil` for the removed entry. An ordinary write keeps
the old identifier. A renewal deletes the old record first and writes
the replacement under a fresh identifier. The tests check the stored
record, returned cookie and order of deletion, insertion and delivery.
An invalid private field raises `BadMapError` before any store operation.

A client can miss a response after the store has changed. The
[commit tests](session_commit_cases.exs) run 28 scenarios against Plug
and generated Elixir in each consumer. Each uses a private ETS table
and a response adapter that records the status, headers and body. The
test captures callback order, exceptions and delivery notifications,
then makes a fresh request with the last cookie the client received.

| Failure | What the next request sees |
| --- | --- |
| Callback before persistence or failed deletion | The original count of 1. |
| Failed write | The original count of 1 for a normal write. A renewal already deleted the original, so the session is empty. |
| Callback after persistence or failed delivery | An ordinary write exposes the new count of 2 through the original cookie. A drop or renewal leaves that cookie pointing to no record. |
| Oversized cookie or newline in the cookie | The write has already succeeded. A renewed record exists under a new identifier the client never received. |

Read-only requests and ignored edits leave the stored count at 1. The
trace checks that neither calls the store's write or delete callback,
even when delivery fails. A successful response sets no cookie in
either case. Successful sends establish the baseline for all five actions. The
adapter simulates a delivery exception before it returns success. These
cases do not model a network disconnect after partial transmission.

### Session changes in compiled pipelines

The two builders compile the [same settings pipeline](session_pipeline_cases.exs).
Each starts with a blue theme and a French locale in ETS. The client either
continues to a final plug that adds a header or halts early. The caller sends
200 or 403 respectively. Halting skips later plugs but leaves the registered
callbacks in place.

For example, writing `"dark"` under `:theme` and then `"light"` under
`"theme"` changes a single key. The timing of those writes determines
which value the caller sees.

| When the write runs | Response body theme | Local result | Next request |
| --- | --- | --- | --- |
| Before the caller builds the response | light | light | light |
| Callback registered after fetch, before the store writes | blue | light | light |
| Callback registered before fetch, after the store writes | blue | light | blue |
| After delivery | blue | AlreadySentError | blue |

Before-send callbacks run in reverse registration order. In the third
row, the store's callback has already run and found no changes to save.
After delivery, clearing the session still returns an empty local session
while the next request keeps its original values.

The matrix covers seven edits, four timings, two halt outcomes and three
delivery methods (whole body, chunked and file), for 168 scenarios per
consumer. It checks status, headers, body, the local result, the ETS record
and a fresh request using the client's cookies. The other edits cover
explicit `nil` and `false`, deleting present and missing keys, clearing
the session and ignoring an edit.

### Overlapping session requests

Two tabs start with tea in the cart. Both fetch the session before
either sends a response. One adds cake and the other adds jam. With
ETS, the second write leaves tea and jam. Each request saved its own
snapshot, so the cake disappears. With signed or encrypted cookies,
each response carries its own cart. A browser applying both responses
in order keeps the last cookie it received.

The [overlap tests](session_overlap_cases.exs) cover all 25 ordered
pairs of read, write, ignore, renew and drop for each of the three
stores. They check the original cookie, both individual responses and
a shared cookie jar through fresh requests. They also compare response
bodies, cookie attributes, identifier reuse and remaining ETS records.

A pending ETS write can recreate the original record after a drop or
renewal. Two renewals create independent records. These observations
match Plug for the tested order of operations. The tests control when
each response commits and do not race individual ETS operations.

### Rolling session upgrades

The [handoff tests](session_handoff_cases.exs) alternate requests between
Plug and generated middleware, starting with each implementation in turn.
A test client takes the value from the response’s Set-Cookie header and
sends it alongside a language cookie in the next request. Both applications
run in one VM with a shared test secret or ETS table. Each initializes its
own middleware configuration.

Ten requests create a cart, add an item, read it, preview a change that
should be ignored, renew at checkout, read again, drop the session, check
the empty cart, then create and read a fresh one. Five configurations
cover ETS plus signed and encrypted cookies with either the default
serializer or JSON. Both starting orders give 100 requests per consumer.

Another 20 requests exercise a serializer upgrade in both directions.
A versioned reader rejects the old format and sees an empty cart. Reading
alone leaves the cookie intact, so the previous version can still read
the cart. An explicit write replaces the cookie. The other implementation
then reads it using the upgraded serializer. This models application
compatibility on test connections within one VM.

### Shopping cart sessions

The [cart application](cart.ex) uses the public session
and connection APIs. Each Mix consumer runs the same 24 requests for
two shoppers with ETS, signed cookies and encrypted cookies, over both
HTTP and HTTPS test connections. That gives 144 comparisons per consumer.
The shoppers share a store but use independent test clients. Each client
recycles only its own responses.

| Requests | Expected result |
| --- | --- |
| 1–8 | Each cart starts empty. Adding tea twice and cake once leaves the other shopper's coffee order unchanged. |
| 9–13 | A preview changes only the current response. Removing the cart preserves the locale. |
| 14–18 | Checkout renews the session and removes the order. Clearing the session also resets the locale. |
| 19–21 | Dropping a saved session expires its cookie. Dropping again after an empty read sends no cookie. |
| 22–24 | A before-send callback adds a gift after the response body is built. Only that shopper sees it on the next request. |

Tests check the expected JSON view and whether each response writes,
expires or omits a cookie. Status, headers and JSON bytes are compared
with upstream. The session cookie value is opaque. Its attributes,
including the Secure flag on HTTPS, remain in the comparison. The test
connections exercise scheme handling in-process without opening sockets.

### Cart sessions across Cowboy connections

The [socket client](cowboy_http.exs) runs the same [24 steps](cart.ex)
through the [shop route](cowboy_router.ex). Two shoppers share a connection
but have separate cookie jars. Every time a response sets or expires a cookie,
the client closes the socket and switches between HTTP/1.1 and HTTP/2.
Only the shopper's current cookie follows them to the new connection.
For example, checkout leaves an empty cart and the French locale. Clearing
the session restores English. A gift added during delivery first appears
on the following request.

Each run checks status 200, the decoded JSON cart and locale, and whether
the server omitted, wrote or expired the cookie. Both writes and expirations
check the name, path, HttpOnly, SameSite and scheme-dependent Secure flag.
The client discards expired cookies. This models browser behavior and makes
no claim about server-side revocation of a previously issued cookie.

| Build | Requests | Connections |
| --- | ---: | ---: |
| Plug 1.18.1 | 288 | 144 |
| Generated Plug with precompiled plug_cowboy | 288 | 144 |
| Generated Plug with Mix-built plug_cowboy | 288 | 144 |

Each build covers three stores, two schemes and two starting protocols.
Each 24-request run opens 12 connections across ten writes, one expiry and
the final reads. The cart handler is Elixir consumer code. The generated
package supplies the Plug session, connection and router APIs it calls.

## Validating idempotency keys

The [gate](key_policy/gate/main.temper) imports `check` from
[its library root](key_policy/main.temper) and `Decision` from the
[separately compiled validation library](key_policy/validation/main.temper).
The Mix consumer loads `key-validation` as a path dependency. The gate
reads the method and header values through the order client's HTTP adapter.
The root chooses which methods require validation and the sibling library
checks the number and content of the header values. This example
validates headers only. It does not store keys or replay responses.

| Method | Idempotency-Key | Status | Body |
| --- | --- | ---: | --- |
| POST or PATCH | Missing | 400 | missing key |
| POST or PATCH | One empty value | 400 | empty key |
| POST or PATCH | Repeated, including identical values | 400 | duplicate key |
| POST or PATCH | One nonempty value | 202 | saved |
| PUT or GET | Any | 202 | saved |
| HEAD | Any | 202 | Empty |

The [consumer test](key_policy_cases.exs) compares 35 inputs per build
with an Elixir policy running on upstream Plug. It checks the complete
response and halt flag, observes the save step only on accepted requests
and verifies one before-send callback per request in execution order.

A second test records the sent status outside the gate. After one missing
key, it tries a valid key and a duplicate from the same state. Both paths
report two responses. The accepted path retains one rejection while the
duplicate path reports two. The gate itself still takes only a connection.

## Calling Plug from Temper

The [order client](order_client/main.temper) is a separate Temper library.
Its policy imports the [HTTP module](order_client/http/main.temper) with
`let { Connection, putHeader, halt } = import("./http");`. The order gate
calls five existing connection functions through
[Elixir captures](order_client/http/_connected/). The client needs no custom
binding manifest. The [Mix check](mix_smoke.sh) builds the client and
compiles its generated module in each consumer alongside the generated
middleware dependency.

[The test](order_client_cases.exs) runs seven inputs with POST and HEAD.
It compares the full response and halt flag with an upstream Plug pipeline.
A final plug adds `x-finished` and sends 202 only if the order passes.
HEAD keeps the status and headers with an empty body.

| Input `x-order-id` | Status | POST body | Next plug |
| --- | ---: | --- | --- |
| Missing | 400 | missing order | Skipped |
| One empty value | 400 | empty order | Skipped |
| Two different values, two identical values, or empty plus nonempty | 422 | ambiguous order | Skipped |
| One value of `A-42` or `0` | 202 | accepted | Echoes the ID set by the client in the response |

The client keeps the same opaque type `C` from request to response.
For the order gate, three [method captures](order_client/http/_connected/Connection/) pass
the wrapped connection to Plug. The two remaining operations,
`putHeader` and `halt`, are ordinary connected functions.

```temper
@connected
export class Connection<C>(private conn: C) {
  public headers(key: String): List<String>;
  public fetchQuery(limit: Int): C;
  public parseForm(bodyLimit: Int, queryLimit: Int): C;
  public parseMultipart(limit: Int): C;
  public uploadName(key: String): String?;
  public uploadType(key: String): String?;
  public sendUpload(key: String): C;
  public overrideMethod(): C;
  public method(): String;
  public paramText(key: String): String?;
  public hasQueryParam(key: String): Boolean;
  public queryText(key: String): String?;
  public respond(status: Int, body: String): C;
  public beforeSend(callback: fn (C): C): C;
}
```

The callback must return the type of connection it receives. The order
policy captures its label when it registers the callback.

```temper
export let auditOrder<C>(conn: C, label: String): C {
  new Connection<C>(conn).beforeSend(fn (pending: C): C {
    putHeader<C>(pending, "x-order-audit", label)
  })
}
```

The compiler emits the HTTP module before its caller. In the generated
`Temper.Orders` module the closure calls the imported header operation.

```elixir
def audit_order(conn, label) do
  Temper.Orders.Http.Connection.before_send(Temper.Orders.Http.Connection.new(conn), fn pending ->
    Temper.Orders.Http.put_header(pending, "x-order-audit", label)
  end)
end
```

Eight more POST and HEAD requests put this callback between two observers.
Registering it leaves the original header intact. At send time the newest
observer sees the original value, then the oldest sees the captured label.
Both run once, even when the gate sends an error and halts. Another case
checks that registering after send raises the connection module’s
`AlreadySentError` and preserves the response. The test compares the
exception message and the complete adapter response with upstream.

Twelve failure cases use a carriage return or newline in the audit label
with POST and HEAD requests headed for 202, 400 or 422. The newest
observer sees the pending status. The audit callback then raises
`InvalidHeaderError`. The older observer never runs and the adapter
has no response. Each case retries from the connection saved before
registration, keeping its adapter reference. With a corrected label both
observers run once in reverse registration order. The adapter records
the expected status and one corrected audit header, and the original
connection still has no audit header. HEAD responses have empty bodies.

Two more cases prepare a POST and a HEAD request in one process, finish
them in reverse order and compare both responses.
Each retains its own order ID, audit label and body behavior.

The host functions and class have no interpreter implementation. Both Mix consumers
run the same generated client against their respective connection structs.
The type parameter preserves the caller’s type in Temper. It cannot
guarantee an arbitrary Elixir value is a valid connection.

### Order requests over Cowboy

The [wire tests](cowboy_http.exs) run the same compiled order client
and [upstream gate](order_reference.ex) used by the adapter tests.
Cowboy 2.12 combines repeated header lines **before** the gate sees
them. The gate counts the values Plug provides.

| Incoming `x-order-id` | Values in Plug.Test | Values over HTTP/1.1 and HTTP/2 | Status in Plug.Test / Cowboy |
| --- | --- | --- | --- |
| Missing | `[]` | `[]` | 400 / 400 |
| One empty line | `[""]` | `[""]` | 400 / 400 |
| Separate lines for A and B | `["A", "B"]` | `["A, B"]` | 422 / 202 |
| Separate lines for A and A | `["A", "A"]` | `["A, A"]` | 422 / 202 |
| Empty line followed by B | `["", "B"]` | `[", B"]` | 422 / 202 |
| One value of A-42 or 0 | One value | One value | 202 / 202 |

A single line containing `A, B` also returns 202 over Cowboy. The
application cannot tell this input apart from two original lines by
calling `get_req_header/2`. Applications that require a single order
identifier should validate its syntax after header normalization.

Each connection carries 16 order gate requests, alternating HEAD and POST. HEAD
keeps the corresponding POST content length and sends an empty body.
On HTTP/2, two additional requests run first. Stream 1 registers the
audit callback and sends 103 Early Hints before waiting for its body.
Stream 3 rejects a missing ID with 400. Only then does the client
finish stream 1, which returns 202. Each response carries its own
audit label. Only successful responses have the completion header.

[verify.sh](verify.sh) compares status, body and sorted response
headers, including repeated fields. It checks the Date field's length
and excludes its changing value from the comparison. The native VM
compares against the upstream responses saved by the host VM in the
same temporary workspace. Two listener adapters over TCP and verified
TLS yield 64 HTTP/1.1 and 72 HTTP/2 final responses per implementation.
Upstream, host and native together handle **408 final responses and
12 informational responses**.

### Recovering file and chunk responses

The [Temper order client](order_client/main.temper) chooses the response
and calls the [connected HTTP methods](order_client/http/main.temper).
The listener supplies a trusted file path. The request selects only a
mode. The generated client calls Plug through four additional typed method
captures. [Contract tests](order_contracts.exs) check the resulting BEAM
signatures in each profile.

| Mode | Plug operation | GET result for the six-byte fixture |
| --- | --- | --- |
| `response` | `send_resp/3` | 200 and `initial` |
| `file` | `send_file/3` | 200 and the entire file |
| `tail` | `send_file/5` | 206 and `80 02 03` from offset three |
| `range` | `send_file/5` | 206 and `ff 01 80` from offset one |
| `chunks` | `send_chunked/2` then `chunk/2` for each part | 200 and two binary chunks |
| Unknown mode | `send_resp/3` | 404 and `unknown export` |

The [Elixir harness](order_delivery_inputs.exs) supplies a count, an
indexed producer of binary iodata, native reply operations and a single
`chunk/2` operation. The example client's `export_order/8` replaces
`export_order/7`, which accepted an already populated list. Temper asks
for the next part only after the previous write succeeds.
The [upstream comparison](order_reference.ex) uses `Enum.reduce_while/3`
and calls Plug directly. Six direct GET and HEAD cases cover ordinary
responses, tails and unknown modes. Non-file cases receive a missing path
and a writer that fails if invoked in the adapter tests.

The [chunk adapter](chunk_transport.exs) records the exact iodata for
each write. Fourteen GET and HEAD inputs cover no chunks, nested empty
chunks, acknowledgements without a new connection, successful writes and
rejections on writes one through three. Empty iodata reaches no adapter.
On rejection the caller gets the original `{:error, reason}` including
binary details. No later write occurs. The owner receives exactly one
notification when the stream starts.

[Portable tests](order_client/exports.test.temper) record each producer
index in a captured `ListBuilder`. A failed initial reply leaves the log
untouched. A rejected second write records only indices 0 and 1, and a
new export starts at 0. Two inline producers share the same log across
a rejection and a retry. The second producer reads lengths 3 and 4 and
returns parts that sum to 7. The [compiler generates private helpers](../../README.md#captured-state-through-an-exported-callback-parameter)
for those tests. The production Elixir checks the reply before calling the producer.

```elixir
  defp write_next(current, index, count, produce, failed, write) do
    if ((index >= count) or failed.(current)) do
      current
    else
      next = write.(current, produce.(index))
      write_next(next, temper_wrap((index + 1), 32), count, produce, failed, write)
    end
  end
```

Twelve further adapter inputs use a file reader on GET and HEAD.
The checks compare each pull and write in sequence, including an empty
source, complete reads, failed writes and exceptions on the first or
second read. One source would raise on its third read but the second
write fails first. The caller must see the adapter error and the reader
must close. The harness monitors the file process in every case.

Six additional requests per listener and implementation exercise empty,
mixed and file-backed streams over GET and HEAD. The mixed stream includes
non-UTF-8 bytes and a list with a binary tail. Both nonempty streams
return all six bytes in order on GET. HEAD returns no body.

The [Cowboy checks](cowboy_http.exs) also pause a file producer before
its second read. After receiving `00 ff`, the client closes an HTTP/1.1
socket or resets an HTTP/2 stream. Monitors confirm the worker and file
process terminate without a second read. A subsequent HTTP/2 stream on
the same socket must deliver the complete file using the existing HPACK
tables. Across two listeners, TCP and TLS, and three implementations
these are **24 cancellations and 12 complete follow-ups**.

**Why specify a length for the last record?** Plug.Test reads to EOF
with `send_file/4`. Six additional adapter checks compare offsets 0, 3 and
5 on GET and HEAD using that connected method directly. Pinned
plug_cowboy expands `:all` to the full file size even at a nonzero offset.
At offset three the live HEAD check observed Content-Length 6 instead of
3. The client therefore uses `send_file/5` with an explicit count for both
slices of the fixed six-byte export. The low-level binding preserves
Plug's behavior.

The [adapter checks](order_delivery_cases.exs) also run GET and HEAD with two
chunks, a complete six-byte binary file and a three-byte range beginning at
offset one. A further 22 cases test failures. Each retry starts from an
immutable connection saved before the failed registration or delivery.

| Failure | Callbacks observed | Result before retry |
| --- | --- | --- |
| Invalid audit header | The inner observer sees `:set_file` or `:set_chunked`. The audit raises before the outer observer runs. | No delivery or sent notification |
| A hook replaces the response with an oversized cookie pending | The outer observer sees `:set` and 409. | The final state check raises `ArgumentError` before cookie encoding. |
| A 4,097-byte cookie value with the original state | Both observers see the prepared state and status. | `CookieOverflowError` precedes any file read or sent notification. |
| Missing file on GET | The audit completes before the adapter tries to open the file. | The adapter raises `File.Error`. Creating the file allows a retry on the same connection. |
| Missing file on HEAD | The audit completes. | The test adapter skips the file read and sends an empty body immediately. |

A successful attempt notifies the owner once. The test adapter exposes
chunk bytes on the returned connection. File responses also appear in
`sent_resp/1`. HEAD always suppresses the body.

The [Cowboy tests](cowboy_http.exs) exercise the same failure inputs on
persistent connections. Cowboy checks file metadata even for HEAD.
The handler recovers from a missing path by selecting the existing file.
Each retry must return one `x-recovered` header naming the failure and
one corrected audit value. No cookie from the failed attempt may reach the client. The next request uses the same connection.

| Delivery | GET body in hexadecimal | Framing on GET and HEAD |
| --- | --- | --- |
| Two chunks | `00 ff 01 80 02 03` | HTTP/1.1 uses chunked encoding. HTTP/2 omits Transfer-Encoding. Neither supplies Content-Length. |
| Whole file | `00 ff 01 80 02 03` | 200 with Content-Length 6 |
| File range | `ff 01 80` | 206 with Content-Length 3 |

Eight more inputs use the [same callbacks](order_delivery_inputs.exs)
in the test adapter and on the wire. An inner hook replaces the response
with status 409 and an oversized cookie. The next hook sees the changed
state, restores the prepared mode and overwrites the cookie. The audit
hook still runs. This succeeds in **one send** because Plug validates the
final state after all hooks have finished.

| Repaired delivery | Status | GET body |
| --- | --- | --- |
| Ordinary response | 202 | `repaired` |
| Two chunks or whole file | 202 | The original six bytes |
| File range | 206 | The original three bytes |

HEAD keeps the headers and suppresses the body. Each result has one
`export=ready` cookie, one `x-repaired` header and no retry marker.
The test adapter must notify the owner exactly once.

### Which request owns a response?

Another 16 adapter inputs run the sender and two request owners in
three separate processes. A before-send hook substitutes the other
request's owner and adapter. The two requests use opposite HTTP methods
so a redirected chunk would change the observed body. Each owner checks
its mailbox after a message from the sender, which also sent the delivery
notifications. This makes the ordering deterministic without sleeps.

| Observable result | Valid final state | Hook leaves the state unset |
| --- | --- | --- |
| Original request | One sent notification and delivery through the original adapter | No notification or response |
| Other request and sender | Neither receives a sent notification or response | Neither receives a sent notification or response |
| Caller | Returned connection keeps the other owner and the callback's status and headers | Raises `ArgumentError` |

All 84 adapter inputs run in both side-by-side consumers and the packaged
replacement. The eight successful swaps also run over Cowboy. The hook
supplies a test adapter, but the original socket still receives the
response. GET receives `callback` for ordinary sends and the original
binary bytes for chunks, files and ranges. HEAD receives no body.
Ranges retain status 206 and the other sends use 201.

Each of the eight combinations of listener adapter, protocol and TLS
setting receives 50 requests per implementation. Across upstream Plug,
generated host and native builds this adds **1,200 complete responses**,
separate from the cancellation and follow-up checks and the order gate counts above.

### Order search over Cowboy

The [search policy](order_client/search/main.temper) is a second Temper
module that imports the same [HTTP API](order_client/http/main.temper).
The sample endpoint accepts a nonempty text parameter named `q`. It
echoes the decoded value on GET. HEAD sends the corresponding length
with an empty body. The 64-byte limit and the choice of 422 for nested
values belong to this sample application.

```temper
let fetched = new Connection<C>(conn).fetchQuery(64);
let request = new Connection<C>(fetched);
let term = request.queryText("q");
```

The generated Elixir uses the connection returned by Plug. It contains
both the query parameters and the merged parameters.

```elixir
fetched = Temper.Orders.Http.Connection.fetch_query(Temper.Orders.Http.Connection.new(conn), 64)
request = Temper.Orders.Http.Connection.new(fetched)
term = Temper.Orders.Http.Connection.query_text(request, "q")
```

The [host fetch method](order_client/http/_connected/Connection/fetchQuery.ex)
uses `&OrderPlug.Conn.fetch_query_params(&1, length: &2)`. The compiler
emits `OrderPlug.Conn.fetch_query_params(value, length: input_limit)`.
A 65-byte query exceeds the 64-byte limit and produces HTTP 414.
The compiler generates the binary lookup
and key check from `binary_entry(:query_params)` and `has_key(:query_params)`.
Temper uses the key check when the lookup returns null, distinguishing
a missing key from a list or map. The [consumer check](order_contracts.exs)
verifies the status, body and halt flag for missing, nested, empty and
valid parameters in both connection profiles.

| Query | HTTP status | GET body |
| --- | ---: | --- |
| No `q` | 400 | missing query |
| `q` or `q=` | 400 | empty query |
| `q=old&q=new` | 200 | new |
| `q=a+b%2Bc` | 200 | a b+c |
| `q[]=a&q=b` | 200 | b |
| `q=first&q[]=last` or `q[name]=a` | 422 | expected text |
| `q=%GG` | 200 | %GG |
| `q=%FF` or `%FF=x` | 400 | invalid query |
| `q=` followed by 21 copies of `%41` | 414 | query too long |

The [adapter checks](order_search_cases.exs) compare all 24 inputs
on GET and HEAD, plus one merged parameter case and two cached queries.
A prior body value wins in `params`, while the policy reads `query_params`.
Once fetched, the original query stays cached even if the raw query
changes. Invalid UTF-8 and oversized queries raise `InvalidQueryError`
before callbacks run or a response reaches the adapter. The tests
compare the exact exception message and status.

The [Cowboy fixture](cowboy_http.exs) dispatches search before the
general parser can cache the query. Its Elixir error handler sends
the 400 or 414 response on the connection carrying the audit callback.
Each order connection then checks 48 search responses, including a
valid request immediately after each decoding or length failure.
Per connection the [input matrix](order_search_inputs.exs) produces
26 successes, 14 bad requests, two length errors and six 422 responses.

Two adapters, HTTP/1.1 and HTTP/2, and cleartext and verified TLS
give eight connections per implementation. The three implementations
produce **1,152 search responses** in addition to the order gate checks.

### Order note previews

The [Temper handler](order_client/notes/main.temper) parses a URL-encoded
POST and reads two nullable strings from the merged parameters. For
`/notes/42?id=query&note=old` with body `id=body&note=tea+time`, the path
wins for the ID and the body wins for the note. The response is
`200` with body `42: tea time`. The fixture supplies the path ID.
Existing parameters take precedence over the query when the body omits
that field.

| Input change | Observable result |
| --- | --- |
| Omit Content-Type | Body ignored, response `42: old` |
| Send `text/plain` | 415 even with a valid query note |
| Send `note[]=tea` | 422 because the merged value is a list |
| Send `note=` | 400 for an empty string |
| Send `note=%FF` | 400 for invalid form encoding |
| Send a 65-byte query and invalid form | 414 before form decoding |

The [adapter tests](order_form_cases.exs) compare 71 cases with upstream
Plug, including the separate parameter maps, merged values, halt flag,
response headers and body. The before-send callback runs once on each
reply. Parser exceptions leave the adapter unsent and the callback
untouched.

POST, PUT, PATCH and DELETE parse eligible forms. GET, HEAD, OPTIONS and
PROPFIND use the query value even with a malformed form or unsupported
media type. A second read of the test connection verifies that skipped
bytes remain available. HEAD suppresses the response body on the wire
while retaining the length of the corresponding response.

#### Earlier middleware and cached parameters

The [Temper client](order_client/main.temper) runs an outer parser with
a 256-byte limit before the same preview handler with a 64-byte limit.

```temper
export let previewAfterForm<C>(conn: C): C {
  let parsed = new Connection<C>(conn).parseForm(256, 256);
  preview<C>(parsed)
}
```

The generated Elixir passes the updated connection into the second stage.

```elixir
def preview_after_form(conn) do
  parsed = Temper.Orders.Http.Connection.parse_form(Temper.Orders.Http.Connection.new(conn), 256, 256)
  Temper.Orders.Notes.preview(parsed)
end
```

A later parser reuses fetched fields. Choose the effective limit at the
first stage that parses each input. The 18 [cached cases](order_form_inputs.exs)
include both real parsing stages and maps supplied by the fixture.

| Earlier middleware | Request | Preview result |
| --- | --- | --- |
| Fetch query | 256-byte query, form omits note | 200 with the full query note |
| Fetch query | 257-byte query, valid form | 414 from the first stage |
| Parse form | 256-byte form | 200 with the full form note, zero bytes left |
| Supply body map | Invalid form bytes | 200 with supplied note, all bytes left |
| Supply empty body map | Query and form disagree | 200 with query note, all bytes left |
| Supply body map | Invalid query | 400 before preview sends |
| Supply query and body maps | Invalid query and form | 200 with supplied note, path ID still wins |

The test adapters compare the exact remaining bytes. The live fixture
counts them in a before-send callback and reports only the count in
`x-unread-bytes`. Nine requests consume the body and five leave it
untouched. Four parser errors skip the callback and the error handler
sends the response without attempting another read.

#### Delivery at the form limit

The test adapter raises a 413 on a 65-byte form. **The 64-byte parser
setting is not a strict wire limit.** The pinned Cowboy adapter checks
its remaining budget after an unfinished read and accepts a completed
read. With a read threshold of 65 bytes, the [live test](cowboy_http.exs)
sends the same 65 bytes (`note=` followed by 60 letters) three ways.

| Delivery | Response | Connection behavior |
| --- | --- | --- |
| Complete 65-byte request | 200 with all 60 letters | Next request succeeds |
| Declare 66 bytes, hold the last byte | 413 before the last byte | HTTP/1.1 skips the released tail. HTTP/2 resets the stream with NO_ERROR. A valid follow-up returns 200 on the same socket. |
| Omit the length and withhold the end marker | 413 | Cowboy closes the unfinished chunked HTTP/1.1 connection or resets the open HTTP/2 stream with NO_ERROR. |

The [shared matrix](order_form_inputs.exs) runs 48 method and media checks,
18 cached cases and four delivery and recovery checks per connection.
The fixture checks the audit header on all 70 responses. Each connection
returns 45 successes, nine 400s, two 413s, three 414s, six 415s and five
422s. Eight connections per implementation across upstream Plug and the two
generated builds give **1,680 responses**.

### Order submissions and method override

A browser posts `_method=pAtCh&id=body` to the submission route for
order 42 with query `_method=DELETE&id=query`. The response is 200
with body `amended 42` and header `x-effective-method: PATCH`.
Plug reads the override from the parsed POST body. The router supplies
the order ID from the path.

The [Temper client](order_client/main.temper) prepares the connection
before routing and records its effective verb when the response is sent.

```temper
export let prepareSubmission<C>(conn: C): C {
  let parsed = new Connection<C>(conn).parseForm(64, 64);
  let routed = new Connection<C>(parsed).overrideMethod();
  new Connection<C>(routed).beforeSend(fn (pending: C): C {
    let method = new Connection<C>(pending).method();
    putHeader<C>(pending, "x-effective-method", method)
  })
}
```

Generated Elixir from the downstream Mix consumer

```elixir
def prepare_submission(conn) do
  parsed = Temper.Orders.Http.Connection.parse_form(Temper.Orders.Http.Connection.new(conn), 64, 64)
  routed = Temper.Orders.Http.Connection.override_method(Temper.Orders.Http.Connection.new(parsed))
  Temper.Orders.Http.Connection.before_send(Temper.Orders.Http.Connection.new(routed), fn pending ->
    method = Temper.Orders.Http.Connection.method(Temper.Orders.Http.Connection.new(pending))
    Temper.Orders.Http.put_header(pending, "x-effective-method", method)
  end)
end
```

The [same routes](order_submission_routes.ex) compile against both
routers. They report the selected action without storing an order.

| Request | Observable result |
| --- | --- |
| POST with query-only override, a list, or an unsupported verb | 201 and `Location: /orders/42` |
| POST with `_method=PUT&_method=PATCH` | 200 and `amended 42` |
| POST with `%5Fmethod=de%6Cete` | 200 and `cancelled 42` |
| PUT with `_method=DELETE` | 200 and `replaced 42` |
| GET, HEAD or OPTIONS | 405 and an Allow header listing the four accepted methods |
| Invalid query, invalid form or unsupported media type | 400 or 415 before dispatch, no effective-method header |

The [adapter test](order_submission_cases.exs) checks parameter maps,
response bytes, exceptions and callback timing. Each live connection runs
[28 submissions](order_submission_inputs.exs) with 13 creates, nine updates
or cancellations, three method rejections and three parser failures.
Eight connections per implementation across upstream, generated host
and generated native builds give **672 responses**.

### Order state across clients

The [Temper application](order_client/main.temper) takes a snapshot and
returns a change. Its two classes compile to immutable Elixir structs.

```temper
export class Order(public note: String, public revision: Int) {}
export class Change(public next: Order?, public status: Int, public body: String) {}
```

POST creates revision 1. PUT replaces the note and PATCH appends a line.
Each successful edit increments the revision. DELETE removes the order.
The application takes the order ID from the path and the note from the
parsed body. The existing submission pipeline applies method overrides
before the transition.

| Client | Request | Observed result |
| --- | --- | --- |
| HTTP/1.1 | Create A with `note=first&id=B` | 201 and `1: first` |
| HTTP/2 | Try to create A again | 409 and `already exists` |
| HTTP/1.1 | Read A | 200 and `1: first` |
| HTTP/2 | Append ☕ to A via POST override | 200 with both lines at revision 2 |
| HTTP/1.1 | POST `_method=DELETE&note=%FF` | 400 and `invalid form` |
| HTTP/2 | Read A | Both lines still present at revision 2 |

The [26-step workflow](order_book_inputs.exs) also checks invalid edits,
unsupported methods, replacement, cancellation, recreation and isolation
between IDs. Two connected clients alternate requests. Four client pairs
per implementation cover both adapters over cleartext and TLS. The upstream
Elixir model and both generated builds yield **312 live responses**.

The [fixture](order_book.ex) stores snapshots in a listener-local ETS
table. The [adapter tests](order_book_cases.exs) submit 16 concurrent
appends, check revisions 2 through 17 and read back every note exactly once.

The adapter tests also run the 26 requests with [response counters](order_client/responses.temper).
Two clients share the order book and start from the same immutable snapshot.
Each passes only its own most recent snapshot to `Orders.record_response/2`.
After every response the test checks the request count, error count and
current consecutive error count against that client's status history.
The [outcomes module](order_client/outcomes/main.temper) owns the current
streak. The [history module](order_client/history/main.temper) imports
the initial streak and tracks the longest run seen by that client.
Each update must leave the previous snapshot available for reading. A
fresh run starts at zero even while earlier snapshots are still in use.

Both Mix consumers also run the [Temper tests](order_client/responses.test.temper)
compiled alongside the client. Status codes 399, 400, 503 and 204 produce
streaks of 0, 1, 2 and 0. The second test starts with a peak of two,
raises it to three, then checks that a successful response resets only
the current streak. The original value imported by the test and the
copy held by History both stay at zero.

#### Conditional order edits

GET, HEAD and successful creation return a strong ETag. Clients can use it
in `If-Match` to protect edits. [Temper](src/negotiate.temper) now evaluates
both headers against the current ETag in one call. The first result says
whether the strong precondition passed. The second says whether weak
comparison excluded the representation. With no current order, neither
wildcard matches. With no required tag, the strong check passes.

The generated Elixir accepts a nullable tag and returns a pair.

```elixir
def order_preconditions(required, excluded, tag) do
  if is_nil(tag) do
    {(required === []), false}
  else
    allowed = ((required === []) or catalog_matches(required, tag, false))
    {allowed, catalog_matches(excluded, tag, true)}
  end
end
```

The [Elixir adapter](order_book.ex) reads the headers once and calls
the matcher inside the retry loop. Upstream Plug uses an
[independent Elixir matcher](reference_offers.exs).

The store compares a generation number on each write. A conflict retries
the transition and validator check against the latest state. A deletion
keeps the generation with an empty snapshot. Recreating the same note at
revision 1 therefore gives a different ETag. This guarantee lasts for
the listener's lifetime. The test store has no restart durability.

| Request sequence | Result |
| --- | --- |
| Create with `If-Match: *` while absent | 412 |
| Append using only a weak tag | 412 with no change |
| Append using a list containing the strong tag | 200 and a new revision |
| Replace or delete with the previous tag | 412 and the edited note survives |
| Submit invalid text with the current tag | 422 and the validator stays current |
| Replay the first tag after deletion and recreation | 412 even with identical content |

The adapter tests repeat the 16-writer workload with one shared validator.
Exactly one append commits and the other 15 receive 412. The live test
holds an HTTP/2 PATCH body after 100 Continue, commits an HTTP/1.1 PATCH
using the same tag, then releases the delayed body. HTTP/2 receives 412
and reads back only the winning edit.

Each client pair runs 20 conditional requests and three exchanges for
the overlapping edits, producing 276 additional final responses across
four pairs and three implementations. Together with the original workflow
that gives 588 responses before the cache checks.

#### Revalidating cached orders

The [Temper transition](order_client/main.temper) uses GET to select
the representation for HEAD. The connection still carries HEAD when
the before-send callback runs. Plug suppresses the body and Cowboy
reports the length the GET representation would have had, including
the byte length of multibyte text.

The [cache workflow](order_book_inputs.exs) captures real response tags
and reuses them across requests from the two clients.

| Input | Response |
| --- | --- |
| GET or HEAD with a matching weak or strong If-None-Match | 304 with the current ETag, no body, Content-Length or Transfer-Encoding |
| Both conditions match on GET | 304 |
| If-Match fails and If-None-Match matches | 412 because the strong precondition takes precedence |
| PATCH or overridden DELETE excluded by If-None-Match | 412 with no change to the order |
| HEAD with a stale tag after replacing tea with ☕ | 200 with the new ETag and a six-byte Content-Length |
| GET with the old tag after deletion | 404 |
| GET after recreating the same note with the same displayed revision | 200 with a fresh ETag |

Each pair adds 26 requests, including eight 304 responses. Across four
pairs and three implementations, the additional 312 responses bring the
order state total to 900 live responses before retries.

#### Retrying conditional writes

The same [13 requests](order_book_inputs.exs) run through the adapter tests,
the OTP client and paired HTTP/1.1 and HTTP/2 connections. Each pair runs
over HTTP and HTTPS with each Cowboy adapter. The retries and follow-up
operations bring the running total to 88 responses per pair.

In the [adapter tests](order_book_cases.exs) and on the wire, a weak exclusion
blocks an append even when the strong tag appears in a matching list.
Correcting the exclusion allows exactly one append. Replaying that request
returns 412. Subsequent reads check the revision, text and ETag after both
the replay and a blocked DELETE. After a successful DELETE, a POST requiring
both wildcards fails and the order stays absent.

#### When validation and preconditions both fail

The client sends a stale `If-Match` together with an `If-None-Match` that
matches the current order. The expected response depends on how far the
request gets through the order pipeline.

| Input | Status | Effective method header |
| --- | ---: | --- |
| Invalid UTF-8 in PATCH or a POST overriding DELETE | 400 | Absent |
| OPTIONS | 405 | OPTIONS |
| Duplicate creation | 409 | POST |
| Empty, nested or missing note | 422 | PATCH or PUT |
| Otherwise valid append | 412 | PATCH |

After each rejection the other connection reads the same revision and
validator. A final append with the current tag advances the revision once.
The [Temper tests](order_client/conditions.test.temper) also exercise
validation with all four combinations of the two validator results.
The host smoke script runs them in the interpreter and both Mix consumers
run their generated ExUnit equivalents.

These 21 requests bring each pair to 109 responses. Across four pairs
and three implementations (upstream, generated host and native), the
paired workflow checks **1,308 live responses**.

### Multipart order attachments

The [Temper handler](order_client/main.temper) selects a single file
from the parsed body. A query parameter named `file` cannot substitute
for an upload. The [connected methods](order_client/http/_connected/Connection/)
use the compiler's [struct entry binding](../../README.md#connected-classes)
to read filenames and content types from either build's upload struct.
The filename crosses into Temper as URL-safe Base64 text. The response
carries that value in `x-upload-name` and the original bytes in the body.
The [consumer check](order_contracts.exs) supplies a filename containing
NUL and invalid UTF-8 bytes directly to the wrapper. It also verifies that
a list and a plain map made from the same upload return no metadata.
Reading the file and transferring ownership still use host operations.

| Input | Response |
| --- | --- |
| No file, a text field, an empty filename or a list of files | 422 |
| A named zero-byte file | 200 with an empty body |
| File with no media type or application/octet-stream | 200 with the original bytes |
| File marked text/plain | 415 |
| Two file parts with the same key | 200 with the second file |
| File followed by invalid UTF-8 in a text field | 400 |
| 32,767 file bytes, then a separate request with 32,768 | 200 then 413 |

The example sets a 32,768-byte multipart budget. Plug requires a positive
remaining budget at completion. The connected sender reads the bounded
file before the request exits and passes an owned binary to `send_resp`.
This avoids requiring a transport to open a temporary path after cleanup.
Larger uploads need a separate streaming or ownership-transfer strategy.

The [adapter check](order_attachment_cases.exs) holds each request process
open, compares the contents of all 13 temporary files across 15 cases,
then verifies their removal after exit. This includes overwritten and
rejected files. The [live matrix](order_attachment_inputs.exs) checks
all 256 byte values, a partial boundary, a UTF-8 filename, responses
spanning multiple HTTP/2 frames and a successful retry after rejection.
Each connection ends the sequence with no new upload files left behind.
Eight connections across each of three implementations give **360 live
attachment responses**.

#### Queued attachment collection

The same [Temper validation](order_client/main.temper) supports immediate
delivery and handing a file to a worker. The caller supplies the worker.
The [connected function](order_client/http/_connected/transferUpload.ex)
calls `give_away` and forwards the path only after ownership transfers.

```temper
export let queueAttachment<C, W>(conn: C, worker: W): C {
  withAttachment<C>(conn, fn (named: C): C {
    let request = new Connection<C>(named);
    if (transferUpload<C, W>(named, "file", worker)) {
      request.respond(202, "queued")
    } else {
      halt<C>(request.respond(409, "ownership lost"))
    }
  })
}
```

The downstream compiler emits this Elixir function.

```elixir
def queue_attachment(conn, worker) do
  with_attachment(conn, fn named ->
    request = Temper.Orders.Http.Connection.new(named)
    if Temper.Orders.Http.transfer_upload(named, "file", worker) do
      Temper.Orders.Http.Connection.respond(request, 202, "queued")
    else
      Temper.Orders.Http.halt(Temper.Orders.Http.Connection.respond(request, 409, "ownership lost"))
    end
  end)
end
```

The [test queue](order_queue.ex) uses a temporary worker and a
listener-local ETS table. The worker monitors the request process.
After that process exits, the test verifies that the worker still owns
a readable file and that any overwritten file has disappeared. A GET
takes the job from the table once. The worker reads the bytes and exits.
Plug then removes its temporary file.

| POST payload | POST result | First GET | Second GET |
| --- | --- | --- | --- |
| Two files with the same field name | 202 | 200 with the second file | 404 |
| Binary file, worker killed after handoff | 202 | 410 | 404 |
| File marked text/plain | 415 | 404 | 404 |
| Text field in place of a file | 422 | 404 | 404 |
| Named empty file | 202 | 200 with zero bytes | 404 |

The [adapter checks](order_attachment_cases.exs) also try to queue an
already transferred file. The previous owner gets 409. The new owner
can still read the original bytes and the rejected recipient gets no
path. The [five workflows](order_attachment_inputs.exs) each use three
requests on eight connections per implementation, giving **360 live
responses** across the three implementations. This harness tests process
lifetime and single collection. It provides no durable queue or retry
after collection.

#### Tracking upload status with an opt-in actor

The [attachment tests](order_attachment_cases.exs) start a generated
[JobStatus actor](order_client/jobs.temper) for accepted uploads. A queued
job has a nullable filename set to `nil`. The first matching `Ready` event
supplies the filename. The test decodes the actual filename from the response header, sends a
`Ready` event after the request process exits and sends `Finish` with
the collection outcome. The actor records `collected` or `failed` and
closes. The existing queue worker retains ownership of the file.

A separate case [cancels the tracker](../../README.md#local-cancellation-and-rfc-665)
after `Ready` and waits for its exit. The worker stays alive and the file
remains on disk. The first collection returns the original bytes and
removes the file. The second returns 404. The test compares the responses
with the same upload through upstream Plug without a tracker.

The separate [registry tests](order_actor_cases.exs) cover Unicode job
keys, invalid text, missing and extra actor fields, raw OTP requests,
send-only handles and name release.
Sixteen tasks claim the same job ID. One publishes its initial state and
the other fifteen receive `{:error, :already_registered}`. Stopping the
registry with a request pending returns `{:error, :shutdown}` to its
caller. Killing just the registry partition returns `{:error, :killed}`
to the waiting caller. Each test pauses the appropriate supervisor so a
new claim runs during the outage. Both claims return
`{:error, :not_started}`. After recovery, the same key can name a fresh job.
Old handles return `{:error, :noproc}` and the unnamed job
continues to serve snapshots.

The [portable transition test](order_client/jobs.test.temper) runs on
the interpreter and generated Elixir. Early finishes and unrelated events
leave the job alone. Once accepted, the first filename and terminal outcome
survive retries. The original queued and ready values remain available.

The OTP checks suspend a real worker to control message order without
sleeps. A zero-timeout await drops its reply address. The queued upload
still runs, and a second upload cannot replace its filename. A close
after two events allows both replies to be read after the close acknowledgement.
A later snapshot sent to the suspended worker fails with `{:error, :normal}`.
These ordering assertions apply to messages from one caller.

Killing a suspended worker fails eight callers with `{:error, :killed}`.
Another upload can still finish. Reusing the failed job's name creates a
fresh state, and the original sender and owner cannot change or close it.

## Compiling pipelines

The [Temper fold](src/builder.temper) runs when the consumer compiles.
It takes Plug's reversed list of declarations and wraps the accumulated
syntax in each successive step. The [Elixir macros](../../src/builder.ex)
supply the syntax for local functions, initialized modules and modules
whose `init/1` must run on each request.

For example, the compiled code behind these declarations calls the parser
first. A halt skips both initialization and execution of the next plug.

```elixir
defmodule FormPipeline do
  use Temper.Plug.Builder, init_mode: :runtime
  plug Temper.Plug.Parsers, parsers: [:urlencoded]
  plug Temper.Plug.MethodOverride
end
```

The upstream runner checks that the builder calls the portable fold and
the compiled sample directly calls the module plug. It exercises the
generated builder in the router, logger and telemetry suites. The local
tests also check guards, nested option references, invalid modes and halt
logging. Builder imports `Plug.Conn` into the caller in the default profile
and `Temper.Plug.Conn` in the native connection profile.
The `plug_builder` binding requires a generated `assign/3` for
`copy_opts_to_assign`. Routers with no `builder` entry keep using
upstream Plug.Builder for compatibility.

## Compiling route declarations

[Portable route policies](src/routes.temper) classify segments and validate
parameter names, suffixes and final globs. An opaque result lets the same
code return a string in a Temper test or assemble quoted syntax in Elixir.
The host supplies the last Unicode grapheme for prefix matching. The
[Elixir binding](../../src/router_utils.ex) preserves the caller's variable
context and Plug's quote metadata. Use it only with trusted route definitions
because parameter names become atoms. Request paths are decoded separately.

The local suite checks full syntax trees against Plug and evaluates a
generated matcher with multiple suffix guards, a Unicode prefix and a glob.
The upstream runner changes the utility call target while preserving expected
syntax tree metadata.

The [generated router](../../src/router.ex) uses Temper.Plug.Builder to assemble
the pipeline. Its compile hook removes the router macros before Builder
emits the runtime call to `match/2`. Temper chooses a wildcard, literal
method or guard for each clause. Path variables are decoded before matching.
Private and assign updates happen during matching so intervening plugs
can see them before dispatch. The selected callback runs inside a telemetry
span, with failures reraised through the generated exception wrapper.

Both builds match Plug's 23 router function and macro exports. Three
helpers participate directly in compilation and dispatch.

* `__route__/4` returns the nine elements used to emit a match clause.
  It preserves Plug.Router's variable and guard contexts and the distinct
  contexts used by Router.Utils and caller captures. The five Mix checks
  include 54 combinations of methods, paths, guards and options. They compare
  complete syntax trees or the exact error when a suffix conflicts with a guard.
* `__to__/2` registers each target and its options in the caller's
  `@plug_router_to` map. The compile hook emits one private callback per
  registration. Static module targets initialize after all declarations.
  Runtime targets initialize at each dispatch. Local functions receive
  their original options. The timing test changes a process value between
  declaration, compilation, matching and two successive dispatches.
* `__put_route__/3` uses [nestedRoute](src/routes.temper) to append a path
  and stores the new callback in the connection. Each consuming router now
  emits its own dispatch function. The upstream harness checks that the
  compiled routes call the generated helper, telemetry and exception wrapper.

The router suite redirects the router, test client, error handler and
wrapper exception module names. The native profile also redirects the
router test's parser so it can consume the generated struct. BEAM imports verify the generated
match, dispatch and forwarding paths. The Mix consumer also runs
a parser followed by two nested routers. Forwarding keeps the captured
glob in path parameters and restores the original request path.

```elixir
defmodule Reports do
  use Temper.Plug.Router
  plug :match
  plug :dispatch

  get "/report/:year.json" do
    Temper.Plug.Conn.send_resp(conn, 200, year)
  end

  match _, do: Temper.Plug.Conn.send_resp(conn, 404, "missing")
end
```

## Replacement package

Use this profile in a separate project where the generated package owns
`:plug`. For applications that load upstream Plug alongside generated code,
use the namespaced profiles instead.

```sh
work=$(mktemp -d)
elixir native_parser_profile.exs "$work/replacement" replacement
temper build -w "$work/replacement" -b elixir
```

The generated project lives in `$work/replacement/temper.out/elixir/middleware`.
A consuming Mix project can point its `:plug` path dependency there. The
fixture uses the prerelease version `1.18.1-temper.0`. The debugger uses
the release portion to link documented functions such as `Plug.Conn.send_resp/3`
to HexDocs. This is a local compatibility build. Registry publication and
resolution through a full third-party dependency tree remain unverified.

The [fixture generator](native_parser_profile.exs) chooses module names in
the manifest before compilation. It sets `replace_plug` on `plug_application`
and disables `optional_plug`. The compiler checks the native `Plug.Conn`,
`Plug` and `Plug.Conn.Adapter` providers, application identity and keys.
It reserves the transport and crypto namespaces for their dependencies.
Only the checked multipart bindings may emit the Erlang module
`:plug_multipart`. The generated application starts its upload worker
and creates the cookie key table. Its local exception fallback handles
status and actions without consulting a second Plug protocol.

To reproduce the package check after building, provide unpacked dependencies,
the precompiled transport directory from the pinned build and the upstream
source tree. The reference directory contains the upstream `plug.app` and
BEAMs. The [export check](replacement_exports.exs) reads both sets of files
without loading either application. It compares function and macro exports
under each original module name, excluding compiler introspection functions.
The generated portable support modules are additional modules.

```sh
PLUG_REFERENCE_EBIN=/path/to/reference/plug/ebin \
  ./isolated_mix.sh "$work/replacement" /path/to/dependencies \
  /path/to/transport /path/to/plug-1.18.1
```

Use `./verify.sh` to prepare these inputs and run every profile. The
[controlled BEAM comparison](#comparing-upstream-beam-files) still covers
a separate selection of thirteen modules. Export equality alone does
not establish byte equality.

## Native connection profile

The default build accepts `%Plug.Conn{}` so existing middleware can keep
its struct patterns. To generate the connection itself, add this entry to
`elixir.bindings.json` and select the same `unfetched` module on
`test_connection`.

```json
{
  "kind": "connection_struct",
  "module": "Temper.Plug.Conn",
  "unfetched": "Temper.Plug.Conn.Unfetched"
}
```

An optional `errors` object on `connection_struct` maps host exception names
to generated modules. Omitted entries keep the host exception. The
[native fixture](native_parser_profile.exs) selects all seven supported entries
from the [Temper exception defaults](src/exceptions.temper).

| Host exception | Required generated default |
| --- | --- |
| `Plug.Conn.AlreadySentError` | Message only |
| `Plug.Conn.CookieOverflowError` | Message only |
| `Plug.Conn.InvalidHeaderError` | Message only |
| `Plug.Conn.InvalidQueryError` | Message and HTTP 400 |
| `Plug.Router.InvalidSpecError` | Message only |
| `Plug.Router.MalformedURIError` | Message and HTTP 400 |
| `Plug.Static.InvalidPathError` | Message and HTTP 400 |

The compiler checks each target against its exception binding, including
the literal status. Query decoding, query fetching and the debugger rescue
clause use the same exception identity. An oversized query still sets 414
and callers can supply their own exception to `decode/4`. The native upstream
runner redirects assertions for the six exceptions raised by those tests
and checks compiled imports for accidental calls to their host counterparts.
The router constructs the seventh with `struct!/2` in the path decoding rescue.

Set `"optional_plug": true` on `connection_struct` to emit
`{:plug, "~> 1.18.1", optional: true}` in the generated Mix project.
This selects dependency metadata. It does not supply omitted bindings.
Use the complete native fixture when building without Plug. The default
profile keeps Plug required. The optional declaration lets a downstream
consumer omit Plug. Mix can still fetch optional dependencies when building
the generated library as the root project.

The module must already implement the checked `assign/3` and `send_resp/1`
bindings. The compiler emits the marker first, then the connection and its
`Inspect` implementation, then clients. The server and test adapters,
middleware patterns, typespecs and builder imports select this struct together.
The generated connection delegates map updates to the portable policy.
Here is the [Temper source](src/maps.temper).

```temper
export let setEntry<K extends MapKey<K>, V>(
  source: Map<K, V>, key: K, value: V,
): Map<K, V> {
  let result = source.toMapBuilder();
  result[key] = value;
  result.toMap()
}
```

The compiler emits one map update in `Temper.Middleware`.

```elixir
def set_entry(source, key, value), do: Map.put(source, key, value)
```

The binding in `Temper.Plug.Conn` checks the struct and key.

```elixir
def assign(%Temper.Plug.Conn{} = conn, key, value) when is_atom(key) do
  %{conn | assigns: Temper.Middleware.set_entry(conn.assigns, key, value)}
end
```

Deleting an absent session key must succeed. The [Temper helper](src/maps.temper)
checks the same key on the original map before removing it from the builder.

```temper
export let removeEntry<K extends MapKey<K>, V>(
  source: Map<K, V>, key: K,
): Map<K, V> {
  let result = source.toMapBuilder();
  if (source.has(key)) { result.remove(key) orelse panic(); }
  result.toMap()
}
```

The compiler recognizes the guarded removal and emits this function in
`Temper.Middleware`.

```elixir
def remove_entry(source, key), do: Map.delete(source, key)
```

After the sent-state check, the generated connection accepts atom and
string keys. Even a missing key goes through `store_session`, so the
[callback tests](#session-changes-in-compiled-pipelines) expect a cookie
when deletion runs before persistence.

```elixir
def delete_session(conn, key) when is_atom(key) or is_binary(key) do
  store_session(conn, Temper.Middleware.remove_entry(get_session(conn), session_key(key)))
end
```

Run these commands from this directory with the same Plug dependencies
on the Elixir code path as in [verify.sh](verify.sh).

```sh
work=$(mktemp -d)
elixir native_parser_profile.exs "$work/connection" connection
temper build -w "$work/connection" -b elixir
lib="$work/connection/temper.out/elixir/middleware/lib"
elixir parser_errors.exs native "$lib"
elixir native_connection.exs "$lib"
```

[Six connection tests](native_connection_cases.exs) compare 27 field defaults,
both constructors, the server adapter, inspection, query exception selection
and live response delivery.
The generated module exposes exactly the 72 upstream connection exports.
Inspection always hides the secret key. As in Plug,
`limit: :infinity` reveals adapter data. The router test uses a native
connection from request through response. A second test explicitly copies
the host fields into the native struct, sends through the original adapter
and converts the resulting struct and lazy markers back for Plug.Test.

These conversions are fixture code. Upstream middleware with a
`%Plug.Conn{}` pattern still requires a host connection. Both builds use
`Plug.MissingAdapter` as a sentinel. Upstream deliberately leaves it
undefined, so sending through a bare connection raises `UndefinedFunctionError`.
The isolated test checks the module, function and arity.
The [native Mix export matrix](NATIVE_API_COVERAGE.md) includes both
constructors and both Inspect exports. All 60 modules now match on public
function and macro names and arities. Types, runtime behavior and BEAM
bytes are separate checks.

## Unfetched fields

The [portable formatter](src/unfetched.temper) decides which hint to give
when a caller reads a field before fetching it. The backend generates
a dependency-free struct with the Elixir `Access` behaviour from this
entry in `elixir.bindings.json`.

```json
{
  "kind": "access_error",
  "module": "Temper.Plug.Conn.Unfetched",
  "field": "aspect",
  "function": "unfetchedMessage",
  "connection_marker": true
}
```

The generated helper passes the operation name, inspected key, printed aspect and an atom
flag to Temper. The atom `:cookies` suggests fetching cookies. The string
`"cookies"` has the same visible name and receives no hint.

```elixir
field = %Temper.Plug.Conn.Unfetched{aspect: :query_params}
field["page"]
# ** (ArgumentError) cannot fetch key "page" from conn.query_params because they were not fetched. Call Plug.Conn.fetch_query_params/2, either as a plug or directly, to fetch it
```

The compiler requires an exported `(String, String, String, Boolean): String`
formatter. The generated callbacks raise before invoking a supplied updater.
Tests compare `fetch/2`, `get/3`, `get_and_update/3` and `pop/2` directly and
through dynamic access.

The default test client keeps upstream struct identity. Set
`"unfetched": "Temper.Plug.Conn.Unfetched"` on `test_connection` to construct
generated markers for parameters and cookies. A connection marker requires
the `aspect` field and explicit opt-in. The legacy `unfetched` binding selects
both automatically. Generated query, cookie, routing and parser code accepts
both marker types. Upstream functions can still pattern match specifically
on `%Plug.Conn.Unfetched{}`, so use the default in mixed pipelines that rely
on those patterns.

## Test client imports

New clients can import `Temper.Plug.Test` and `Temper.Plug.Conn` directly.
With connection helpers configured, the backend also emits the deprecated
`use Temper.Plug.Test` macro for older clients. It imports the two modules
named by the binding. The Mix consumer checks the warning and sends a
response through the imported functions without loading a server.

## API coverage

The [host profile](API_COVERAGE.md) matches 358 of 362 exports.
The [native profile](NATIVE_API_COVERAGE.md) matches 362 of 362.
Both profiles match all 23 [behaviour callbacks](NATIVE_API_COVERAGE.md#behaviour-callbacks).
The report distinguishes required and optional callbacks. Separate
[contract tests](callback_contracts.exs) read the compiled BEAM typespecs
and compare the callback arguments, return types and public type declarations
against the pinned dependency. They map module references to the selected
connection profile and compare the quoted declarations without source locations.
The native build matches all 40 public types, including the opaque query
decoder and Erlang multipart headers. The host profile emits 17 definitions
and uses the other 23 directly from Plug.Conn.

The native package matches the [function specs](NATIVE_API_COVERAGE.md#function-specs)
of all 101 upstream exports carrying a spec, including all 51 on `Plug.Conn`.
The host package matches 100. Its connection uses upstream Inspect directly,
so it has no generated `Inspect.Plug.Conn.__impl__/1` contract. The comparison
checks every overload, argument and result. It expands local connection types
for the host wrapper and compares local types directly for the native struct.
Extra generated specs, such as `request_url/1`, are listed separately.
These checks compare declarations. They do not prove that every value at
runtime satisfies a declared type.

### Remote type resolution

The native fixture uses generated types in eleven declarations. A remote
type can refer to a provider emitted later. The compiler selects a unique
`plug_run` for `opts/0` and a unique `adapter_conn` for adapter results.
Missing or ambiguous providers retain the host contract. Each parser
already names its checked `media_type` provider, which owns `params/0`.
The host build keeps upstream owners.

| Generated consumer | Type provider |
| --- | --- |
| Builder, Parsers and Session.Store | `Temper.Plug.opts()` |
| Parsers.parse/5 | `Temper.Plug.Conn.Utils.params()` |
| Four connection metadata queries | `Temper.Plug.Conn.Adapter` |

For example, the generated peer query carries this result type.

```elixir
@spec get_peer_data(Temper.Plug.Conn.t()) :: Temper.Plug.Conn.Adapter.peer_data()
```

The [isolated audit](isolated_cases.exs) reads BEAM abstract code for every
module in the generated application. It follows remote references inside
types, opaque types, specs and callbacks, including nested type arguments.
Each owner must load and export the requested name and arity. The Elixir
1.18.3 and OTP 27 build resolves 31 distinct remote types without Plug.
This check needs debug information, so it runs before the separate stripped
BEAM comparison.

The [native reference inventory](NATIVE_API_COVERAGE.md#upstream-plug-references)
tracks one direct import from Plug and zero upstream behaviour declarations.
With `connection_struct`, the compiler selects a unique validated provider
for each of `Plug`, `Plug.Parsers`, `Plug.Conn.Adapter` and `Plug.Session.Store`.
It emits providers before consumers, including Plug before Parsers. An
absent, ambiguous or still unavailable provider leaves the host declaration
in place. Builder uses the same provider for its quoted `@behaviour` and
`defoverridable`. The contract tests check all 18 consumer and provider pairs
including the exception protocol implementation, compile a Builder consumer
that overrides both callbacks and check Elixir's warning for missing `call/2`.

The remaining import, `Plug.Exception.impl_for/1`, looks up host protocol
implementations for exceptions without a generated implementation. When
`Plug.Exception` is unavailable the fallback uses the local status policy
and returns an empty action list. The Mix
consumer checks both custom status and action dispatch with consolidated
protocols. Generated implementations take precedence. The host package has
13 direct imports and 17 behaviour declarations. The JSON and URL-encoded
parsers pass the timeout and bad-request exception modules to the Temper
read-failure policy. Those four references no longer appear as direct
imports, but the host profile still needs both exception modules.
The reports inspect compiled
BEAM imports and attributes. Dynamic calls, struct identity and compile-time
macro dependencies still need independent tests.

Each inventory includes every module in the pinned Plug application,
including the Erlang multipart parser. `verify.sh` checks the two generated
Mix manifests against Plug in separate VMs. The report command checks the
selected struct identity before writing a matrix. A method delegated to Plug still
counts as an export. Use the table below to see where the work happens.

To review an intentional change from this directory, keep a Mix build
outside the temporary consumer, regenerate the report and inspect its diff.
Use the same unpacked dependency sources as CI for an offline build.

```sh
build=$(mktemp -d)
MIX_BUILD_PATH="$build" ./mix_smoke.sh /path/to/unpacked/dependencies
ERL_LIBS="$build/lib" elixir api_coverage.exs --write
git diff -- API_COVERAGE.md
ERL_LIBS="$build/lib" elixir api_coverage.exs
```

For the native build, use the generated project from the
[native connection instructions](#native-connection-profile) above.

```sh
build=$(mktemp -d)
MIX_BUILD_PATH="$build" ./mix_smoke.sh --connection "$work/connection" /path/to/unpacked/dependencies
ERL_LIBS="$build/lib" elixir api_coverage.exs --connection --write
git diff -- NATIVE_API_COVERAGE.md
ERL_LIBS="$build/lib" elixir api_coverage.exs --connection
ERL_LIBS="$build/lib" elixir upstream.exs /path/to/plug-1.18.1 connection "$work/upstream"
```

To run the isolated consumer, supply the generated project and unpacked
sources for MIME, Plug.Crypto and Telemetry. The script builds in a fresh
directory and verifies that the VM cannot find `plug.app` or load Plug.

```sh
./isolated_mix.sh "$work/connection" /path/to/unpacked/dependencies
```

The upload service accepts a host upload through its struct tag and path.
Multipart errors use the exception tag to preserve host and native failures.
Neither operation expands a host struct at compile time. Test header checks
default to `true` when Plug's configuration is absent.

| Plug reference | Temper code | Elixir boundary |
| --- | --- | --- |
| Plug.Adapters.Cowboy | missingCowboy | Delegate eight legacy exports to an optional transport and warn on a missing package |
| Plug.MIME | validMime | Call MIME directly and preserve the legacy warnings and deprecation metadata |
| Plug.Static | staticPath, invalidStaticSegment, staticDelimiter, staticVariant, staticCache, staticExact, staticRange | Probe file variants, invoke callbacks, read metadata and deliver via generated connection functions |
| Plug.Builder | compilePipeline | Register declarations, quote calls and guards, validate results and log halts |
| Plug.Router | routeMethods, nestedRoute | Compile route clauses and callbacks, merge parameters, dispatch and emit telemetry |
| Plug.Router.Utils | splitPath, routeSegment, routeHost | Build hygienic patterns, suffix guards and bindings, decode URI components and normalize methods |
| Plug.run/2,3 | runSteps | Resolve function or module callbacks, check returned connections and log halts |
| Plug.forward/4 | forwardPath | Scope the path and script fields, dispatch to a module or named function, then restore both fields |
| Plug.RequestId | requestId, traceRequest | Measure wire bytes, generate missing IDs, log metadata and update the connection |
| Plug.BasicAuth | basicAccess, basicChallenge, basicCredentials, basicHeader | Read options and headers, run Base64 codecs, call Plug.Crypto and update the connection |
| Plug.SSL | sslExcluded, secureRequest, hstsHeader, redirectLocation, sslMissingOption, sslSessionDefaults, sslCiphers | Resolve options, invoke providers, log and send responses through the generated connection module |
| Plug.RewriteOn | rewriteOn, rewriteHeader, rewriteScheme | Resolve rule options, read headers, parse addresses and ports, and update native fields |
| Plug.Telemetry | instrument | Validate event names, read native clocks and execute telemetry events |
| Plug.CSRFProtection.call/2 | csrfRequest, csrfResponse, csrfHost | Check tokens and allowed hosts, handle invalid requests and commit state before sending |
| Plug.CSRFProtection.init/1, dump_state_from_session/1, load_state/2, dump_state/0, delete_csrf_token/0 | csrfSessionKey, csrfSessionSize, csrfState | Validate session byte length and manage state in the request process |
| Plug.CSRFProtection.get_csrf_token/0, valid_state_and_csrf_token?/2 | csrfToken | Cache masked tokens per process and use Plug.Crypto for comparison |
| Plug.CSRFProtection.get_csrf_token_for/1 | csrfToken | Choose local or per-host state and sign host-specific tokens with Plug.Crypto |
| Plug.CSRFProtection.InvalidCSRFTokenError and InvalidCrossOriginRequestError | invalidCsrfTokenErrorDefaults, invalidCrossOriginRequestErrorDefaults | Emit native exception structs with exact messages and HTTP 403 defaults |
| Plug.Exception and Plug.Exception.Any | exceptionStatus | Dispatch status and actions through generated implementations, existing host extensions and a lazy default |
| Plug.Debugger | debuggerCatch, debuggerHtml, debuggerMarkdown, debuggerClause, debuggerReference, debuggerSnippet, debuggerActions, debuggerReturnPath | Wrap call/2, render errors and reraise with the original stack |
| Plug.ErrorHandler | errorResponse | Install an overridable handler, preserve sent notifications, normalize exceptions and reraise |
| Plug.Conn.WrapperError | exceptionForReraise | Define a native exception, format the banner and raise with the selected stack |
| Plug.Logger | instrument, logResponse, logDuration | Log the original path, time delivery and format the status inside the lazy callback |
| Plug.Head | head | Preserve every connection field except method |
| Plug.MethodOverride | methodOverride | Extract a binary _method from fetched body parameters |
| Plug.Conn.register_before_send | registerBeforeSend | Prepend a unary callback to the private list |
| Plug.Conn callback phase | sendResponse, runCallbacks, responseStateError | Reduce over the connection and check the final state before delivery |
| Plug.Conn.put_resp_cookie/3,4 and delete_resp_cookie/2,3 | cookieWire, cookieOptions, updateCookies | Select and validate the write in Temper, invoke Plug.Crypto when selected and update the connection |
| Plug.Conn session operations | resolveSession, getEntry, setEntry, removeEntry, storeSession, sessionAction | Normalize keys, fetch once, check connection state and retain opaque values |
| Plug.Session.Store.get/1 | resolveStore | Convert configuration atoms to names and expand shorthand under Plug.Session |
| Plug.Session.COOKIE | readDecodedCookie, serializeCookie | Authenticate profiles in order, serialize terms and call Plug.Crypto |
| Plug.Session.ETS | reserveCounted, loadRecord, saveRecord | Native ETS, timestamps and random session IDs |
| Plug.Session.init/1 and call/2 | getEntry, loadSession, commitSession | Resolve the store, supply native callbacks and register the commit at fetch time |
| Plug.Conn.fetch_cookies/1,2 and get_cookies/1, get_resp_cookies/1 | requestCookies, responseCookies, resolveCookies, readCookieValues | Project headers and response metadata, check fetch state and call Plug.Crypto |
| Plug.Conn.Cookies.decode/1 | decodeCookies | Accept a binary and return a native map |
| Plug.Conn.Cookies.encode/1,2 | encodeCookie, cookieExpiry | Convert options, iodata and calendar time into formatter arguments |
| Plug.Conn.Status.code/1 | statuses | Convert HTTP atoms or integer codes |
| Plug.Conn.Status.reason_atom/1 | statuses | Return the configured name |
| Plug.Conn.Status.reason_phrase/1 | statuses | Return the configured phrase |
| Plug.Conn.put_status/2 | isUnsent | Update status without changing response state |
| Plug.Conn.resp/3 | isUnsent | Prepare the status, body and state together |
| Plug.Conn.Unfetched | unfetchedMessage | Implement Access, inspect keys and distinguish atom aspects from binary values |
| Plug.Parsers.init/1, call/2 | resolveParser, parsesBody, runSteps, acceptsMedia, parserParams | Try parsers in order, stop on success or error and merge parameters |
| Plug.Parsers.ParseError and Plug.Parsers.UnsupportedMediaTypeError | malformedRequest, unsupportedMedia | Keep the cause or media type in the exception struct and format on demand |
| Plug.Parsers.JSON.init/1, parse/5 | acceptsJson, jsonParams, readFailure | Decode application JSON and structured suffixes with the configured decoder and wrap non-object results |
| Plug.Application | Supervision configuration | Start the upload worker and own the cookie key cache |
| Plug.Upload | reserveUpload, transferUpload | Exclusive file creation, process monitors, atomic handoff and cleanup |
| `:plug_multipart.parse_content_disposition/1`, `parse_content_type/1` | multipartContent, multipartParameter | Locate tokens and quoted parameters in raw bytes |
| `:plug_multipart.parse_content_transfer_encoding/1` | Elixir binding | Lowercase ASCII with `String.downcase/2` |
| `:plug_multipart.form_data/1` | multipartForm | Read the first matching pair and default file metadata |
| `:plug_multipart.first_part/2`, `part/2`, `close/1` | multipartFrame | Preserve the nested iodata layout and field order |
| `:plug_multipart.boundary/0` | multipartBoundary | Encode 48 random bytes with standard Base64 |
| `:plug_multipart.parse_headers/2` | multipartHeaders | Match boundaries and parse raw binary fields |
| `:plug_multipart.parse_body/2` | multipartBody | Search and split raw binary chunks and retain incomplete delimiters |
| Plug.Parsers.MULTIPART.init/1, parse/5, multipart_to_params/3 | acceptsMultipart, multipartField, multipartBudget, consumeMultipart, multipartParams, readWhile | Select fields and files, stream bytes and assemble parameters with the generated decoder |
| Plug.Parsers.URLENCODED.init/1, parse/5 | parseForm, readFailure | Check the media type, call the configured reader and decode successful bodies with the generated query module |
| Plug.Conn.Query.encode/1,2 | queryFields | Build field paths in Temper and convert nested iodata to a binary at the boundary |
| Plug.Conn.Query.decode/1,2,3,4 | queryPairs | Split raw pairs before form decoding and validate UTF-8 with native binary patterns |
| Plug.Conn.Query.decode_pair/2 | decodePair | Supply opaque map operations, list construction and runtime type predicates |
| Plug.Conn.Query.decode_init/0, decode_each/2, decode_done/1,2 | queryPath, queryInsert, queryFinish | Assemble nested maps and lists from a streaming decoder compatible with Plug 1.18.1 |
| Plug.Conn.fetch_query_params/1,2 | queryParams | Check raw byte limits on first fetch, cache the query and retain existing parameters |
| Plug.Adapters.Test.Conn callbacks | readSegment, responsePayload | Split binary bodies, suppress HEAD work and deliver messages to the owner |
| Plug.Adapters.Test.Conn.conn/4 | testParams, splitPath | Build the payload and normalize nested inputs with the generated query codec |
| Plug.Test request cookie helpers and init_test_session | deleteRequestCookie, responseCookies, initTestSession | Check cookie state, recycle wire values and initialize or fetch before merging entries |
| Plug.Test request, metadata and mailbox helpers | testParams via conn/4 | Capture the calling process and isolate replies by reference |
| Plug.Conn.Adapter.conn/5 | splitPath, buildRequest | Project the URI, retain the adapter payload and construct a native connection owned by the caller |
| Plug.Conn.get_peer_data, get_http_protocol | queryAdapter | Pass the adapter payload directly to a required callback |
| Plug.Conn.get_sock_data, get_ssl_data | queryAdapter | Check the optional callback before dispatch and preserve errors from its implementation |
| Plug.Conn.push/2,3 and push!/2,3 | pushAction | Delay MIME inference and adapter dispatch until the connection state permits a push |
| Plug.Conn.inform/2,3 and inform!/2,3 | informAction | Validate the status before checking the connection state and choose whether to raise for unsupported adapters |
| Plug.Conn.upgrade_adapter/3 | upgradeAdapter, adapterReply | Forward protocol and arguments, install the new payload and set the connection state to `:upgraded` |
| Plug.Conn.read_part_headers/1,2 and read_part_body/2 | readWhile | Resume from the connection buffer and return the latest adapter state |
| Plug.Conn.read_body/1,2 | readBody, adapterReply | Forward options and replace the adapter state only for successful or partial reads |
| Plug.Conn.send_resp/3 | sendResponse | Call generated resp/3 and send_resp/1 |
| Plug.Conn.send_file/3,4,5 | invalidFilePath, deliveryMode, sendResponse | Reject NUL paths and pass the unchanged range to the original adapter |
| Plug.Conn.send_chunked/2 | deliveryMode, sendResponse | Clear the initial body, run callbacks in `:set_chunked`, and open an adapter stream |
| Plug.Conn.chunk/2 | emptyData, sendChunk, chunkReply | Skip empty iodata and propagate adapter replies without flattening the data |
| Plug.Conn.send_resp/1 | sendAction, deliveryMode, sendResponse | Deliver a prepared response and notify its original owner |
| Plug.Conn.halt | halt | Set halted in any response state |
| Plug.Conn.request_url | requestUrl | Project the scheme, host, port, path and query |
| Plug.Conn.async_assign/3 and await_assign/2,3 | setEntry | Start or await an Elixir task and store the result through assign/3 |
| Plug.Conn.assign, put_private | setEntry | Require an atom key and update one connection map |
| Plug.Conn.merge_assigns, merge_private | mergeEntries | Merge a host enumerable into the selected map |
| Plug.Conn.prepend_req_headers | prependHeaders | Reject host and validate case on the test adapter |
| Plug.Conn.prepend_resp_headers | prependHeaders | Check case and reject invalid key or value bytes |
| Plug.Conn.put_resp_content_type/2,3 | contentType | Default the omitted charset to UTF-8 and honor explicit nil |
| Plug.Conn.put_req_header, put_resp_header | putHeader | Validate and replace the first matching pair or append a new pair |
| Plug.Conn.merge_req_headers, merge_resp_headers | putHeader | Validate and insert each entry as the enumerable produces it |
| Plug.Conn.update_req_header, update_resp_header | updatedHeaderValue | Choose the initial value or invoke the callback once, then call the generated setter |
| Plug.Conn.get_req_header | getHeader | Read matching values in request order |
| Plug.Conn.get_resp_header | getHeader | Read matching values in response order |
| Plug.Conn.delete_req_header | deleteHeader | Remove the first match from request headers |
| Plug.Conn.delete_resp_header | deleteHeader | Remove the first match from response headers |
| Plug.HTML.html_escape | htmlEntity | Return escaped bytes as one binary |
| Plug.HTML.html_escape_to_iodata | htmlEntity | Preserve unescaped spans in native iodata |
| Plug.Conn.Utils.media_type/1, content_type/1 | mediaType | Parse type, subtype and parameters with a separate wildcard policy for each API |
| Plug.Conn.Utils.params/1 | params | Split unquoted semicolons and keep the first valid value per ASCII-normalized key |
| Plug.Conn.Utils.validate_utf8!/3 | invalidUtf8Message | Scan the original binary and raise the configured exception for the first malformed byte |
| Plug.Conn.Utils.token | token | Convert null to false and preserve empty strings |
| Plug.Conn.Utils.list | list | Return an ordered list of strings |

The compiler reads [the binding manifest](src/elixir.bindings.json) and
generates the real Plug callbacks in `lib/bindings.ex`. The two method-handling
pipelines in `compare.exs` use their respective builders. The generated pipeline uses
Temper.Plug.Parsers with `:urlencoded` to select Temper.Plug.Parsers.URLENCODED, which
defaults to Temper.Plug.Conn.read_body/2. It uses generated request and
response header setters before delivery through Temper.Plug.Conn.send_resp/3.
The reference uses Plug.Conn.send_resp/3. HEAD reaches that step as GET, while the adapter suppresses
the response body. Tests compare full connections separately from response
tuples, which contain request-specific adapter state.

## Handling failed requests

Place `use Temper.Plug.ErrorHandler` after `use Temper.Plug.Router` or
`use Temper.Plug.Builder`. The [generated macros](../../src/error_handler.ex)
wrap the pipeline's `call/2` and provide an overridable `handle_errors/2`.
The callback receives a connection with the status already set, along
with a map containing the failure kind, normalized reason and stack.

The BEAM checks the mailbox for `{:plug_conn, :sent}` and puts the
notification back if it was present. The [Temper policy](src/handler.temper)
then bypasses all callbacks on a sent response. This is its generated Elixir.

```elixir
def error_response(sent, error, initial, normalize, status, respond) do
  if sent do
    initial
  else
    reason = normalize.()
    code = if(error, do: status.(reason), else: 500)
    respond.(code, reason)
  end
end
```

The default callback uses the generated response sender. After the
callback returns, the handler reraises the original failure with its
stack. Both the generated wrapper and upstream `Plug.Conn.WrapperError`
are accepted for mixed pipelines.
Throws and exits receive status 500.

### CSRF configuration and state

The [portable policy](src/csrf.temper) supplies the default session key,
checks session values by byte count and selects an existing value or a
fresh one. The compiler checks the signatures of all three functions in
the `csrf_state` binding. The [Elixir binding](../../src/csrf_state.ex)
keeps the state in the calling process using Plug's keys. It uses OTP
randomness and URL-safe Base64 on a cache miss. With only state
operations enabled, the standalone project declares `:crypto` and requires
no Hex packages.

```elixir
iex> alias Temper.Plug.CSRFProtection, as: CSRF
iex> CSRF.init([])
{"_csrf_token", :exception, []}
iex> CSRF.dump_state_from_session("short")
nil
iex> CSRF.load_state("fixture", nil)
:ok
iex> state = CSRF.dump_state()
iex> byte_size(state) == 24 and state == CSRF.dump_state()
true
```

Session input must be a binary of exactly 24 bytes. The explicit
`load_state/2` API accepts any binary or `nil` and resets the per-host
cache. After a load, deletion marks the state for removal and clears the
masked value. Reading again creates a fresh value. The [Mix tests](csrf_state_cases.exs)
compare both implementations using isolated processes and synthetic data.
They also check that each implementation can read state loaded by the other.

### Masked CSRF tokens

The optional `"token": "csrfToken"` setting on `csrf_state` adds three
exports and a Mix dependency on `plug_crypto`. The compiler checks that
the policy preserves the type of the cached value through state lookup,
masking and the cache write. The [Temper function](src/csrf.temper)
reuses the lazy state selector. Its generated Elixir is

```elixir
def csrf_token(cached, state, issue, remember) do
  csrf_state(cached, fn bytes ->
    token = issue.(state.(), bytes)
    remember.(token)
    token
  end)
end
```

The [binding](../../src/csrf_token.ex) uses OTP randomness and
`Plug.Crypto.mask/2` for issuance. Binary patterns select the expected
state and token sizes. Decoding errors return `false`, and
`Plug.Crypto.masked_compare/3` performs the comparison. Validation makes
no changes to process state.

The [Mix tests](csrf_token_cases.exs) exchange tokens between the two
implementations using synthetic state. They also cover repeated calls,
deletion, process isolation, malformed values and a different state.
CI builds a separate token project with only OTP and `plug_crypto` on
the dependency path. The upstream harness checks the compiled imports
for the Temper policy and Plug.Crypto operations.

### Host-specific CSRF tokens

The same token binding accepts a URL or an Elixir `URI` struct.
Relative paths and hostless URIs reuse the local token. URLs with a
host use the same lazy [Temper cache policy](src/csrf.temper) with a
separate entry for each hostname. Scheme, path and port do not affect
the cache key. The [Elixir binding](../../src/csrf_token.ex) delegates
key derivation and signing to `Plug.Crypto.KeyGenerator` and
`Plug.Crypto.MessageVerifier`. Loading state and deleting tokens clear
the per-host entries.

The [host tests](csrf_host_cases.exs) verify the hostname in each
signed message with synthetic data. They check cache reuse in both
directions with Plug and compare errors in an uninitialized task.
A [request comparison](compare.exs) issues a token in a separate task,
submits it to upstream Plug in a POST and checks the response and
session after the before-send callback.

Both profiles expose all nine CSRFProtection exports. The [Temper policies](src/csrf_protection.temper)
control when to check body and header tokens, how to match allowed hosts
and whether to reject a JavaScript response. The [generated binding](../../src/csrf_protection.ex)
loads session state, delegates signed token verification to Plug.Crypto
and registers a before-send callback. An invalid request raises by default.
With `:clear_session` it clears the session and tells the store to ignore changes.

The [Mix tests](csrf_middleware_cases.exs) issue a host token in one task,
send the response and use the resulting session in a separate POST.
Both requests use generated middleware and connection functions. The
upstream runner checks compiled imports for all three policies and rejects
direct calls from the generated module to Plug.CSRFProtection.

One edge case remains outside the pinned tests. If Plug.Crypto verifies a
payload shorter than the required 24-byte prefix, the generated binding
treats the token as invalid. Plug 1.18.1 has no matching case for this
result and would raise a CaseClauseError.

### Debugger rendering and actions

[Temper](src/debugger.temper) selects HTML from the first Accept field,
renders Markdown and orders the status, sent, render and logging callbacks.
The Debugger resolves an exception's status even after sending a response.
It skips rendering in that case and still logs statuses below 500.

The [binding](../../src/debugger.ex) implements all seven exports. Place `use Temper.Plug.Debugger` after the router in
development only. Responses include request headers, parameters, session
data and exception details. Application-provided banners supply trusted HTML.

Both [Mix consumers](debugger_cases.exs) compare complete response headers
and bodies with `Plug.Debugger.render/6`. Eight Accept combinations and two
URLs cover eight HTML and eight Markdown responses. Three more HTML pages
combine light and dark style options, a banner, session data, escaped
request fields, source excerpts and a failing call to `String.upcase/1`.
The same stack includes a compiled twelve-clause function with nested
guards. The checks compare all ten displayed clauses, the total count and
the markup for matching and failing expressions. These comparisons use
the original bytes without normalizing whitespace.

Six failures each run as HTML and Markdown on a POST request. They cover
a missing key, an invalid argument, a failed match with binary data, a
structured throw, a child startup failure with a nested stack trace and
a timed-out GenServer call. Each comparison passes the same status to
both renderers and checks the sent status, headers and complete body.
These cases test rendering with a supplied status.

A separate endpoint comparison lets each debugger choose the status.
A queue exception with `:too_many_requests` produces 429. A raw Erlang
`:badarg`, a structured throw and a child startup failure produce 500.
The endpoints run each failure with HTML and Markdown, both before and
after sending a 202 response. In all 16 cases the caller must receive
the same failure kind, normalized reason and original stack. The test
checks one delivery notification and compares the full response with
Plug. Once the endpoint sends `202 queued`, that response must survive
the failure unchanged.

Four wrapped failures change the Accept field, add a response header
and register two callbacks after entering the endpoint. In HTML and
Markdown the debugger must use that updated connection. Successful
callbacks run newest first and add a final header to the 429 response.
If the newest callback raises, the caller receives that exception,
the earlier callback never runs and the adapter receives no response.

Twelve more HTML comparisons cover four source locations with editor links
disabled, absolute paths and relative paths. They check escaping for Unicode,
spaces and query parameters, plus missing files, absent locations and lines
past the end of the file. Five additional pages cover line zero in files of
0, 1, 3, 5 and 8 lines. Plug takes the first five lines and highlights the
last available one as line zero. An empty file shows “No code available.”
The editor tests run synchronously and restore the previous environment.

The compiler embeds an adapted [Plug 1.18.1 page template](../../src/debugger.html.eex)
and [default styles](../../src/debugger_styles.ex) in `lib/bindings.ex`.
EEx compiles the template as part of the generated application. Packages
with this binding include `:eex` and [LICENSE-PLUG](../../src/LICENSE-PLUG).
The replacement runs without upstream Plug. Custom styles are trusted CSS.
The renderer escapes literal less-than signs in overrides to keep them
inside the style element.

Debugger manifests now require a `clause` entry naming a Temper function
with signature `(String, String, List<String>, List<String>): String`.
Elixir obtains clause matches from `Exception.blame_mfa/3`, escapes AST
text and labels matched and unmatched fragments. The generated
`debuggerClause` joins the patterns and guards for each of up to ten
attempted clauses. The native upstream run uses its generated parser
exception name in the expected Markdown heading.

The `reference` field in the Debugger binding names the Temper function
that separates a capture such as `Plug.Conn.send_resp/3` into module
segments, function name and arity text. Elixir parses the entire integer
and uses `Module.safe_concat/1` and `String.to_existing_atom/1` so an
unknown reference cannot intern a new name. The renderer links documented
functions and macros using the owning application's version. Missing
documentation and unknown names stay escaped text. The standalone test
runner loads the Plug application metadata to make the version available.
Each Mix consumer compares 720 combinations of module path, member and
arity with Plug, plus six standalone inputs. Two fresh names exercise
the missing-module and missing-function paths. The tests verify that
both names remain absent from the atom table after resolution.

The `snippet` binding names a Temper function that converts a one-based
line number into a zero-based offset and a count. The renderer streams
up to five lines on either side of the highlighted line. It escapes
source text and filenames, and keeps frame metadata visible when the
file is missing. Set `PLUG_EDITOR` to a trusted editor URL template with
`__FILE__`, `__RELATIVEFILE__` and `__LINE__` placeholders to enable links.

The runner stages digest-checked copies of `lib/plug/conn.ex` and
`test/plug/debugger_test.exs` in its temporary directory. The native
suite keeps the original Plug.Conn module in synthetic frames so the
application name and source match the pinned fixture. Debugger tests
run synchronously because the editor cases change an environment variable.

The generated Debugger only looks up actions when rendering HTML with
a signing key. It asks the generated exception protocol for actions,
signs each handler through Plug.Crypto and escapes form fields. For GET
requests the return path retains the query string. For other methods the
policy reads the referer and defaults to `/`.

The wrapper intercepts POST requests to `/__plug__/debugger/action`.
The generated URL-encoded parser reads the form and Plug.Crypto verifies
the handler before dispatch. A successful action returns a 302 response
and halts the pipeline. The return path comes from the submitted form
and is separate from the signed handler. Keep the Debugger off public
endpoints. The Mix tests submit an actual rendered token and check that
the handler runs once. They also exercise interoperability with Plug.Crypto
and rejection of missing and malformed tokens.

All 36 pinned Debugger cases run in each profile. Pages with signed actions
use round-trip tests because token bytes vary. The generated page also
escapes action labels and return paths that the pinned template interpolates
directly. Exact bytes for those pages are outside the deterministic matrix.

### Native exceptions

By default the `exception` binding emits a standalone Elixir exception from a public
Temper function with no parameters. It accepts one literal string or a
literal pair containing a status from 100 through 999 and a message.
The compiler extracts the defaults without evaluating application code.
A string alone omits the `plug_status` field. Neither form needs a Plug
dependency to define or raise the exception.

The compiler folds literal-only concatenations before escaping the
message for Elixir. This handles the blank line and indented bullets in
`InvalidCSRFTokenError`. A dynamic interpolation still fails the literal
check. Both CSRF exceptions default to status 403. The [Mix tests](csrf_exception_cases.exs)
compare their fields and raised messages with Plug, then check default
and overridden statuses and actions through both consolidated exception
protocols. These tests cover the exceptions independently of the middleware.

One of the [fifteen portable defaults](src/exceptions.temper) is

```temper
export let timeoutErrorDefaults(): Pair<Int, String> {
  new Pair(408, "timeout while waiting for request data")
}
```

Its [binding](src/elixir.bindings.json) generates

```elixir
defmodule Temper.Plug.TimeoutError do
  defexception message: "timeout while waiting for request data", plug_status: 408
end
```

A nullable message lets the caller supply the text when raising the error.
The compiler accepts literal strings and `null` for `String?`, including
the second element of `Pair<Int, String?>`. It keeps an empty string,
the string `"nil"` and the atom `nil` distinct. The separate status table
still requires a literal string for every reason phrase.

```temper
export let uploadErrorDefaults(): String? { null }
export let badEncodingErrorDefaults(): Pair<Int, String?> {
  new Pair<Int, String?>(400, null)
}
```

```elixir
defmodule Temper.Plug.UploadError do
  defexception [:message]
end

defmodule Temper.Plug.Parsers.BadEncodingError do
  defexception message: nil, plug_status: 400
end
```

Elixir matches rescue clauses by module identity. The generated types
can be raised directly and used with both exception protocols. Query
decoding and UTF-8 validation can take a generated exception module.
Form and JSON parser defaults still raise the upstream types so existing
callers can rescue them. The export matrix counts the new modules
independently of which paths raise them.

### Computed parser messages

With a `render` object, an `exception` binding uses a public Temper formatter.
The compiler validates the field, status and formatter signature. For example,
the parse error retains its original cause, including any application-defined
fields. Calling `message/1` invokes the cause's own formatter. Constructing
the exception and asking for its HTTP status leave the cause untouched.

```json
{
  "kind": "exception",
  "module": "Temper.Plug.Parsers.ParseError",
  "function": "malformedRequest",
  "render": {"field": "exception", "status": 400}
}
```

The [Temper source](src/exceptions.temper) receives the inspected module
name and message as strings.

```temper
export let malformedRequest(kind: String, message: String): String {
  "malformed request, a ${kind} exception was raised with message ${message}"
}
```

The generated library contains these functions in `main.ex` and `bindings.ex`.

```elixir
# Temper.Middleware
def malformed_request(kind, message) do
  ("malformed request, a " <> kind <> " exception was raised with message " <> message)
end

defmodule Temper.Plug.Parsers.ParseError do
  defexception exception: nil, plug_status: 400

  @impl true
  def message(%{exception: value}), do: Temper.Middleware.malformed_request(inspect(value.__struct__), inspect(Exception.message(value)))
end
```

For `media_type`, the compiler requires a single string argument and a string
result. The generated callback uses Elixir's `to_string/1` at message lookup.
Tests compare empty, non-ASCII and invalid UTF-8 binaries with upstream Plug.

### Parser exception selection

The default configuration keeps upstream exception identities. To opt in,
add this field to either the `form_parser` or `json_parser` binding, or both.

```json
{
  "read_errors": {
    "bad_request": "Temper.Plug.BadRequestError",
    "timeout": "Temper.Plug.TimeoutError"
  }
}
```

Both names must resolve to generated `exception` bindings. The compiler
checks that their Temper defaults declare status 400 and 408 respectively.
The example also sets `"read_failure": "readFailure"` on both parsers.
The compiler checks the exported function’s two generic types and comparison
callback. Without this option the binding retains Plug’s default selection.

```temper
export let readFailure<R, T>(reason: R, timeout: R, slow: T, invalid: T, same: fn (R, R): Boolean): T {
  if (same(reason, timeout)) { slow } else { invalid }
}
```

The generated native parser passes the original reason and exception modules
through unchanged. Only the atom `:timeout` selects the timeout exception.

```elixir
defp read_error(reason) do
  raise Temper.Middleware.read_failure(reason, :timeout, Temper.Plug.TimeoutError, Temper.Plug.BadRequestError, &Kernel.===/2)
end
```

The outer `plug_parsers` binding independently accepts
`"too_large": "Temper.Plug.Parsers.RequestTooLargeError"` for status 413.
It owns this choice because individual parsers return
`{:error, :too_large, conn}`. Switching exception modules changes what
callers must rescue.

To keep decoder and multipart conversion causes in generated wrappers,
set `"parse_error": "Temper.Plug.Parsers.ParseError"` on `json_parser`
and `multipart_parser`. The former raises a fresh wrapper and the latter
reraises it with the original stack. Set
`"unsupported_media": "Temper.Plug.Parsers.UnsupportedMediaTypeError"` on
`plug_parsers` for a 415 response. The compiler checks for the correct
field and status in each referenced renderer.

For malformed text, set `"bad_encoding": "Temper.Plug.Parsers.BadEncodingError"`
on `form_parser` and `multipart_parser`. Each requires a status 400 exception.
For storage failures, set `"upload_error": "Temper.Plug.UploadError"` on
`upload`. The compiler requires a message-only exception and uses that
same type in the associated multipart writer. The generated rescue clauses
also pass through upstream upload and encoding exceptions raised by callbacks.

[The profile builder](native_parser_profile.exs) copies the default source
and enables these settings along with [generated field markers](#unfetched-fields).
[Fourteen pipeline tests](parser_errors.exs) run
against each build in a fresh VM. They check exact exception identity,
response status, one body read, one response, successful decoding and
preservation of the decoder error. They also exercise malformed field values,
encoded filenames, upload allocation failure and host callbacks. These
tests cover both marker identities during routing, cookie handling and query
fetching. A multipart request transfers a binary file to another process
before exiting. The test reads the bytes, rejects the stale owner and checks
cleanup after the final owner exits. The [native connection profile](#native-connection-profile)
runs these same fourteen tests again, including host markers on a native
connection. The 42 runs are separate from Mix, local and upstream totals.

### Exception dispatch

The optional `protocol` field on the `error_handler` binding names a generated
protocol, a portable status selector and a generated status module. Omitting
it retains direct dispatch through `Plug.Exception`. Ordinary Temper interfaces
keep their existing dispatch rules.

For errors the handler calls `Temper.Plug.Exception.status/1`. Elixir first
selects a generated protocol implementation for the exception. The generated
`Any` implementation checks `Plug.Exception.impl_for/1` so existing applications
can keep their custom status and actions. When only the host default exists,
the generated implementation returns an empty action list and applies the
[portable policy](src/handler.temper).

```elixir
def exception_status(present, resolve) do
  if present do
    resolve.()
  else
    500
  end
end
```

A missing field takes the default. An explicit `nil` still reaches
`Temper.Plug.Conn.Status.code/1` and raises. The Mix consumer defines
implementations before protocol consolidation and checks precedence through
real error responses. This compatibility path still needs Plug for host
implementation lookup.

The pinned tests check a router override, an already sent response,
wrapped errors, named statuses and the compiler warning for a callback
with the wrong arity. The runner redirects the behaviour name in the
embedded test source and its expected warning. It checks the router's
compiled calls to the handler and sender. Local comparisons also check
custom handlers, normalized reasons, requeued notifications and stacks.

## Preserving exceptions

A second error handler should see the connection and stack from the original
failure. The [Temper selector](src/wrapper.temper) accepts independent reason
and stack types. It returns a pair, which the compiler emits as a tuple.
The generated function has one clause per outcome.

```elixir
def exception_for_reraise(reason, stack, false, _, _, _) do
  {reason, stack}
end

def exception_for_reraise(reason, _, true, true, original_stack, _) do
  {reason, original_stack.(reason)}
end

def exception_for_reraise(reason, stack, true, false, _, wrap) do
  {wrap.(reason, stack), stack}
end
```

The first clause preserves throws and exits, even if the reason is itself
a wrapper. Only a newly wrapped error captures the current connection.
A second raise preserves the existing wrapper and its stack for both the
generated exception and a host `Plug.Conn.WrapperError`. The
[exception binding](../../src/exception_wrapper.ex) defines a native
`defexception`, uses `Exception.format_banner/3` for its message and
passes the selected terms to `:erlang.raise/3`. A project with only
this binding needs no Plug dependency.

Local tests check both the stored stack and the stack observed by the
catching caller. They cover repeated raises, `reraise/1`, the deprecated
three-argument entry point and non-exception reasons. The upstream runner
verifies that the generated wrapper calls the Temper selector.

## Request logging

[Logger](../../src/logger.ex) uses the same deferred callback as telemetry.
It logs the original request path before starting the monotonic timer.
Elixir evaluates the response message lazily. The generated formatter
receives a chunked flag, the decimal status and elapsed microseconds.

[Temper](src/logger.temper) uses an `Int64` for the elapsed time. It reports
1000 µs as `1000µs` and 1001 µs as `1ms`. The compiler knows the divisor
is nonzero and the quotient fits, so the generated Elixir is short.

```elixir
def log_duration(micros) do
  if (micros > 1000) do
    (to_string(div(micros, 1000)) <> "ms")
  else
    (to_string(micros) <> "µs")
  end
end
```

The upstream runner checks the compiled calls in three logging pipelines.
The halt test exercises both builders. Local tests use the
generated send functions for regular and chunked responses and verify
that a disabled module log level skips status conversion.

## Request telemetry

[Temper](src/telemetry.temper) starts instrumentation immediately. It
captures the opaque clock token in a function registered through the
generated connection module. The [binding](../../src/telemetry.ex) emits
the start event with system time and computes duration in native units
from two monotonic readings. Passing the token through unchanged avoids
narrowing timestamps to a Temper `Int`.

The generated callback receives the connection as it exists when the
response is about to be sent. It includes changes from callbacks
registered later, which run first. An unsent response or an exception
before sending leaves the start event unmatched.

```elixir
def instrument(conn, start, stop, register) do
  token = start.(conn)
  finish = fn updated ->
    stop.(updated, token)
    updated
  end
  register.(conn, finish)
end
```

Use a named nested parameter in the Temper signature,
`register: fn (C, callback: fn (C): C): C`. The shared frontend currently
reports an unknown type if the inner function parameter is unnamed.

## Basic authentication

The [Temper policy](src/basic_auth.temper) calls the supplied comparator
twice before deciding whether to return the connection or invoke the
rejection callback. The generated Elixir preserves this order even when
the username mismatches.

```elixir
def basic_access(conn, expected_user, expected_password, user, password, compare, deny) do
  user_ok = compare.(expected_user, user)
  password_ok = compare.(expected_password, password)
  if (user_ok and password_ok) do
    conn
  else
    deny.()
  end
end
```

The `basic_auth` binding now requires two additional function names.
Existing manifests need `"credentials": "basicCredentials"` and
`"header": "basicHeader"` alongside the access policy and challenge
formatter. Both functions must be exported, stateless and non-bubbling.
The compiler checks their callbacks and result types before emitting
the adapter.

The parser accepts exactly one lowercase `authorization` header with
the case-sensitive scheme `Basic `. The generated `case headers` binds
`[header]` directly. A missing or repeated header returns `nil` before
decoding. The first colon in the decoded binary separates the fields.
Later colons stay in the password. Both fields can be empty.

The [host binding](../../src/basic_auth.ex) passes in a Base64 decoder,
maps the portable parser’s `nil` to Plug’s `:error` and supplies
`Plug.Crypto.secure_compare/2`. A successful Temper `Pair<String, String>`
is already the tuple Plug expects. The encoder accepts the host codec as
a callback. Here is the generated function.

```elixir
def basic_header(user, password, encode) do
  ("Basic " <> encode.((user <> ":" <> password)))
end
```

The [comparison suite](compare.exs) checks every byte value in both
fields, including a colon in the username. It also checks 45 combinations
of valid, malformed and repeated headers against Plug for both the parsed
result and the connection returned by authentication. The portable tests
use synthetic inputs and a test comparator.

The generated connection helpers set the challenge and a 401 response
without sending it. Only the access check halts a rejected request.
Use a trusted realm. The formatter removes double quotes, following Plug.
The compiler recognizes the identity join in `basicChallenge` and emits
`:binary.replace(realm, "\"", "", [:global])` without a list of pieces.
The upstream harness verifies the compiled call targets for all six public
arities. Local tests check both comparison calls, duplicate headers,
binary values and whether the next pipeline stage runs.

## HTTPS redirects and HSTS

The [SSL policy](src/ssl.temper) runs after the generated RewriteOn plug.
An excluded host bypasses both HSTS and redirection. A secure request
can receive the configured HSTS header. Other requests redirect with
301 for GET and HEAD or 307 for other methods. The redirect keeps the
raw path and query, including repeated keys and percent escapes.

The optional `excluded` export on `plug_ssl` takes a list, a host and
a comparison function. The element type stays generic because the caller
can supply mixed Elixir terms. The generated binding passes
`&Kernel.===/2`. The [Temper loop](src/ssl.temper) produces this Elixir.

```elixir
def ssl_excluded(hosts, host, same) do
  Enum.any?(hosts, fn candidate -> same.(candidate, host) end)
end
```

The [adapter checks](mounted_pipeline_cases.exs) add 19 requests per
profile. They verify that the default list excludes `"localhost"`, an
empty list allows its redirect, and neither `:localhost` nor a change
of case matches the string. A custom exclusion callback receives the
rewritten host. A truthy result skips the redirect host callback, as
does HTTPS. A nil redirect host falls back to the rewritten host.
Nested callbacks can supply a new origin with a port. If either callback
raises, the exception propagates before any response or before-send hook.

The `plug_ssl` binding validates a common connection module for rewriting,
header updates, delivery and halting. The [host code](../../src/plug_ssl.ex)
resolves a custom redirect host only when the policy selects that branch.
Configure forwarded headers only behind a trusted proxy that replaces
untrusted values. Configure a fixed redirect host when request hosts
are not independently validated.

### SSL option handling

The optional `configure` object on `plug_ssl` adds `configure/1` and
declares `:ssl` in the generated Mix application. The compiler checks the
signature of each named Temper function.

| Manifest field | Temper function | Responsibility |
| --- | --- | --- |
| `missing` | `sslMissingOption` | Check key and certificate presence, including SNI and certificate pairs |
| `sessions` | `sslSessionDefaults` | Decide whether the supplied versions support session reuse and secure renegotiation options |
| `ciphers` | `sslCiphers` | Supply the ordered cipher names for an explicitly selected Plug profile |
| `steps` (optional) | [`runSteps`](src/callbacks.temper) | Stop on the first error while processing file options and credential pairs |

The compiler verifies the ordered loop and the stop check before it
specializes the same Temper function for both lists. Each step calls a
private Elixir function directly. For example, this is the generated
file traversal from `temper.out/elixir/middleware/lib/bindings.ex`.

```elixir
defp ssl_files(current, [], _), do: current

defp ssl_files(current, [step | steps], app) do
  if match?({:error, _}, current) do
    current
  else
    ssl_files(ssl_file(current, step, app), steps, app)
  end
end
```

A manifest without `steps` keeps the Elixir reducer. A non-list
`:certs_keys` enumerable also uses the reducer, so the caller can supply
a lazy stream. Tests make the next entry raise if the implementation
reads beyond the first failed file. Top-level options take precedence
over nested pairs. Within either set the key file is checked first.

The [Elixir option adapter](../../src/ssl_options.ex) preserves bare socket
flags and explicit overrides. It resolves files relative to the supplied
OTP application, handles charlists and reads supported versions from OTP.
The profiles reproduce Plug 1.18.1 behavior. The compatible profile includes
legacy TLS versions. Choose deployment settings according to current
security requirements.

The runner checks the BEAM import of `configure/1` and runs all 35 SSL
tests against both modules. A temporary Mix application tree for each VM
keeps relative fixture paths and `Application.app_dir(:plug)` in agreement.
Local comparisons cover 448 combinations of credentials, profiles, versions
and overrides, plus absolute paths and ordered certificate pairs.

The [Mix handshake tests](ssl_handshake_cases.exs) run the options returned
by each implementation through OTP's `:ssl.listen/2` on IPv4 loopback.
Each test client trusts its own temporary issuer. It verifies the server
name, checks the exact leaf certificate and sends a binary containing
zero and 0xFF. The test checks the echoed bytes and compares the protocol
and selected cipher suite on both ends with upstream Plug.

| Server options | Client attempt | Expected result |
| --- | --- | --- |
| `:strong` or `:compatible` with a direct key and certificate | TLS 1.2 | Both profiles complete the exchange |
| TLS 1.3 only with `:certs_keys` and explicit legacy session options | TLS 1.2 | Both peers report a protocol version alert |
| Same listener after rejection | TLS 1.3 | The next exchange succeeds |
| Direct PEM files and nested `:certs_keys` paths | TLS 1.2 | Both load the same leaf. Removing the certificate produces matching configuration errors |
| Default PEM identity and an SNI entry for `orders.example.test` | TLS 1.3 | The default and tenant present distinct certificates |
| Tenant name with only the default issuer trusted | TLS 1.3 | Both peers report an unknown CA. The next default connection succeeds |
| Client CA from a PEM file with a required client certificate | TLS 1.2 | Both peers reject the missing certificate. The next connection succeeds and the server checks the client leaf |
| Dynamic `:sni_fun` for the tenant and default names | TLS 1.3 | The selector runs during negotiation and the client receives the expected leaf for each host |
| Encrypted PEM with an incorrect password | TLS 1.3 | Configuration succeeds. The handshake reports a key file error and the client sees a closed socket. A fresh listener with the right password succeeds |
| Rotating the SNI identity for localhost | TLS 1.3 | A new client trusting only the old issuer fails. A client trusting the new issuer gets the replacement leaf. The original socket still exchanges bytes with its original leaf |

The rotation case switches the credentials returned by the SNI callback.
It leaves the listener running and makes no assumption about OTP's file cache.
OTP can call the selector several times in one handshake. A supervised
test recorder compares the complete sequence of names with upstream
Plug and checks that every callback saw the requested name. The recorder
is confined to the test process tree.

Each Mix consumer runs 30 successful exchanges and ten rejected attempts
across the upstream and generated listeners. The tests check application
data and negotiation. They leave TLS record framing to OTP.

## Trusted proxy rewrites

**Use this middleware only behind a trusted proxy that strips client-supplied
forwarding headers and sets authoritative values.** Prevent direct access
that bypasses the proxy. The middleware trusts the selected values, including
the first address in a comma-separated chain.

[Temper](src/rewrite.temper) applies rules in order. A missing header or
multiple occurrences leave the connection unchanged. A single host value
retains commas. Only the address rule splits at the first comma. Switching
from HTTP on port 80 to HTTPS selects 443 and the reverse selects 80.
An earlier port rule can therefore affect a later scheme change.

The [Elixir binding](../../src/rewrite_on.ex) supports standard names,
custom header keys and a configured module, function and arguments.
It uses the generated request header lookup, parses entire port values
with `Integer.parse/1` and passes addresses to `:inet.parse_address/1`.
Local comparisons exercise 480 combinations of scheme, port and rule
order, plus duplicate headers and IPv4 and IPv6 pipeline cases.

## Request IDs

The [Temper selector](src/middleware.temper) uses the first matching
request header. A value of 20 through 200 bytes is reused. A missing
or invalid value triggers one call to the generator, even if a second
header contains a valid value. Measuring bytes lets ten two-byte
characters qualify. The compiler binds the first value directly.

```elixir
def request_id(values, byte_length, generate) do
  case values do
    [] ->
      generate.()
    [first | _] ->
      size = byte_length.(first)
      if ((size >= 20) and (size <= 200)) do
        first
      else
        generate.()
      end
  end
end
```

The `request_id` manifest now names `traceRequest` as its function.
It accepts an opaque connection and a nullable key. The compiler checks
the key and connection types against the assignment callback and verifies
the other callbacks’ argument and result types. The selector remains
available independently as `request_id/3`.

```temper
  let id = requestId(values, byteLength, generate);
  log(id);
  let updated = if (assignment == null) { conn } else { assign(conn, assignment, id) };
  put(updated, id)
```

The generated Elixir uses the updated connection for the final write.

```elixir
def trace_request(conn, values, assignment, byte_length, generate, log, assign, put) do
  id = request_id(values, byte_length, generate)
  log.(id)
  updated = if(is_nil(assignment), do: conn, else: assign.(conn, assignment, id))
  put.(updated, id)
end
```

The [host binding](../../src/request_id.ex) supplies `&byte_size/1` and
a lazy generator. It packs 64 bits of system time, a 24-bit process hash
and a 32-bit VM counter into a URL-safe Base64 string. IDs generated by
separate calls vary. Tests check the decoded layout, uniqueness across
successive requests and consistency between the response header,
optional assignment and Logger metadata. Metadata is written before
the response header, including when the connection has already sent
its response.

The upstream runner checks that the BEAM calls the Temper policy
and the generated connection helpers for header lookup, assignment
and response insertion.

## Constructing a connection

The [request functions](src/adapter.temper) split a path on literal slashes,
discard empty segments and supply an empty query string if the URI has none.
The compiler lowers the split and filter to a single call.

```elixir
def split_path(path) do
  :binary.split(path, "/", [:global, :trim_all])
end
```

The [adapter binding](../../src/adapter_conn.ex) requires a constructor
callback accepting a list of strings and the query string. It builds a
`%Plug.Conn{}` in the caller, retaining raw bytes, percent escapes, header
order and adapter state. As in Plug, the server adapter must supply a
trusted scheme because `String.to_atom/1` creates an atom for each new name.
The comparisons cover 80 combinations of paths, queries, server addresses
and schemes. The Mix consumer reads a JSON body through a Plug test payload
and sends the response back through that same adapter. In the host profile Plug provides
the connection struct and adapter behaviour.

## Generated test transport

The [transport](../../src/test_transport.ex) implements all twelve callbacks
of Plug.Conn.Adapter. The [Temper policies](src/transport.temper) choose
the byte count and completion flag for each read. The host splits binaries
at byte offsets, even inside UTF-8 sequences. HEAD requests skip the body
callback, including file access and iodata conversion. Messages carry
a request reference so one owner can handle several requests.

The [test connection constructor](../../src/test_connection.ex) uses
[portable parameter handling](src/test_params.temper). For GET and HEAD,
supplied values override the URL in `conn.params`, while URL values
win on the wire. For other methods the original query stays unchanged.
The compiler checks both query bindings and the transport before emitting
the [test helpers](../../src/test_client.ex). Test URLs must use trusted
schemes. The generated header checks recognize both test transports.

The second JSON pipeline uses `Temper.Plug.Test.conn/3` to build the
payload and `Temper.Plug.Test.sent_resp/1` to verify delivery. A single
response remains available for repeated checks. Notification helpers
drain only the requested kind and reference. Local comparisons include
48 request configurations and cross-process sends.

The optional `helpers` object on `test_connection` selects a generated
connection module and two [portable policies](src/test_cookies.temper).
The [binding](../../src/test_cookie_helpers.ex) rejects changes after
cookie fetching. It deletes all headers starting with the exact cookie
name and equals sign, preserving other names and header order. Recycling
starts with raw request cookies and overlays response values and deletions
using the same Temper function as cookie fetching. Session initialization
fetches a configured store or creates an empty session before applying
entries in order. The Mix consumer uses these helpers for ETS session
creation, renewal and deletion. The generated client covers the public
functions of Plug.Test 1.18.1. Its deprecated `__using__/1` macro remains
outside this binding.

## Adapter callbacks

The Temper source declares `@fun interface AdapterQuery<S, R>(state: S): R`.
The generated helper invokes the function as `query.(state)`. For a host
binding the compiler checks the substituted signature and verifies the
body calls the callback once with the original payload. This lets the
generated Plug entry point call `adapter.get_peer_data(state)` directly.
The same check accepts an anonymous `fn (S): R` callback.

For body reads and protocol upgrades, `BodyReader<C, S, O, R>` and
`AdapterUpgrade<C, S, P, A>` receive an `AdapterUpdate<C, S>`. Only the
adapter knows the next payload. The update callback must return the
original connection type, so the binding rejects even a callback returning
`AnyValue`. The compiler also checks the call order and verifies that the
update receives the new payload.

The portable reader compiles to ordinary Elixir functions.

```elixir
def read_body(conn, state, options, read, advance) do
  update = fn next ->
    advance.(conn, next)
  end
  read.(state, options, update)
end
```

The generated Plug binding can then specialize this call to
`adapter.read_req_body(state, opts)` and install the payload on
`:ok` or `:more`. The error branch leaves the connection alone.

Body reads and upgrades share a sealed [Temper selector](src/body.temper).
Each binding can name its selector and variants with
`"reply": {"function": "adapterReply", "advanced": "AdapterAdvanced", "rejected": "AdapterRejected"}`.
The compiler verifies that each variant calls only its designated continuation
once. The portable library contains these generated clauses.

```elixir
def adapter_reply(%AdapterAdvanced{}, commit, _) do
  commit.()
end

def adapter_reply(%AdapterRejected{}, _, reject) do
  reject.()
end
```

At the host boundary the compiler emits the selected actions directly into
the native tuple patterns. Reads return the original error tuple. A rejected
upgrade raises for `{:error, :not_supported}`. Neither path retries the adapter.
Bindings without a selector retain the same native behavior.

## Running middleware

[runSteps](src/callbacks.temper) accepts a starting value, a list of opaque
steps, a stop predicate and an invocation callback. The compiler recognizes
the list traversal and generates a single pass.

```elixir
def run_steps(current, [], _, _), do: current

def run_steps(current, [step | steps], halted, invoke) do
  if halted.(current) do
    current
  else
    run_steps(invoke.(current, step), steps, halted, invoke)
  end
end
```

The empty clause avoids one extra predicate call. At the host boundary,
the same traversal can use a private three-argument loop with the two
callbacks inlined. A changed predicate or argument order fails the shape
check and the host calls the original Temper function. The upstream
harness checks for the specialized local loop in the generated BEAM.

`Temper.Plug.run/3` accepts unary functions and module/options pairs.
The host binding resolves each pair on demand. A step skipped after a halt
never runs its initializer. The portable `runPipeline` remains available
for lists of unary functions. The generated router uses Temper.Plug.Builder and generated forwarding. The test adapter suppresses the response body
for HEAD even after middleware rewrites the method to GET.

The comparison harness checks 176 forwarding combinations, including
nonmatching requested paths. Plug selects a suffix by length. The
Temper implementation also handles negative split offsets when a
requested path is longer than the incoming path. The host restores
`path_info` and `script_name` and preserves changes to other fields.

### Cookie benchmark

After generating the library, run `elixir cookie_benchmark.exs` in this
directory. The benchmark passes pre-encoded binaries to both folds to
isolate iteration and header construction. It checks exact equality with
a native Elixir reduction, with either no existing headers or two
existing set-cookie headers. Each result is the median of nine samples
of process reductions per call after warmup.

On Elixir 1.18.3 and OTP 27, inserting `Enum.to_list/1` before the fold
changed header order at 33, 64 and 129 entries. The direct fold preserved
Plug order for every tested map. This experiment makes no assumption
about enumeration order on other OTP releases.

With two existing headers, the private `prepend/2` call cost roughly
one extra reduction per cookie before inlining. The backend now emits
`@compile {:inline, [prepend: 2]}` for this private single-cell list
constructor. The BEAM compiler handles substitution and argument
evaluation. These measurements describe this microbenchmark only.

| Cookies | Native fold | Generated before inlining | Generated with inlining |
| ---: | ---: | ---: | ---: |
| 0 | 13.01 | 13.01 | 13.01 |
| 1 | 21.03 | 22.03 | 21.03 |
| 32 | 270.50 | 302.50 | 270.50 |
| 33 | 412.04 | 444.99 | 412.04 |
| 64 | 788.27 | 852.20 | 788.29 |
| 129 | 1583.93 | 1712.37 | 1583.49 |

## Pipeline benchmark

Run `ERL_FLAGS='+S 2:2' elixir benchmark.exs` here after building.
The benchmark checks the returned connections and alternates execution
order over nine samples of 20,000 calls. On Elixir 1.18.3 and OTP 27,
one local run gave these medians. Wall times vary with host load.
Both module scenarios use the same upstream Plug.Head implementation.

| Scenario | Plug ns/run | Generated ns/run | Plug reductions | Generated reductions |
| --- | ---: | ---: | ---: | ---: |
| One unary step | 55 | 68 | 13 | 13 |
| Eight unary steps | 235 | 325 | 34 | 34 |
| 64 unary steps | 1572 | 2326 | 202 | 202 |
| Eight modules | 758 | 861 | 50 | 50 |
| Halt at first step | 119 | 147 | 12 | 13 |

For eight unary steps the original `Enum.reduce_while/3` version used
112 reductions, direct tail recursion used 82 and the specialized loop
used 34. The specialized version still takes longer than Plug in this
run. Equal reduction counts do not imply equal timings or bytecode.

### Chunk benchmark

Run `ERL_FLAGS='+S 2:2' elixir benchmark.exs --chunks-only` to isolate
these cases. The no-op adapter returns `:ok`. The portable path uses
the traversal and write callbacks, then supplies a `ChunkAccepted`
struct to the sealed reply selector on each write. The harness checks
that all three paths return the same connection. These are median
process reductions per call with the settings above.

| Input | Plug | Generated binding | Portable callbacks |
| --- | ---: | ---: | ---: |
| Empty list | 6.01 | 6.01 | 9.01 |
| List of 64 empty lists nested over an empty binary tail | 201.01 | 201.01 | 464.01 |
| Byte followed by 64 empty lists | 10.01 | 10.00 | 18.02 |
| List of 64 empty lists nested over a nonempty binary tail | 203.01 | 203.01 | 469.02 |

A byte at the head stops traversal immediately. With an empty head,
the specialized clauses can tail-call the next step without invoking
a projection callback for every cell. Matching reduction counts here
do not establish BEAM byte parity.

### Method override benchmark

The same script also calls each MethodOverride module directly using
prebuilt connections. Median reductions per call on Elixir 1.18.3 and
OTP 27 over nine samples of 20,000 calls were as follows.

| Request | Override value | Plug | Generated |
| --- | --- | ---: | ---: |
| GET | `pAtCh` | 4 | 4 |
| GET | 4,096 lowercase z characters | 4 | 4 |
| POST | `pAtCh` | 27.06 | 35.02 |
| POST | 4,096 lowercase z characters | 9,134.72 | 4,109.01 |

GET skips validation for both sizes. The short successful POST fell from
170.24 reductions with the scalar loop to 36.02 after lowering and 32.02
with inlining. Supporting Access adds three reductions per POST on both
inputs. On a long miss the generated comparison rejects each verb
by byte length, although the host still validates the whole binary. The
measurements cover only the four inputs shown.

The compiler generates this private helper from the scalar loop in
[the portable middleware](src/middleware.temper).

```elixir
@compile {:inline, [matches_verb: 2]}
defp matches_verb(value, verb) do
  byte_size(value) == byte_size(verb) and String.upcase(value, :ascii) === verb
end
```

The compiler verifies both index advances, the exact ASCII range and
offset, the equality update, and the final exhaustion checks. Every call
must supply a literal ASCII target of at most 64 bytes. This bounds the
temporary uppercase binary. Escaped functions and dynamic targets keep
the original loop. The integration suite compares all 104 ASCII case
variants of the three verbs, all 3,584 single-byte substitutions, Unicode
lookalikes and a long miss against upstream Plug.

### Early return benchmark

The [credential check](src/ssl.temper) returns nullable strings. The
compiler can keep the fallthrough path lazy and return the selected
value directly.

```elixir
def ssl_missing_option(sni, pairs, key, cert) do
  cond do
    (sni or pairs) -> nil
    (not key) -> "missing option :key/:keyfile/:certs_keys"
    (not cert) -> "missing option :cert/:certfile/:certs_keys"
    true -> nil
  end
end
```

After building the example, run this from its directory.

```sh
ERL_FLAGS='+S 2:2' ERL_COMPILER_OPTIONS='[deterministic,no_line_info]' elixir guard_benchmark.exs
```

To compare compiler revisions, generate the same example with each
revision and pass the corresponding `temper.out/elixir/middleware/lib/main.ex`
path to the script in separate VMs. The script compiles each as `main.ex`
with docs and debug info disabled, checks the returned values and reports
the median process reductions per call across nine samples of 20,000 calls.
This measures VM work, not elapsed time.

| Input | fe9e7f7 | 9ca1413 |
| --- | ---: | ---: |
| SNI configured | 5.02 | 4.00 |
| Missing key | 5.02 | 4.00 |
| Key and certificate configured | 4.00 | 4.00 |
| Literal segment `posts` | 9.04 | 8.00 |
| Capture `:id.json` | 85.06 | 84.06 |
| Invalid segment `:bad:route` | 21.04 | 19.02 |

On Elixir 1.18.3 with OTP 27, the `Code` chunk of `Temper.Middleware`
went from 17,298 to 16,895 bytes. That measurement excludes nested
modules and host adapters. The generated source contained 40 explicit
`throw({:temper_return, ...})` sites before this change and 15 after it.
Returns from inside loops can still need a nonlocal exit.

### Delivery selector benchmark

The same script also measures the three prepared modes and an unknown
state when `delivery_mode/5` is present. The table compares the same
Temper sources on Elixir 1.18.3 and OTP 27. Only `delivery_mode/5` and
`send_action/4` changed in the portable module.

| Generated selectors | Root BEAM `Code` bytes | Median reductions per call on each path |
| --- | ---: | ---: |
| Nested comparisons (`34f23d7`) | 17,127 | 4.00 |
| Literal binary patterns (`4ad13ff`) | 17,292 | 4.01 |
| Guarded function heads (`38fe36a`) | 17,127 | 4.00 |

The compiler uses exact equality guards to retain the smaller code size.
The adapter path specializes the selector separately. Its generated
`bindings.ex` was byte-identical to the 111,553-byte file before the
delivery policy moved into Temper. This comparison covers generated
source within the port. See the [upstream BEAM comparisons](#comparing-upstream-beam-files) for
differences between the port and Plug.

### Additional comparisons

The comparison exercises all ASCII pairs for escaping and both quoted and
unquoted tokens, mixed Unicode, raw URL queries and 1,000 header lists.
It also compares 1,000 request and response lookups across combinations
of repeated keys, empty values, exact case and missing keys.
Deletion tests compare 1,560 whole connections across four unsent states
and check exception precedence across the four remaining states.
The HTML binding also compares exact iodata structure and flattened output
for all 65,536 two-byte inputs, long runs, empty input and mixed Unicode.
This covers invalid UTF-8 on the host. The portable `htmlEscape` function
continues to operate on Unicode strings. BEAM byte parity is separate.

## Binding rules

Place `elixir.bindings.json` beside `config.temper.md`. Each entry names
a module under `Temper.` outside the generated library namespace
and one exported Temper function. Entries may share a module if their
Elixir function names and arities do not collide. Functions must have required arguments,
no bubbles and no explicitly threaded mutable heap. Generic bindings check their type parameters and callback signatures
before passing opaque host values into generated code.

* `plug_run` requires `<T, S>(T, List<S>, fn (T): Boolean, fn (T, S): T): T`.
  Separate unconstrained parameters keep connections and steps opaque.
  The [host binding](../../src/plug_run.ex) checks returned connections and
  supports `log_on_halt`.
* `plug_forward` accepts three lists of strings and returns a pair of lists
  of strings. The [host binding](../../src/plug_forward.ex) passes options
  through directly, without calling the target's initializer.

* `byte_escape` takes a function of type `(Int): String?` and a target
  `name`. Each branch must compare the parameter to a distinct ASCII value
  and return a string literal. The fallback must return null. The compiler
  rejects side effects and non-ASCII keys. An ASCII byte cannot occur
  inside a multibyte UTF-8 character, so the same rules work on text and
  arbitrary binary data. The binding generates `name/1` and
  `name_to_iodata/1` using a [tail-recursive scanner](../../src/byte_escape.ex).
  Unchanged runs become binary slices. Only the binary API flattens the
  result. The upstream harness reads the six pinned HTML examples and
  runs them with ExUnit's `doctest_file` on both targets.

* `plug` generates `init([])` and `call(conn, [])`. It declares `@behaviour Plug`
  on the host and `@behaviour Temper.Plug` in the native fixture.
  The function result replaces the single `update` field on the existing
  struct, preserving the adapter and every unmentioned field.
* `conn_map` binds the [generic map operations](src/maps.temper) to
  `assigns` or `private`. A single insertion generates `assign/3` or
  `put_private/3` with an atom key guard. An entry fold generates
  `merge_assigns/2` or `merge_private/2` with no key guard. Both preserve
  the connection state, including after sending a response. The compiler
  verifies the generic signature and the entire operation before accepting
  host keys or lazy enumerables. This ensures that the generated code
  passes host values straight to `Map.put/3` or `Enum.into/2` without
  converting keys or traversing an input twice.

  Setting `"tasks": true` on the `assigns` insertion also generates the
  deprecated task helpers. The compiler rejects this option on merges or
  private data. The task belongs to the calling process. Awaiting it reads
  the task with `Map.fetch!/2`, waits up to 5,000 ms by default and replaces
  only its key via `assign/3`. A missing key, a different owner and a timeout
  retain their native error behavior. The [Mix consumer](mix_smoke.sh)
  passes an asset path between two plugs this way before pushing it and
  sending the final response.

* `conn` projects ordered `inputs` from a connection and returns the
  function result directly by default. An optional `update` of `req_headers`
  or `resp_headers` requires a result of type `List<Pair<String, String>>`.
  The generated function raises `Plug.Conn.AlreadySentError` before argument
  validation outside the four unsent states, then updates just that field
  on valid calls. Updating `halted` instead requires a Boolean result and
  works in every state. A zero-input function returning only a scalar literal
  can be inlined, as in the generated `halt/1` below.

  ```elixir
  @spec halt(Plug.Conn.t()) :: Plug.Conn.t()
  def halt(%Plug.Conn{} = conn), do: %{conn | halted: true}
  ```

  The compiler derives a projection's spec from the Temper return type.
  It handles integers, booleans, strings, nullable values, lists and pairs.
  An update always returns the connection. For example, projecting `port`
  into this function in a library named `probe` preserves nested nullability.

  ```temper
  export let details(port: Int): List<Pair<Int, String?>> {
    [new Pair<Int, String?>(port, null)]
  }
  ```

  ```elixir
  @spec details(Plug.Conn.t()) :: [{integer(), binary() | nil}]
  def details(%Plug.Conn{} = conn), do: Temper.Probe.details(conn.port)
  ```

  An optional `name` chooses the Elixir function
  name. Each `arg` input exposes a String parameter guarded by `is_binary/1`.
  The `req_headers` and `resp_headers` inputs require
  `List<Pair<String, String>>`. Plug already stores them as lists of tuples.
  A filter comparing the key with a captured string followed by a direct
  value projection compiles to one traversal.

  ```elixir
  def get_header(headers, key) do
    (for {^key, value} <- headers, do: value)
  end

  def delete_header(headers, key) do
    List.keydelete(headers, key, 0)
  end
  ```

* `prepend_headers` requires two header lists and a proven concatenation
  in the order shown below. Plug validates pairs in sequence and retains
  non-pair elements unchanged. A reversed concatenation or repeated input
  fails compilation. The portable operation comes from
  [headers.temper](src/headers.temper).

  ```elixir
  def prepend_headers(current, incoming) do
    (incoming ++ current)
  end
  ```

  The host checks response state before the list guard. Prepending uses
  the same response validation as the single setter. The local test
  compares 512 combinations across two operations, two adapters, eight
  states and sixteen input lists or invalid arguments. These include
  non-UTF-8 bytes, multiple errors in one list and repeated keys.

* `put_header` generates single and bulk operations for the selected
  header field. The [Temper implementation](src/headers.temper) maps
  over existing entries with a local flag. The backend checks that only
  the first match changes and that a miss appends the same pair. This
  permits one native operation for both cases.

  ```elixir
  def put_header(headers, key, value), do: List.keystore(headers, key, 0, {key, value})
  ```

  The Elixir binding reduces arbitrary enumerables with `Enum.reduce/3`.
  Each step validates a pair before calling the portable setter. No
  later entries are pulled after an error. The host checks request
  restrictions and the test adapter's lowercase rule.

  For response headers the optional `checks` object names two exported
  Temper predicates. The compiler verifies that the key rejects colon,
  newline, carriage return and NUL, and the value rejects the same set
  except colon. A single `:binary.match/2` checks each binary. Cookie
  delivery in the same module reuses the value predicate. Without this
  option the binding retains the inline tests. Local comparisons cover
  all 65,536 two-byte sequences as both keys and values.

* `update_header` requires a matching `put_header` in the same module.
  It checks connection state and argument types before passing a unary
  callback to Temper. Missing keys use the initial value directly.
  Existing keys pass only the first matching value to the callback.
  The generated setter validates its result. Tests observe callback
  counts and exceptions, including rejection after sending.

  The generated callback dispatch matches the empty list and binds the
  first item directly. It still constructs the list of matching values.

  ```elixir
  def updated_header_value(headers, key, initial, transform) do
    values = get_header(headers, key)
    case values do
      [] -> initial
      [first | _] -> transform.(first)
    end
  end
  ```

* `response_header` accepts an exported `(String, String?): String`
  formatter, a lowercase header token, a function name and a default
  string. The same host module must provide the response setter via
  `put_header`. The generated default applies only when the caller omits
  the third argument. Passing `nil` suppresses the charset parameter.
  Argument guards run before the setter checks connection state.
  Tests compare 448 combinations of states, media types and charset
  arguments, including arbitrary binary data and malformed inputs.

* `before_send` requires the generic signature
  `<T>(List<fn (T): T>, fn (T): T): List<fn (T): T>`. The host supplies
  the connection type. The binding checks response state before function
  arity and updates only `conn.private[:before_send]`. This is the portable
  function generated from [callbacks.temper](src/callbacks.temper).

  ```elixir
  def register_before_send(callbacks, callback) do
    [callback | callbacks]
  end
  ```

  The comparison checks that registration preserves the exact functions
  and defers execution. Registering A then B appends B then A to the
  response body.

* The [standalone callback fixture](callback_runner.exs) exercises
  `run_before_send` separately from the packaged connection.
  It requires `<T>(List<fn (T): T>, T): T`. The generated
  binding initializes the connection state for a normal, file or chunked
  send. The optional `states` predicate uses the same literal membership
  check as `unsent`. Here `isPrepared` generates the guard
  `when state in [:set, :set_file, :set_chunked]`. An unset connection
  can register callbacks but cannot run them. It checks the state only after every callback has run. A temporary
  change is valid when a later callback restores the expected state.

  ```elixir
  def run_callbacks(callbacks, initial) do
    Enum.reduce(callbacks, initial, & &1.(&2))
  end
  ```

  The shipped senders use the portable reducer inside `sendResponse`.
  Local comparisons call all three senders directly, check the state seen
  by each callback, and verify that changing the final state prevents
  delivery for normal, file and chunked responses.

* `plug_parsers` binds [Temper policies](src/parsers.temper) and the
  [ordered step loop](src/callbacks.temper) to [Plug callbacks](../../src/parsers.ex).
  The compiler verifies the signatures, matches the loop before specializing
  it and checks that the form parser and connection share a query decoder.
  Only `{:next, conn}` advances to another parser. Passing an unhandled
  media type leaves an unfetched body intact. Parameters merge in order
  from query to existing values, body and finally path. The runner checks
  BEAM imports for dispatch and policy calls and checks both the shorthand
  and explicit modules for all three built-in parsers at initialization. Both profiles use
  generated multipart scanners. The default profile still uses Plug's
  connection and upload structs and several host exceptions.
  Parser names come from trusted application configuration.

  The optional `resolve` setting selects `resolveParser`. It takes the
  atom name, the original module and the three configured built-ins.
  Temper maps explicit Plug built-ins to the configured modules and
  returns any other explicit module unchanged. Only short names use
  the host's Unicode uppercase callback. An unknown short name such
  as `:CuStOm` invokes the expansion callback for `Plug.Parsers.CUSTOM`.
  The adapter still merges local options and calls each selected
  module's `init/1` in order. Older manifests use the Elixir resolver.

* `media_type` accepts a generic fallback and a success callback taking
  two strings and a string map. [The Temper parser](src/media.temper)
  invokes the callback only after checking the entire media range.
  The generated functions pass `:error` and `&{:ok, &1, &2, &3}` and
  set the wildcard flag to true for `media_type/1` and false for
  `content_type/1`. The dispatcher must name a generated media module.
  `binary_map` exposes the parameter parser and `binary_list` exposes
  the comma-separated list parser. Differential tests cover 1,024
  parameter strings, 2,560 media calls with individual bytes and 432
  combinations of wildcards, whitespace and parameter syntax.

* `utf8_validator` requires an exported `(String, Int): String` diagnostic.
  The [native clauses](../../src/validate_utf8.ex) consume UTF-8 scalars
  directly from a binary. On malformed input they pass the context and
  unsigned leading byte to [Temper](src/query.temper) and raise the
  requested exception. Valid input returns `:ok` without formatting the
  context. Comparisons exercise all 65,536 two-byte inputs after a valid
  Unicode prefix, truncated sequences, surrogate encodings, overlong forms,
  code points above U+10FFFF and a 400,000-byte valid binary.

* `json_parser` uses the [Temper media and nesting policies](src/parsers.temper)
  and [Elixir callbacks](../../src/json_parser.ex). The dispatcher’s optional
  `json` entry points to a parser sharing its connection module. Omitting it
  keeps upstream JSON resolution. Initialization checks the decoder module,
  function and arity. A matching request reads the body once. An empty
  body returns an empty map without calling the decoder. Non-map terms
  are wrapped under `"_json"`, including `nil` and `false`. The
  `:nest_all_json` option wraps maps as well. Only decoder exceptions
  become `Plug.Parsers.ParseError` by default. Tests run the pinned upstream fixture
  decoder, a custom decoder returning arbitrary Elixir terms and the built-in
  `JSON` module through a compiled Temper.Plug.Builder pipeline.

* `form_parser` requires a `connection` with a `read_body` binding and a
  `query_module` with a `query_decoder` binding. The compiler checks that
  [parseForm](src/body.temper) calls its reader once on an exact match
  for `application/x-www-form-urlencoded` and otherwise returns the
  unchanged fallback. It emits separate `parse/5` clauses. The
  [host binding](../../src/form_parser.ex) implements `Plug.Parsers`,
  forwards reader options and extra arguments, and returns the reader’s
  updated connection on success or a partial read. The default length
  is 1,000,000 bytes. A partial read signals `:too_large`. Timeouts and
  other errors raise the corresponding Plug exceptions.
* `query_encoder` accepts an exported function with two unconstrained
  type parameters for the entry and the rendered fragment. The
  [Temper implementation](src/query.temper) filters omitted entries,
  builds paths from escaped keys and calls the renderer once per kept
  entry. A nullable name distinguishes list elements from empty keys.
  The [Elixir binding](../../src/query_encoder.ex) dispatches on structs,
  maps, keyword lists, lists and scalars. Duplicate keyword keys retain
  their first occurrence. A custom value encoder sees scalar values
  including structs and skips nil. The binding escapes the result with
  `URI.encode_www_form/1` and flattens the iodata once.

  Map traversal uses `Enum` to match Plug's callback order. On OTP 27
  `Map.to_list/1` produced a different sequence for a 128-entry map.
  Comparisons check traversal on both sides of the 32-entry boundary
  and byte equality for encoded keys and values. An encoder-only Mix
  project has no Plug dependency.
* `query_decoder` checks the [Temper fold](src/query.temper) against
  `<D>(String, D, fn (D, String, String): D): D`. The fold skips empty
  segments and splits each field at the first literal equals sign.
  The example selects `"path": "queryPath"` and `"groups": "queryInsert"`.
  Temper splits the key, links a new group to its parent only on first use
  and records the leaf on every call. Elixir supplies byte sizes, prefix
  slices, map operations and pointer construction. The compiler checks
  callback signatures against three distinct type parameters for the
  decoder, group identifier and stored value. Older manifests can still
  select `"groups": "queryGroups"` to link groups in Elixir.

  Offsets are Int64 and
  count both brackets. For `π[🐙][][leaf]`, the group prefixes end at
  byte offsets 2, 8 and 10. An empty root stays a string. An empty
  component after the root becomes a list entry.

  The [decoder binding](../../src/query_decoder.ex) uses
  `URI.decode_www_form/1`. Its optional `validator` must name a generated
  `utf8_validator` module. Omitting it emits private validation clauses
  for standalone use. A false validation option bypasses both paths.
  The example selects `"finish": "queryFinish"`. Temper folds each group
  from newest to oldest, decides which fields belong to it and calls
  Elixir to follow a link, insert a missing key or prepend an item.
  The compiler checks that the entries are `List<Pair<String?, T>>`
  and all values and callbacks use the same opaque type `T`. Omitting
  `finish` retains the earlier Elixir implementation for existing manifests.
  The root always becomes a map. Each nested group's latest key selects
  the container type. When a map follows an
  anonymous nested group, the group survives under the nil key. Tests
  compare 512 three-field combinations and cross-check intermediate
  decoder states and final values with Plug 1.18.1. A separate test
  hands off each of 512 sequences at four split points in both directions
  (4,096 handoffs). It resumes a second branch from each saved prefix
  to check that continuing one form leaves the other intact. The upstream
  runner requires the generated insertion and validator calls and rejects imports of
  `Plug.Conn.Query` or `Plug.Conn.Utils.validate_utf8!/3`
  in the generated decoder. The host defaults to `Plug.Conn.InvalidQueryError`.
  The native fixture selects `Temper.Plug.Conn.InvalidQueryError`.
* `query_pair` exposes the deprecated single-pair API independently of Plug.
  [Temper](src/query_pair.temper) splits the first opening bracket and
  subsequent `][` separators, keeps earlier scalar assignments, and
  prepends list items. Callers feed pairs in reverse order. In this API,
  `x]` writes to `x` and `[a]` leaves a map unchanged. The streaming API
  treats those keys literally. The [Elixir binding](../../src/query_pair.ex)
  supplies native map and list operations, preserving the distinction
  between an absent key and a stored nil. The compiler checks each callback
  against one opaque value type. Two tests compare 14,410 binary key,
  accumulator and value combinations and all intermediate results for
  512 three-pair sequences directly with Plug 1.18.1.
* `fetch_query` requires a `query_module` with a `query_decoder` binding
  and a generic merge accepting a map and a nullable map of the same type.
  The [connection binding](../../src/fetch_query.ex) checks the byte
  limit before decoding. Cached requests skip option processing entirely.
  Existing body and route parameters win on duplicate keys. The query
  map keeps its original values.
* `adapter_query` requires an exported `<S, R>(S, fn (S): R): R` function
  that calls the query once with its original payload and returns the
  result unchanged. The manifest selects one of the four metadata
  callbacks above. The compiler emits a direct call and checks
  `function_exported?/3` only for optional callbacks, matching Plug 1.18.1.
* `server_push` generates the deprecated `push` and `push!` arities.
  The [Temper policy](src/callbacks.temper) receives a zero-argument
  dispatch callback. This keeps header inspection, MIME lookup and adapter
  effects inside the unsent branch. Here is the generated Elixir.

  ```elixir
  def push_action(unsent, strict, dispatch, sent, unsupported, keep) do
    if (not unsent) do
      sent
    else
      accepted = dispatch.()
      if (strict and (not accepted)) do
        unsupported
      else
        keep
      end
    end
  end
  ```

  The [adapter binding](../../src/server_push.ex) prepends the MIME type
  inferred from the path only if the header list lacks an exact `"accept"`
  key. Duplicate headers retain their order. Both calls return the original
  connection on success. Only `push!` raises for a reply other than `:ok`.
  Exceptions from the adapter propagate in both cases. The comparison
  checks deprecation messages and arities against the pinned Plug release.
* `inform` uses the same status module and unsent states as `send_resp`.
  The [Temper selector](src/callbacks.temper) accepts the status, unsent
  flag, strict flag and four opaque action values. Its generated `cond`
  checks the 100–199 range before rejecting a completed response.
  The [host binding](../../src/inform.ex) passes the original headers
  to the adapter once. Only `{:ok, payload}` updates the connection.
  An unsupported adapter returns the original connection for `inform`
  and raises for `inform!`. The comparison pipeline sends 103 and 102
  before the final 200 response.
* `upgrade_adapter` shares the body reader’s continuation checks. The
  adapter must receive the original payload, protocol and arguments once.
  The generated guard uses the module’s `@unsent` states. A successful
  upgrade replaces the payload and sets `:upgraded`. An unsupported
  protocol raises `ArgumentError`. Completed responses raise
  `Plug.Conn.AlreadySentError` before dispatch. A pipeline can then halt
  explicitly without sending a response.
* `multipart_reader` requires the generic loop [readWhile](src/body.temper)
  and a `media_type` module. The [binding](../../src/multipart_reader.ex)
  keeps partial boundaries in `conn.private.plug_multipart` and carries
  the adapter payload through each step. After proving that the loop calls
  the predicate on the current cursor and performs exactly one advance per
  successful check, the compiler specializes the reader. Only a refill can
  continue scanning, so it tail-calls `scan_part/7` with the cursor fields.
  Empty prefixes reuse the adapter binary. The parser above this reader
  calls `read_while/3` for parts and `consume_multipart/6` for chunks.
  The example sets both `body_module` and
  `headers_module` to `Temper.Plug.Multipart`. The compiler checks for
  [`multipart_body`](#streaming-multipart-bodies) and
  [`multipart_headers`](#streaming-multipart-headers) bindings in the
  respective modules. Older manifests can omit either option to keep
  using Plug for that operation.
  The reader checks the accumulated byte count before scanning the next
  chunk. A partial result can therefore exceed the requested length.
  Tests compare complete connections at every split of a two-part request
  for three length limits. Other cases exercise one-byte chunks, skipped
  parts, missing boundaries, premature EOF and adapter errors.

* `plug_application` configures the Mix application that owns the upload
  supervisor and the key cache. The example uses this entry.

  ```json
  {"kind": "plug_application", "module": "Temper.Plug.Application", "keys": "Temper.Plug.Keys"}
  ```

  The compiler checks for one configuration, at least one upload service
  and distinct names under `Temper`. Mix starts the application automatically.
  For standalone execution, load `lib/application.ex` after the bindings and
  start `Temper.Plug.Application.start(:normal, [])` from a long-lived process.
  Starting only the upload service is sufficient for multipart parsing.

  The application owns a public named ETS table, as in upstream Plug.
  Signed and encrypted cookies and cookie sessions pass that table to
  Plug.Crypto via `:cache`. A worker restart removes its temporary files
  while preserving the cache. An application restart creates an empty table.
  Existing cookies remain readable with the same secret and settings.
  Without this entry, the generated supervisor stays unnamed and the
  existing host cache options remain unchanged.

* `upload` checks [two portable policies](src/uploads.temper) and
  generates a dedicated [GenServer](../../src/upload.ex). A reservation
  stops on success or after ten attempts. Handoff checks the current
  owner, leaves self-transfers alone and rejects stale owners. The server
  monitors each owner once, serializes transfers, ignores obsolete monitor
  references and removes the files on owner exit or orderly shutdown.
  It creates files exclusively under a random directory with mode 0700.
  Prefixes containing separators or NUL raise `ArgumentError`. File names
  differ from upstream Plug. Abrupt VM termination or an untrappable kill
  can leave files behind.

  The generated Mix application starts the service under a supervisor.
  The optional
  `upload` field on `multipart_parser` selects the service. Omitting it
  keeps `Plug.Upload.random_file!/1`. Both services return paths. The parser
  wraps each path in `%Plug.Upload{}` by default. With a generated service,
  set `"native_upload": true` on `multipart_parser` to construct that
  service’s own struct, such as `%Temper.Plug.Upload{}`. The compiler emits
  the struct before the parser, so Elixir checks the field names at compile
  time. Each value contains only `path`, `filename` and nullable `content_type`.

  The generated `give_away/3` accepts either struct or a binary path.
  Transfer each file through the service that created it, since the two
  services maintain independent ownership records.
  The upstream runner checks the parser's BEAM import and both policy
  imports. Local checks include twelve simultaneous transfer attempts.

* `multipart_parser` binds [media selection and field policy](src/multipart.temper)
  to [the host callbacks](../../src/multipart_parser.ex). The binding requires
  a matching multipart reader, query decoder and UTF-8 validator. The
  outer part loop calls `read_while/3`. The required `consume` entry names
  `consumeMultipart<S, C>`, which decides when to append, discard or read
  again. The binding checks that each read maps opaque state `S` to a chunk
  `C`, that both sinks return `S`, and that the budget and continuation
  callbacks return `Int64` and `Boolean`. Discarding advances the connection
  without writing the oversized chunk or requesting another one.
  A plain filename takes precedence over an extended filename. Empty
  filenames skip the part. Only a lowercase `utf-8''` prefix triggers
  percent decoding. Files stream to paths managed by `Temper.Plug.Upload` and
  close in an `after` clause. Text fields accumulate as reversed chunks
  and flatten once for validation.
  The required `budget` entry names a Temper predicate with signature
  `(Int64, Boolean): Boolean`. The parser calls it with `false` before
  accepting a chunk or starting another part and `true` before conversion.
  An exact fit still appends the chunk and permits the next part, so a
  malformed field or filename can raise before the size error. Conversion
  requires a positive balance. Elixir subtracts byte counts at full precision
  and clamps only the predicate input to the signed 64-bit range.
  [Pipeline tests](multipart_budget_cases.exs) compare both consumers with
  Plug for binary uploads, UTF-8 validation and limits up to 2⁸⁰ bytes.
  Custom converters receive parts in reverse order, including unnamed
  fields. The required `params` entry selects the default converter.
  It takes a list of opaque parts, an initial decoder, a nullable name
  reader and a callback that adds one named part to the decoder.
  [Temper restores wire order](#multipart-parameter-order) before query
  assembly. The dispatcher's optional `multipart`
  setting redirects both `:multipart` and `Plug.Parsers.MULTIPART`.
  Without that setting the upstream module remains the default.

* `read_body` specializes [readBody](src/body.temper) when the reader
  receives the original state, options and a continuation that updates
  the original connection with the next state. The compiler checks that
  the reader runs once. The generated function calls the adapter directly,
  returns errors unchanged and preserves the distinction between `:more`
  and `:ok`. The comparison suite includes a multi-read Temper.Plug.Builder
  pipeline and the generated URL-encoded parser.
* `send_resp` requires `<T>(List<fn (T): T>, T, fn (T): T, fn (): Void): T`.
  Temper controls the order of effects. A callback or adapter failure
  prevents notification.

  ```elixir
  def send_response(callbacks, initial, deliver, notify) do
    ready = run_callbacks(callbacks, initial)
    sent = deliver.(ready)
    notify.()
    sent
  end
  ```

  The [portable test](src/middleware.test.temper) records delivery and
  notification in the same mutable string. Its generated ExUnit helper
  shares that string between the two callbacks.

  ```elixir
  defp temper_callback_2_3_send_response(state, callbacks, initial, deliver, notify) do
    ready = Temper.Middleware.run_callbacks(callbacks, initial)
    {sent, state} = deliver.(ready, state)
    {_, state} = notify.(state)
    {sent, state}
  end
  ```

  The [comparison suite](compare.exs) throws both `:temper_bubble` and
  `:host_failure` from a before-send hook. The first two hooks leave
  messages in the mailbox. Retrying the original connection at 201 runs
  all three hooks, sends only the retry header and body to the adapter,
  then notifies the owner once. The test checks the whole message sequence
  so a later event cannot hide a duplicate or an ordering error.

  The optional `action` field names an exported selector with signature
  `<T>(String, T, T, T): T`. The three action parameters represent a
  missing response, delivery and an already sent response. The compiler
  checks that each branch compares the state with a distinct known name
  and each result directly returns an action. Only `"set"` may select
  delivery. A legacy manifest without `action` keeps the default dispatch.

  ```temper
  export let sendAction<T>(state: String, missing: T, deliver: T, sent: T): T {
    if (state == "unset") {
      missing
    } else if (state == "set") {
      deliver
    } else { sent }
  }
  ```

  These generated clauses select a single operation before any callbacks run.

  ```elixir
  def send_resp(%Plug.Conn{state: :unset}), do: raise(ArgumentError, "cannot send a response that was not set")
  def send_resp(%Plug.Conn{state: :set} = conn), do: deliver_response(conn)
  def send_resp(%Plug.Conn{}), do: raise(Plug.Conn.AlreadySentError)
  ```

  Both `send_resp` and `run_before_send` accept an optional `state_error`
  policy with signature `<T>(T, T, fn (T, T): Boolean): String?`.
  [Temper](src/callbacks.temper) compares the prepared state with the
  final callback result once. Elixir supplies strict equality so the
  states stay atoms. The generated sender checks the result before
  encoding cookies, opening a file or starting a stream.

  ```elixir
  case Temper.Middleware.response_state_error(expected, ready.state, &Kernel.===/2) do
    nil -> :ok
    message -> raise ArgumentError, message
  end
  ```

  Older manifests omit `state_error` and keep the inline state check.

  The optional `delivery` policy chooses the transport from the original prepared state.
  The example exports this function in [callbacks.temper](src/callbacks.temper).

  ```temper
  export let deliveryMode<T>(state: String, response: T, chunked: T, file: T, invalid: T): T {
    if (state == "set") {
      response
    } else if (state == "set_chunked") {
      chunked
    } else if (state == "set_file") {
      file
    } else { invalid }
  }
  ```

  The standalone library emits guarded function clauses.

  ```elixir
  def delivery_mode(state, response, _, _, _) when state === "set", do: response
  def delivery_mode(state, _, chunked, _, _) when state === "set_chunked", do: chunked
  def delivery_mode(state, _, _, file, _) when state === "set_file", do: file
  def delivery_mode(_, _, _, _, invalid), do: invalid
  ```

  The Plug binding specializes that selection to the following atom
  patterns. No state string or callback closures are allocated for the
  selection. Only the chosen operation evaluates its arguments.

  ```elixir
  case expected do
    :set ->
      {:sent, adapter.send_resp(payload, ready.status, headers, ready.resp_body)}

    :set_chunked ->
      {:chunked, adapter.send_chunked(payload, ready.status, headers)}

    :set_file ->
      {path, offset, length} = file_range
      {:file, adapter.send_file(payload, ready.status, headers, path, offset, length)}
  end
  ```

  The compiler checks the opaque result type, complete coverage, unique
  states, direct parameter returns and rejection of unknown states. Each
  state must match its adapter contract. Only a file send has a range.
  An unexpected atom still raises `CaseClauseError`. Older manifests
  without `delivery` keep the same three operations and clause order.
  The ABI-specific calls and completed state tags remain in the backend.

  The optional `unsent` field names an exported `(String): Boolean`
  predicate. The compiler accepts only a direct comparison or disjunction
  comparing the argument to known Plug state names. The example's
  `isUnsent` becomes a module attribute used in response, header and
  callback guards. There is no runtime string conversion.

  ```elixir
  @unsent [:unset, :set, :set_chunked, :set_file]
  ```

  The generated `resp/3` validates status before raising on a sent
  connection. In the same state, `put_status/2` immediately raises.
  Tests compare 720 preparations and 80 status updates across eight
  states. The optional `status_module` selects another generated binding.
  The example points to `Temper.Plug.Conn.Status`. Omitting the field
  preserves the previous upstream status lookup.
  Body validation accepts binaries and lists without flattening iodata.

  The optional `cookie_headers` field names an exported fold. The
  [Temper implementation](src/callbacks.temper) accepts a list of pairs
  with opaque cookie options. The generated library uses the same
  function for ordinary lists and the response map.

  ```elixir
  @compile {:inline, [prepend: 2]}
  defp prepend(item, tail) do
    [item | tail]
  end

  def cookie_headers(cookies, headers, encode) do
    Enum.reduce(cookies, headers, fn entry, current ->
      cookie = encode.(elem(entry, 0), elem(entry, 1))
      prepend({"set-cookie", cookie}, current)
    end)
  end
  ```

  The compiler verifies the encoder signature and requires the entries
  parameter to appear only as the receiver of a direct reduction seeded
  with the original headers. This keeps the native map away from
  list-specific operations. The host supplies `&encode_cookie!/2` so
  byte validation happens before the next entry. Older manifests
  without the field keep their native fold.

  [The cookie benchmark](#cookie-benchmark) demonstrates why preserving
  direct map enumeration matters for wire order.

  The optional `cookie_overflow` field selects a Temper predicate on the
  byte count of the entire encoded cookie, including its attributes.

  ```temper
  export let cookieOverflow(encodedBytes: Int64): Boolean {
    encodedBytes > 4096i64
  }
  ```

  The compiler derives the largest accepted count from the comparison.
  Both the guard and diagnostic use this value. The default for manifests
  without a predicate is 4096 bytes.

  ```elixir
  defp verify_cookie!(cookie, key) when byte_size(cookie) > 4096 do
    raise Plug.Conn.CookieOverflowError,
          "cookie named #{inspect(key)} exceeds maximum size of 4096 bytes"
  end
  ```

  A direct comparison such as `4097i64 <= encodedBytes` generates the
  same guard. Arithmetic, extra statements and negative limits are rejected.
  The adapter probe compares 4096 and 4097 encoded bytes against Plug,
  including Unicode, invalid UTF-8 and a trailing newline. Overflow takes
  precedence over control-byte validation and prevents delivery.

  The compiler's [Elixir template](../../src/send_resp.ex) checks the
  state after callbacks, supplies the encoder and byte checks to the
  fold, and calls the original adapter. Its result
  replaces the body and adapter payload. A successful send notifies the
  original owner once. Tests cover callbacks changing the owner or adapter,
  malformed cookies, duplicate sends, adapter errors, HEAD and iodata.
  The same Temper sequence opens a chunked response. The original
  adapter and owner are captured before callbacks. A successful stream
  starts in `:chunked` with the adapter's returned body and payload.
  Empty binaries and nested empty lists produce no adapter call.
  A nonempty chunk preserves the original iodata, including binary tails.
  Tests cover `:ok`, updated payloads and `{:error, reason}` replies.
  A failing callback prevents adapter dispatch and owner notification
  in all three modes.

  The optional `chunk` object names [Temper policies](src/transport.temper).
  Its `send` function receives opaque data, the emptiness result, an
  unchanged reply and a writer. The binding verifies that only nonempty
  data reaches the writer, exactly once and unmodified. Its `empty`
  predicate handles inputs without decoding the binary or assuming a
  proper list. The host supplies empty and cons tests plus head and tail
  projections. The compiler checks that each recursive call forwards all
  four callbacks unchanged and that a nonempty head skips the tail.

  The generated binding replaces these callbacks with native patterns.

  ```elixir
  defp empty_iodata?([]), do: true
  defp empty_iodata?(""), do: true
  defp empty_iodata?([head | rest]), do: empty_iodata?(head) and empty_iodata?(rest)
  defp empty_iodata?(_), do: false
  ```

  Swapping the disjoint empty and cons tests in Temper swaps the
  corresponding clauses. Reversing the recursive calls or changing a
  callback fails the build. Older manifests omit `chunk` and retain the
  default traversal. See the [chunk benchmark](#chunk-benchmark) for
  the traversal costs.

  The optional `chunk.reply` mapping associates the three native results
  with variants of the sealed `ChunkReply` interface. The portable
  [Temper function](src/transport.temper) selects one lazy action.

  ```temper
  export let chunkReply<R>(
    reply: ChunkReply, keep: fn (): R, advance: fn (): R, fail: fn (): R,
  ): R {
    if (reply is ChunkAccepted) {
      keep()
    } else if (reply is ChunkUpdated) {
      advance()
    } else { fail() }
  }
  ```

  Standalone Elixir callers can pass a struct and three functions.

  ```elixir
  def chunk_reply(%ChunkAccepted{}, keep, _, _) do
    keep.()
  end

  def chunk_reply(%ChunkUpdated{}, _, advance, _) do
    advance.()
  end

  def chunk_reply(%ChunkFailed{}, _, _, fail) do
    fail.()
  end
  ```

  The binding uses the same sealed dispatch analysis to prove that each
  variant invokes the action for its adapter contract exactly once.
  Swapped actions, extra calls and additional variants fail the build.
  The host provides the patterns and connection update. The resulting
  `case` requires no intermediate struct or action closures.

  ```elixir
  case adapter.chunk(payload, data) do
    :ok -> {:ok, conn}
    {:ok, body, next} -> {:ok, %{conn | adapter: {adapter, next}, resp_body: body}}
    {:error, _} = error -> error
  end
  ```

  Malformed replies raise `CaseClauseError` with the offending term,
  matching Plug. No second write or owner notification occurs. Omitting
  `reply` preserves the original three adapter patterns and their order.

* `conn_session` checks the [session functions](src/sessions.temper)
  and requires generated cookie fetching in the same module. The
  [connection API](../../src/conn_session.ex) converts atom keys to
  strings and preserves present null values. Writes set the default
  instruction with `Map.put_new/3`. The generated selector uses `cond`
  to check renew, drop and ignore in that order. As in Plug 1.18.1,
  clearing a fetched session has no separate sent-state guard.
  The optional `resolve` function controls [session fetching](#loading-a-session).
  The compiler checks that both unary callbacks accept and return the
  same unconstrained connection type and that the missing-session callback
  can return that type without arguments. Older manifests use a local fallback.
  The optional `entries` object names [Temper functions](src/maps.temper)
  for `put`, `delete` and optionally [`get`](#reading-session-values).
  The compiler checks the generic key and value
  types and verifies an unconditional insertion or guarded removal before
  emitting the calls. A function that only inserts an absent key would
  lose overwrites and is rejected. Older manifests retain direct map calls.

* `plug_session` implements the Plug behaviour. Its
  [host binding](../../src/plug_session.ex) selects the configured generated
  stores for `:ets` and `:cookie` and calls the generated resolver for other names.
  The optional `get` function shares the [lookup checks](#reading-session-values)
  with `conn_session`. It reads overrides, the commit instruction and the
  session value. Older manifests use `Map.get/3` directly.
  The optional `load` function [loads the session](#loading-a-session).
  The compiler checks the lazy reader and the shared identifier and
  value types in `Pair<I, Map<String, V>>`. Older manifests without
  `load` retain the Elixir fallback. The binding registers a before-send
  callback. The [Elixir adapter](../../src/plug_session_commit.ex)
  validates the action atom and supplies the store and cookie operations.
  [Temper](src/sessions.temper) returns the original connection for idle
  or ignored sessions. A write passes the original identifier to the store.
  A renewal removes any old record before requesting a fresh identifier
  with `nil`. A drop expires the cookie only if an identifier existed.
  The compiler checks that both identifier arguments and the delete and
  save callbacks agree on one opaque type distinct from the connection
  type parameter. Existing seven-argument commit functions still select
  the [legacy adapter](../../src/plug_session_legacy.ex).
  The tests check that a failed removal prevents the new write. The
  upstream runner checks BEAM imports for generated middleware and
  connection calls. Other stores remain dependencies.

* `module_resolver` generates `get/1` for a validated namespace. The
  [Temper policy](src/store.temper) returns explicit module atoms unchanged.
  The compiler lowers the seven-scalar prefix test to
  `String.starts_with?(name, "Elixir.")`. Only short names invoke the
  callback that uppercases and expands them with `Module.concat/2`.
  Use trusted configuration atoms here. Expanding arbitrary request data
  could create unbounded atoms. A standalone resolver needs no Plug dependency.
  Session manifests without a resolver retain Plug.Session.Store.get/1.

* `ets_store` implements Plug.Session.Store. The [Temper code](src/ets.temper)
  limits reservation to 100 attempts and refreshes the read timestamp only
  for a hit. The [timestamp hook](../../README.md#supplying-an-optional-callback)
  defaults to a no-op for read-only callers. The Plug adapter always
  passes a zero-argument function to update the timestamp on a hit.
  The compiler chooses the exhaustion callback from the signature.
  `reserveCounted` takes a callback of type `fn (Int): T`. Older policies
  using `fn (): T` cannot provide a count, so their error arguments retain
  Plug 1.18.1's limit of 100. The original `reserveRecord` API still works.
  The optional [`save` function](#reserving-and-replacing-ets-records)
  receives a nullable identifier and lazy reservation and replacement
  callbacks. Older manifests retain a local dispatch function.
  The [binding](../../src/ets_store.ex) uses OTP random bytes,
  Base64 and atomic `:ets.insert_new/2` for new records. The caller owns
  the table. Local tests force collisions, check the exact retry limit and
  exercise 32 concurrent writes. The upstream runner checks BEAM imports
  for all three portable functions and excludes calls to Plug.Session.ETS.

* `cookie_store` implements Plug.Session.Store. The [Temper policy](src/store.temper)
  tries the current profile before any configured rotation profiles.
  Only the first accepted result reaches the decoder. Writes select the
  signing or encryption callback for the current profile. The compiler
  lowers the read loop to the following Elixir.

  ```elixir
  def read_decoded_cookie(profiles, read, accepted, decode, missing) do
    case Enum.find_value(profiles, fn profile ->
      result = read.(profile)
      if accepted.(result), do: {:ok, decode.(result)}
    end) do
      {:ok, result} -> result
      nil -> missing.()
    end
  end
  ```

  A decoder may legitimately return `false` or `nil`. The compiler wraps
  the decoded value in `{:ok, result}` so either value ends the search.
  A throw or exception also stops rotation. Only a complete miss calls
  `missing.()`. The compiler applies this transformation to unthreaded
  loops where the predicate and decoder use the same mapped value and
  the fallback takes no arguments. The earlier four-argument reader
  still works through a compatibility adapter.

  On writes, the adapter first matches the required serializer, signing salt
  and key options. A missing field raises `MatchError` before user code runs.
  The [Temper writer](src/store.temper) then orders four callbacks. The
  compiler checks that both writers accept the type returned by the encoder
  and share a result type. It generates the following Elixir.

  ```elixir
  def serialize_cookie(encode, encrypted, sign, encrypt) do
    bytes = encode.()
    if encrypted.() do
      encrypt.(bytes)
    else
      sign.(bytes)
    end
  end
  ```

  A serializer that throws stops the operation. A successful encode with
  no encryption mode field raises `CaseClauseError` before the connection
  is read. Older three-argument writers retain this order through an
  adapter that supplies the serialized bytes to the selected callback.

  The [host binding](../../src/cookie_store.ex) uses Plug.Crypto for
  key derivation, signing, encryption, verification, decryption and
  non-executable term decoding. Projects with this binding declare
  `plug_crypto` directly. Use trusted configuration for serializers and
  salt providers. Treat the complete store configuration as sensitive,
  including prederived material and rotation options.

  Local tests use disposable inputs to write and read in both directions
  with the reference store. Signed output is compared byte for byte.
  Encrypted output is checked by reading the resulting session data.
  [Store comparisons](cookie_store_cases.exs) check that the current codec
  runs once after an older profile authenticates the cookie. A decode failure
  never restarts key rotation. They also compare messages, exceptions and
  return values for invalid tokens, malformed terms and valid terms.
  Plug 1.18.1 suppresses the authentication message for `log: false`.
  After successful authentication it still passes the configured level to
  Logger on malformed terms. On OTP 27 a level of `false` then raises
  `FunctionClauseError`. Use a valid Logger level such as `:warning`
  to get an empty session and a diagnostic in that case.
  The upstream runner checks session, test client and connection imports
  and excludes calls to the reference cookie store in the generated adapter.

* `fetch_cookies` checks three [portable functions](src/cookies.temper).
  Each header decodes independently. Later header lines override earlier
  lines. Response values then replace or delete keys in the combined map
  while leaving the request map intact. The [host binding](../../src/fetch_cookies.ex)
  handles unfetched state and accessors. Its required `values` entry selects
  [resolveCookies](src/cookies.temper). This generated function controls
  when each set of options is read.

  ```elixir
  def resolve_cookies(cookies, signed, encrypted, lookup, verify, decrypt, accepted, payload) do
    verified = read_cookie_values(cookies, signed.(), lookup, verify, accepted, payload)
    read_cookie_values(verified, encrypted.(), lookup, decrypt, accepted, payload)
  end
  ```

  Each pass looks up the original request token. If a name appears in
  both lists, the second pass can remove a verified value or restore a
  key removed by the first pass. Missing names keep response overlays.
  Both codecs return the same opaque reply type. Only an accepted reply
  supplies a payload, so verified `nil` and `false` remain in the map.
  The six-argument `readCookieValues` entry remains supported for older
  manifests.

  The [lookup probe](compare.exs) checks that duplicate names are read
  in order. When a signed lookup raises, the encrypted option is never
  accessed. Other tests cover 100 header and response combinations,
  overlapping options and upstream signing and encryption cases.
* `response_cookie` passes opaque keys and values to the generic
  `cookieOptions` function. On HTTPS it starts with a secure default.
  Later options win, including explicit `secure: false`. Deletion forces
  epoch expiry and zero age after all caller options. The
  [binding](../../src/response_cookie.ex) keeps the original term visible
  on fetched connections. The `wire` field selects the exported
  [cookieWire](src/cookies.temper) policy. Omitting it retains the old
  inline implementation for existing manifests.

  The binding pops the first sign and encrypt flags and rejects malformed
  flags with Plug’s `CaseClauseError`. The compiler checks three required
  Boolean inputs, three zero-argument producers returning the same
  unconstrained type `T`, and one `(String) → T` error callback. Temper
  selects exactly one operation before the connection state check.

  | Sign | Encrypt | Result |
  | --- | --- | --- |
  | No | No | Pass binary bytes through unchanged or reject a nonbinary value |
  | Yes | No | Sign the original term with Plug.Crypto |
  | No | Yes | Encrypt the original term with Plug.Crypto |
  | Yes | Yes | Reject the conflicting options before any codec runs |

  The optional `update` field selects [updateCookies](src/cookies.temper)
  for writes and deletions. It can be enabled independently of `wire`.
  The compiler checks two separate type parameters for response attributes
  and visible values. The loader returns the visible map. The generated
  result distinguishes three outcomes.

  | Generated result | Connection effect |
  | --- | --- |
  | `nil` | Raise `AlreadySentError` without invoking the loader |
  | `{response, nil}` | Store the response and preserve the unfetched marker |
  | `{response, cookies}` | Replace both maps and preserve the original request cookies |

  A fetched jar exposes the original term immediately. A signed or
  encrypted `nil` or `false` still has a key. Only an explicit deletion
  removes that key. Before the first fetch, writes and deletions change
  only the response map. The next fetch overlays its latest entries on
  the request headers.

  Local tests compare 512 writes and deletions across schemes, states
  and options. The [flag tests](compare.exs) also cover repeated keys,
  malformed flags, non-UTF-8 bytes and errors after a response was sent.
  Signed and encrypted values are read in both directions between Plug
  and generated code. The [upstream runner](upstream.exs) checks the
  compiled connection imports `Temper.Middleware.cookie_wire/7` and
  `Temper.Middleware.update_cookies/8`.
* `binary_map` exposes a Temper function of type
  `String → Map<String, String>` under a checked host name. The cookie
  decoder folds semicolon-separated segments into a map, retaining the
  first valid value for each key. Differential tests exercise every
  two-byte combination in keys and values, 6,859 segment triples and
  a long run of invalid UTF-8 continuation bytes.
* `cookie_encoder` names two [portable formatters](src/cookies.temper).
  `encodeCookie` writes the key, value and attributes in wire order.
  `cookieExpiry` formats English weekday and month names and pads the
  clock fields. The [host binding](../../src/cookie_encoder.ex) converts
  options, including iodata for domain and extra, and adds the requested
  seconds using the Erlang calendar. Year and age cross the boundary as
  decimal strings to preserve Elixir's arbitrary integer range.

  Run `cargo test -p tempest --test cli elixir_plug_string_and_branch_semantics`
  with Elixir installed to compare two Temper versions of `encodeCookie`.
  The test substitutes eleven appends and a final snapshot for the
  interpolation and rebuilds the library. Both Elixir source files must
  match. [The BEAM check](compare_formatters.exs) compiles each portable
  library with the same virtual filename in one VM and compares every
  module including debug chunks. This measures equivalence between the
  two Temper implementations. Upstream Plug behavior is tested separately.

  The example sets `cookie_module` on `send_resp` to
  `Temper.Plug.Conn.Cookies`. All three delivery modes use that module.
  Omitting the field retains the upstream encoder for existing manifests.
  BEAM checks verify the sender calls the generated encoder and both
  formatters are imported by that encoder. The round trip uses both generated
  functions. The redirected suite checks for residual upstream cookie imports.

  Differential tests cover 675 option combinations, 336 fixed-clock
  cases including leap days and negative ages, and nine malformed inputs.

* `send_file` requires a `send_resp` binding in the same module. The
  compiler checks that the exported predicate directly searches the
  path for a NUL byte. It generates this function from
  [callbacks.temper](src/callbacks.temper).

  ```elixir
  def invalid_file_path(path) do
    (:binary.match(path, "\u{0}") != :nomatch)
  end
  ```

  The [file binding](../../src/send_file.ex) accepts arbitrary binary
  paths. On a sent connection status conversion precedes the state error.
  Otherwise a NUL path fails before status conversion. The defaults are
  offset zero and length `:all`. The host clears the body and enters
  `:set_file` before calling the shared Temper sequence. The original
  adapter reads the file and supplies the final body and payload.
  Tests cover binary ranges, short reads, HEAD, changed owners and
  adapters, failed delivery and the absence of notification on failure.

* `status` accepts an exported nullary function returning a literal
  `List<Pair<Int, String>>` of unique codes in 100..999. The compiler
  reads the [63 built-in phrases](src/status.temper) directly from the
  typed syntax tree. The [Elixir template](../../src/status.ex) generates
  function clauses using the defaults and `Application.compile_env(:plug,
  :statuses, %{})`. Only compile-time names become atoms.

  The pinned upstream tests configure 418 as "Totally not a teapot" and
  add 998. Both `:im_a_teapot` and `:totally_not_a_teapot` map to 418.
  Reverse lookup prefers the custom phrase. The harness recompiles
  upstream Status in an isolated VM with those settings and checks the
  generated sender BEAM imports the generated status module. The local
  comparison also checks all three functions on 99 through 1000 with
  the default configuration.

* `string_or_false` exposes a `(String): String?` function and converts
  a null result to Elixir's `false`.

Supported inputs include `method`, `host`, `request_path`, `query_string`
(String), `port` (Int), and `halted` (Boolean). The read-only `scheme` input
converts an atom to a string. A plug can request a single
`body_params.KEY` string with an ASCII alphanumeric or underscore key.
The generated lookup uses Access after checking the connection and any
proven field guard. Missing, unfetched, non-binary and invalid UTF-8 values
bypass the call. Errors raised by the lookup propagate to the caller.
The compiler checks field names, argument order and types, and the update
result type before writing files.

## Remaining work

The [production roadmap](../../ROADMAP.md) tracks outstanding compiler
and integration work. The default profile still depends on Plug's connection struct,
several host adapters and specialized templates.
The namespaced native build needs source relinking for Cowboy. The
replacement build runs the original transport under the canonical names.
Keep signing and encryption in established host libraries.
