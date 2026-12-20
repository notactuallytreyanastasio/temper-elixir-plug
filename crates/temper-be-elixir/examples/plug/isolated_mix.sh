#!/bin/sh
# Build a fresh consumer with no upstream Plug application or BEAMs.
set -eu
fixture=$(cd "$(dirname "$0")" && pwd)
export TEMPER_MIDDLEWARE="$(cd "$1/temper.out/elixir/middleware" && pwd)"
export SOURCES="$(cd "$2" && pwd)"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
unset ERL_LIBS MIX_BUILD_PATH MIX_DEPS_PATH
export MIX_ENV=test HEX_OFFLINE=1
cd "$work"
mkdir test
cp "$fixture/isolated_cases.exs" test/isolated_test.exs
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

    middleware = {:temper_middleware, path: System.fetch_env!("TEMPER_MIDDLEWARE")}
    [app: :isolated, version: "0.1.0", deps: [middleware | deps]]
  end
end
MIX
mix deps.get
mix compile --warnings-as-errors
mix test --warnings-as-errors
