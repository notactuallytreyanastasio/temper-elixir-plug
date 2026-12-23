#!/bin/sh
# Run after building the example. With a cache directory, use only the
# supplied Hex tarballs and the pinned upstream source archive.
set -eu
cache=
if [ "$#" -eq 1 ]; then
    cache=$(cd "$1" && pwd)
fi
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
expect_rejection() {
    if "${TEMPER:-temper}" build -w "$work/bad-consumer" -b elixir >"$work/rejection" 2>&1; then
        echo "Expected the compiler to reject $1" >&2
        exit 1
    fi
    grep -F "$2" "$work/rejection" || {
        cat "$work/rejection" >&2
        exit 1
    }
}
# A discard sink must see the read reply, including the advanced connection.
# A state-only callback still type-checks in Temper but cannot consume a reply.
mkdir "$work/bad-consumer"
cp -R src "$work/bad-consumer/"
mv "$work/bad-consumer/src/multipart.test.temper" "$work/"
sed -e 's/discard: fn (C): S/discard: fn (S): S/' \
    -e 's/discard(chunk)/discard(current)/' src/multipart.temper \
    > "$work/bad-consumer/src/multipart.temper"
expect_rejection 'a state-only discard callback' 'expected multipart consumer with opaque state and chunk'
# Reject an otherwise well-typed payload reader whose result ignores V.
cp src/multipart.temper "$work/bad-consumer/src/"
sed 's/"values": "readCookieValues"/"values": "wrongCookieValues"/' src/elixir.bindings.json \
    > "$work/bad-consumer/src/elixir.bindings.json"
cat > "$work/bad-consumer/src/wrong.temper" <<'EOF'
export let wrongCookieValues<V, R>(
  cookies: Map<String, V>, names: List<String>, lookup: fn (String): String?,
  read: fn (String, String): R, accepted: fn (R): Boolean, payload: fn (R): String,
): Map<String, V> { cookies }
EOF
expect_rejection 'a string-only cookie payload callback' 'expected a cookie fold'
# An identical callback signature cannot justify skipping or reordering errors.
sed '/"configure":.*"sslCiphers"/s/"steps": "runSteps"/"steps": "uncheckedFiles"/' src/elixir.bindings.json \
    > "$work/bad-consumer/src/elixir.bindings.json"
cat > "$work/bad-consumer/src/wrong.temper" <<'EOF'
export let uncheckedFiles<T, S>(
  initial: T, steps: List<S>, halted: fn (T): Boolean, invoke: fn (T, S): T,
): T {
  var current = initial;
  for (let step of steps) { current = invoke(current, step); }
  current
}
EOF
expect_rejection 'a credential loop that ignores errors' 'expected ordered SSL steps with early termination'
# Exercise standalone bindings before adding Plug to the code path.
mkdir -p "$work/scanner/src"
cp src/csrf.temper src/multipart_content.temper src/multipart_builder.temper src/multipart_body.temper src/multipart_headers.temper "$work/scanner/src/"
echo '    export let name = "scanner";' > "$work/scanner/src/config.temper.md"
cat > "$work/scanner/src/elixir.bindings.json" <<'JSON'
[
  {"kind":"csrf_state","module":"Temper.State","function":"csrfState","session_key":"csrfSessionKey","session_size":"csrfSessionSize"},
  {"kind":"multipart_content","module":"Temper.Scan","function":"multipartContent","parameter":"multipartParameter","form":"multipartForm"},
  {"kind":"multipart_builder","module":"Temper.Scan","function":"multipartFrame","boundary":"multipartBoundary"},
  {"kind":"multipart_body","module":"Temper.Scan","function":"multipartBody"},
  {"kind":"multipart_headers","module":"Temper.Scan","function":"multipartHeaders"}
]
JSON
"${TEMPER:-temper}" build -w "$work/scanner" -b elixir
(
    unset ERL_LIBS
    cd "$work/scanner/temper.out/elixir/scanner"
    elixir -r lib/main.ex -r lib/bindings.ex -e '
      false = Code.ensure_loaded?(Plug.CSRFProtection)
      {"_csrf_token", :exception, []} = Temper.State.init([])
      :ok = Temper.State.load_state("fixture", nil)
      <<_::192>> = state = Temper.State.dump_state()
      ^state = Temper.State.dump_state_from_session(state)
      ^state = Temper.State.dump_state()
      nil = Temper.State.delete_csrf_token()
      IO.puts("Standalone CSRF state passed")
      false = Code.ensure_loaded?(:plug_multipart)
      boundary = Temper.Scan.boundary()
      wire = IO.iodata_to_binary([
        Temper.Scan.first_part(boundary, [{"Content-Disposition", "form-data;\r\n name=x"}, {"Content-Type", "Text/Plain"}]),
        "bytes", Temper.Scan.close(boundary), "tail"
      ])
      {:ok, [{"content-type", type} | _] = headers, body} = Temper.Scan.parse_headers(wire, boundary)
      {:data, "x"} = Temper.Scan.form_data(headers)
      {"text", "plain", []} = Temper.Scan.parse_content_type(type)
      "8bit" = Temper.Scan.parse_content_transfer_encoding("8BIT")
      {:done, "bytes", rest} = Temper.Scan.parse_body(body, boundary)
      {:done, "tail"} = Temper.Scan.parse_headers(rest, boundary)
      IO.puts("Standalone multipart round trip passed")
    '
)
fetch() {
    if [ -n "$cache" ]; then
        cp "$cache/$1" "$work/$1"
    else
        curl --retry 3 --fail --location --silent --show-error "$2" -o "$work/$1"
    fi
    (cd "$work" && echo "$3  $1" | sha256sum -c -)
}
package() {
    archive="$1-$2.tar"
    fetch "$archive" "https://repo.hex.pm/tarballs/$archive" "$3"
    mkdir "$work/$1"
    tar -xOf "$work/$archive" contents.tar.gz >"$work/$1.tar.gz"
    tar -xzf "$work/$1.tar.gz" -C "$work/$1"
}
package plug 1.18.1 57a57db70df2b422b564437d2d33cf8d33cd16339c1edb190cd11b1a3a546cc2
package mime 2.0.6 c9945363a6b26d747389aac3643f8e0e09d30499a138ad64fe8fd1d13d9b153e
package plug_crypto 2.1.1 6470bce6ffe41c8bd497612ffde1a7e4af67f36a15eea5f921af71cf3e11247c
package telemetry 1.3.0 7015fc8919dbe63764f4b4b87a95b7c0996bd539e0d499be6ec9d7f3875b79e6
fetch rebar3-3.22.0 https://builds.hex.pm/installs/1.15.0-rc.0/rebar3-3.22.0 \
    28a7bfeae84aa262ce332021c3d7a9dde8fb6a936801e01edf65ec91cd455e80
