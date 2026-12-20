#!/bin/sh
# Compare complete packages, without rewriting module names or source paths.
set -eu
fixture=$(cd "$(dirname "$0")" && pwd)
upstream=$(cd "$1" && pwd)
replacement=$(cd "$2/temper.out/elixir/middleware" && pwd)
deps=$(cd "$3" && pwd)
shift 3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/deps"
for app in mime plug_crypto telemetry; do
    test -d "$deps/$app/ebin"
    ln -s "$deps/$app" "$work/deps/$app"
done
export ERL_LIBS="$work/deps"
unset ERL_COMPILER_OPTIONS
elixir -e 'false = Code.ensure_loaded?(Plug); false = Code.ensure_loaded?(Temper.Middleware)'
for profile in full lean; do
    if [ "$profile" = full ]; then
        export ERL_COMPILER_OPTIONS=deterministic
    else
        export ERL_COMPILER_OPTIONS='[deterministic,no_line_info]'
    fi
    for run in first repeat; do
        out="$work/$profile/$run"
        mkdir -p "$out/reference" "$out/replacement"
        (
            cd "$upstream"
            erlc -o "$out/reference" src/plug_multipart.erl
            if [ "$profile" = lean ]; then set -- --no-docs --no-debug-info; else set --; fi
            # The pinned legacy adapter references the absent optional Cowboy package.
            elixirc "$@" -pa "$out/reference" -o "$out/reference" lib
        )
        (
            cd "$replacement"
            if [ "$profile" = lean ]; then set -- --no-docs --no-debug-info; else set --; fi
            elixirc "$@" --warnings-as-errors -o "$out/replacement" lib
        )
    done
done
unset ERL_COMPILER_OPTIONS
elixir "$fixture/package_beam.exs" "$work" "$@"
