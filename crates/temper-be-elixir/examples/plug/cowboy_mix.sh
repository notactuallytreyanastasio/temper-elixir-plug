#!/bin/sh
# Compile the unmodified Elixir dependency against the generated :plug.
set -eu
fixture=$(cd "$(dirname "$0")" && pwd)
export TEMPER_MIDDLEWARE="$(cd "$1/temper.out/elixir/middleware" && pwd)"
export SOURCES="$(cd "$2" && pwd)"
transport=$(cd "$3" && pwd)
unset TEMPER_NET_CLIENT
if [ "$#" -ge 4 ]; then
    export TEMPER_NET_CLIENT="$(cd "$4" && pwd)"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
unset MIX_BUILD_PATH MIX_BUILD_ROOT MIX_DEPS_PATH MIX_EXS
export MIX_ENV=prod HEX_OFFLINE=1 ERL_LIBS="$work/erlang"
# Expose only the two low-level Erlang libraries needed by Cowboy.
for app in cowlib ranch; do
    mkdir -p "erlang/$app"
    cp -R "$transport/$app/ebin" "erlang/$app/"
done
for app in cowboy cowboy_telemetry; do
    mkdir "$app"
    cp -R "$transport/$app/ebin" "$app/"
done
mkdir plug_cowboy lib
if [ -n "${TEMPER_NET_CLIENT:-}" ]; then
    # Select canonical Plug modules in the connected sources before compilation.
    cp -R "$fixture/order_client" orders
    echo '    export let name = "orders";' >orders/config.temper.md
    for source in orders/http/_connected/*.ex orders/http/_connected/Connection/*.ex; do
        sed -e 's/Plug.Upload, Temper.Plug.Upload/Plug.Upload/g' \
            -e 's/Temper\.Plug\./Plug./g' "$source" >"$source.tmp"
        mv "$source.tmp" "$source"
    done
    "${TEMPER:-temper}" build -w "$work/orders" -b elixir
    cp orders/temper.out/elixir/orders/lib/main.ex lib/orders.ex
fi
cp "$fixture/cowboy_router.ex" "$fixture/cowboy_stream.ex" "$fixture/catalog.ex" "$fixture/cart.ex" lib/
cp -R "$transport/plug_cowboy/mix.exs" "$transport/plug_cowboy/lib" plug_cowboy/
elixir -e 'false = Code.ensure_loaded?(Plug); false = Code.ensure_loaded?(Plug.Cowboy)'
cat >mix.exs <<'MIX'
defmodule Transport.MixProject do
  use Mix.Project

  def project do
    sources = System.fetch_env!("SOURCES")
    middleware = System.fetch_env!("TEMPER_MIDDLEWARE")

    apps =
      for app <- [:mime, :plug_crypto, :telemetry] do
        {app, path: Path.join(sources, Atom.to_string(app)), override: true}
      end

    # Mix links the pinned Erlang builds into the consumer after the check.
    erlang =
      for app <- [:cowboy, :cowboy_telemetry] do
        {app, path: Atom.to_string(app), compile: "test -f ebin/#{app}.app", override: true}
      end

    deps = [{:plug_cowboy, path: "plug_cowboy"}, {:plug, path: middleware, override: true}]
    client =
      case System.get_env("TEMPER_NET_CLIENT") do
        nil -> []
        path -> [{:temper_client, path: path}]
      end

    [app: :transport, version: "0.1.0", deps: deps ++ apps ++ erlang ++ client]
  end
end
MIX
mix deps.get
mix deps.tree
mix compile --warnings-as-errors
export PLUG_TMPDIR="$work/uploads"
mkdir "$PLUG_TMPDIR"
export COWBOY_TRANSPORT="$work/_build/prod/lib"
if [ -n "${TEMPER_NET_CLIENT:-}" ]; then
    mix run --no-compile "$fixture/net_client.exs"
fi
mix run --no-compile "$fixture/cowboy_mix.exs" replacement