python3 hex_registry.py "$work"
fetch plug-1.18.1.tar.gz https://codeload.github.com/elixir-plug/plug/tar.gz/refs/tags/v1.18.1 \
    59b69cd2708895b5dbe8f807f717a1b1d8f44ec316d547bd2d9755f334ad9e5f
tar -xzf "$work/plug-1.18.1.tar.gz" -C "$work"
HEX_OFFLINE=1 MIX_BUILD_PATH="$work/build" ./mix_smoke.sh "$work"
ERL_LIBS="$work/build/lib" elixir api_coverage.exs
ERL_LIBS="$work/build/lib" elixir callback_contracts.exs host
# Compare the native consumer with the upstream order responses from the host VM.
export ORDER_WIRE_TRACES="$work/order-traces"
mkdir "$ORDER_WIRE_TRACES"
# Isolate the optional transport from all missing-package and upstream checks.
(
    fixture=$PWD
    host_lib="$work/build/lib"
    work="$work/transport"
    mkdir "$work"
    package plug_cowboy 2.7.4 9b85632bd7012615bae0a5d70084deb1b25d2bcbb32cab82d1e9a1e023168aa3
    package cowboy 2.12.0 8a7abe6d183372ceb21caa2709bec928ab2b72e18a3911aa1771639bef82651e
    package cowboy_telemetry 0.4.0 7d98bac1ee4565d31b62d59f8823dfd8356a169e7fcbb83831b8a5397404c9de
    package cowlib 2.13.0 e1e1284dc3fc030a64b1ad0d8382ae7e99da46c3246b815318a4b848873800a4
    package ranch 1.8.0 49fbcfd3682fab1f5d109351b61257676da1a2fdbe295904176d5e521a2ddfe5
    cd "$work"
    export ERL_LIBS="$work:$host_lib"
    mkdir -p cowboy_telemetry/ebin plug_cowboy/ebin
    cp cowboy_telemetry/src/cowboy_telemetry.app.src cowboy_telemetry/ebin/cowboy_telemetry.app
    # Make behaviour declarations available to implementations compiled earlier alphabetically.
    erlc -I ranch/include -o ranch/ebin ranch/src/ranch_transport.erl
    erlc -I cowboy/include -o cowboy/ebin cowboy/src/cowboy_stream.erl \
        cowboy/src/cowboy_middleware.erl cowboy/src/cowboy_sub_protocol.erl
    for app in cowlib ranch cowboy cowboy_telemetry; do
        erlc -I "$app/include" -pa "$app/ebin" -o "$app/ebin" "$app"/src/*.erl
    done
    elixirc -o plug_cowboy/ebin plug_cowboy/lib/plug/cowboy.ex plug_cowboy/lib/plug/cowboy/*.ex
    # Build the Temper client independently of the Plug server.
    mkdir -p client/src
    cp "$fixture/net_client.temper" client/src/
    echo '    export let name = "client";' > client/src/config.temper.md
    "${TEMPER:-temper}" build -w "$work/client" -b elixir
    (
        cd client/temper.out/elixir/client
        HEX_OFFLINE=1 mix compile --warnings-as-errors
        elixir -r lib/main.ex "$fixture/net_client.exs"
    )
    elixir "$fixture/cowboy_http.exs"
    elixir "$fixture/cowboy_http.exs" reference
)
# The token extension needs plug_crypto but must also work without Plug.
mkdir -p "$work/token/src"
cp src/csrf.temper "$work/token/src/"
echo '    export let name = "token";' > "$work/token/src/config.temper.md"
cat > "$work/token/src/elixir.bindings.json" <<'JSON'
[
  {"kind":"csrf_state","module":"Temper.State","function":"csrfState",
   "session_key":"csrfSessionKey","session_size":"csrfSessionSize","token":"csrfToken"}
]
JSON
"${TEMPER:-temper}" build -w "$work/token" -b elixir
(
    unset ERL_LIBS
    cd "$work/token/temper.out/elixir/token"
    elixir -pa "$work/build/lib/plug_crypto/ebin" -r lib/main.ex -r lib/bindings.ex -e '
      false = Code.ensure_loaded?(Plug.CSRFProtection)
      :ok = Temper.State.load_state("fixture", nil)
      token = Temper.State.get_csrf_token()
      true = Temper.State.valid_state_and_csrf_token?(Temper.State.dump_state(), token)
      ^token = Temper.State.get_csrf_token_for("/relative")
      signed = Temper.State.get_csrf_token_for("//one.example")
      ^signed = Temper.State.get_csrf_token_for(%URI{host: "one.example"})
      key = Plug.Crypto.KeyGenerator.generate("fixture", Temper.State.dump_state())
      {:ok, <<_::binary-size(24), "one.example">>} = Plug.Crypto.MessageVerifier.verify(signed, key)
      ^token = Temper.State.delete_csrf_token()
      IO.puts("Standalone CSRF token round trip passed")
    '
)
# Only expose dependencies so the reference VM cannot load generated code.
mkdir "$work/deps"
for app in plug mime plug_crypto telemetry; do
    ln -s "$work/build/lib/$app" "$work/deps/$app"
done
export ERL_LIBS="$work/deps"
# Exercise the standalone callback binding outside the shipped connection API.
mkdir -p "$work/runner/src"
cp src/callbacks.temper "$work/runner/src/"
echo '    export let name = "runner";' > "$work/runner/src/config.temper.md"
cat > "$work/runner/src/elixir.bindings.json" <<'JSON'
[
  {"kind":"run_before_send","module":"Temper.CallbackProbe","function":"runCallbacks","states":"isPrepared"}
]
JSON
"${TEMPER:-temper}" build -w "$work/runner" -b elixir
runner="$work/runner/temper.out/elixir/runner/lib"
elixir -r "$runner/main.ex" -r "$runner/bindings.ex" callback_runner.exs
elixir mime_config.exs "$work/plug/lib/plug/mime.ex" temper.out/elixir/middleware/lib
# These profiles share module names. Each consumer must load just one build.
elixir native_parser_profile.exs "$work/native"
"${TEMPER:-temper}" build -w "$work/native" -b elixir
elixir parser_errors.exs host temper.out/elixir/middleware/lib
elixir parser_errors.exs native "$work/native/temper.out/elixir/middleware/lib"
elixir native_parser_profile.exs "$work/connection" connection
"${TEMPER:-temper}" build -w "$work/connection" -b elixir
# A consumer without the optional Plug package must compile and start.
./isolated_mix.sh "$work/connection" "$work"
# Reuse Cowboy BEAMs compiled against upstream Plug, without a source rewrite.
elixir native_parser_profile.exs "$work/replacement" replacement
"${TEMPER:-temper}" build -w "$work/replacement" -b elixir
./isolated_mix.sh "$work/replacement" "$work" "$work/transport" "$work/plug-1.18.1"
./cowboy_mix.sh "$work/replacement" "$work" "$work/transport" "$work/transport/client/temper.out/elixir/client"
# Keep host dependencies out of the native Mix build and its export report.
(
    unset ERL_LIBS
    HEX_OFFLINE=1 MIX_BUILD_PATH="$work/native-build" ./mix_smoke.sh --connection "$work/connection" "$work"
    export ERL_LIBS="$work/native-build/lib"
    elixir api_coverage.exs --connection
    elixir callback_contracts.exs native
    # Expose only the Erlang transport libraries, excluding host Plug.Cowboy.
    mkdir "$work/native-transport"
    for app in cowlib ranch cowboy cowboy_telemetry; do
        ln -s "$work/transport/$app" "$work/native-transport/$app"
    done
    ERL_LIBS="$work/native-transport:$ERL_LIBS" elixir cowboy_native.exs "$work/transport/plug_cowboy"
    elixir upstream.exs "$work/plug-1.18.1" connection "$work/native-upstream"
)
elixir parser_errors.exs native "$work/connection/temper.out/elixir/middleware/lib"
elixir native_connection.exs "$work/connection/temper.out/elixir/middleware/lib"
elixir -e 'Application.put_env(:plug, :validate_header_keys_during_test, true); Code.require_file("compare.exs")'
./upstream.sh "$work/plug-1.18.1"
ERL_COMPILER_OPTIONS=deterministic elixir compare_upstream_beam.exs "$work/plug-1.18.1"
ERL_COMPILER_OPTIONS='[deterministic,no_line_info]' elixir compare_upstream_beam.exs "$work/plug-1.18.1"
./compare_package.sh "$work/plug" "$work/replacement" "$work/build/lib"
