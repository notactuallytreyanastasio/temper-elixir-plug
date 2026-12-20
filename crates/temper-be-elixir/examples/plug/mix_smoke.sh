#!/bin/sh
# Compile the generated project as an ordinary path dependency. An optional
# directory of unpacked source trees lets CI run without registry access.
set -eu
export TEMPER_MIDDLEWARE="$(cd "$(dirname "$0")/temper.out/elixir/middleware" && pwd)"
test -f "$TEMPER_MIDDLEWARE/mix.exs"
if [ "$#" -eq 1 ]; then
    export PLUG_SOURCES="$(cd "$1" && pwd)"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir test
cat >mix.exs <<'MIX'
defmodule Consumer.MixProject do
  use Mix.Project

  def project do
    deps = [{:temper_middleware, path: System.fetch_env!("TEMPER_MIDDLEWARE")}]
    [app: :consumer, version: "0.1.0", deps: deps ++ sources(System.get_env("PLUG_SOURCES"))]
  end

  defp sources(nil), do: []

  defp sources(root) do
    for app <- [:plug, :mime, :plug_crypto, :telemetry] do
      {app, path: Path.join(root, Atom.to_string(app)), override: true}
    end
  end
end
MIX
echo 'ExUnit.start()' >test/test_helper.exs
cat >test/consumer_test.exs <<'TEST'
Code.require_file("test/main_test.exs", System.fetch_env!("TEMPER_MIDDLEWARE"))

defmodule ConsumerTest do
  use ExUnit.Case

  test "compiled dependency runs module and function plugs" do
    assert :application.get_application(Temper.Plug) == {:ok, :temper_middleware}
    input = Plug.Test.conn(:head, "/")
    steps = [{Temper.Plug.Head, []}, &Temper.Plug.Conn.halt/1]
    assert Temper.Plug.run(input, steps) === Plug.run(input, steps)
    assert Temper.Plug.run(input, steps).halted
  end
end
TEST
export MIX_ENV=test
mix deps.get
mix compile --warnings-as-errors
mix test --warnings-as-errors
