#!/bin/sh
# Build a fresh consumer with no upstream Plug application or BEAMs.
set -eu
fixture=$(cd "$(dirname "$0")" && pwd)
export TEMPER_MIDDLEWARE="$(cd "$1/temper.out/elixir/middleware" && pwd)"
export SOURCES="$(cd "$2" && pwd)"
if [ "$#" -ge 3 ]; then
    upstream=$(cd "$4" && pwd)
    export COWBOY_TRANSPORT="$(cd "$3" && pwd)"
else
    unset COWBOY_TRANSPORT
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
unset ERL_LIBS MIX_BUILD_PATH MIX_DEPS_PATH
export MIX_ENV=test HEX_OFFLINE=1
cd "$work"
mkdir test
if [ -n "${COWBOY_TRANSPORT:-}" ]; then
    mkdir config
    cat >config/config.exs <<'CONFIG'
import Config
config :plug, statuses: %{418 => "Totally not a teapot", 998 => "Not An RFC Status Code"}
CONFIG
else
    cp "$fixture/isolated_cases.exs" test/isolated_test.exs
fi
echo 'ExUnit.start()' > test/test_helper.exs
cat >mix.exs <<'MIX'
defmodule Isolated.MixProject do
  use Mix.Project

  def project do
    sources = System.fetch_env!("SOURCES")

    deps =
      for app <- [:mime, :plug_crypto, :telemetry] do
        {app, path: Path.join(sources, Atom.to_string(app)), override: true}
      end

    app = if System.get_env("COWBOY_TRANSPORT"), do: :plug, else: :temper_middleware
    middleware = {app, path: System.fetch_env!("TEMPER_MIDDLEWARE")}
    [app: :isolated, version: "0.1.0", deps: [middleware | deps]]
  end
end
MIX
mix deps.get
mix compile --warnings-as-errors
if [ -n "${COWBOY_TRANSPORT:-}" ]; then
    reference=${PLUG_REFERENCE_EBIN:-"$SOURCES/build/lib/plug/ebin"}
    elixir "$fixture/replacement_exports.exs" "$reference" "$work/_build/test/lib/plug/ebin"
    # Only the generated application and the previously compiled transport.
    ERL_LIBS="$work/_build/test/lib:$COWBOY_TRANSPORT" elixir "$fixture/cowboy_http.exs" replacement
    ERL_LIBS="$work/_build/test/lib" elixir "$fixture/upstream.exs" "$upstream" replacement "$work/upstream"
else
    mix test --warnings-as-errors
fi
