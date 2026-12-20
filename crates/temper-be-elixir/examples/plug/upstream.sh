#!/bin/sh
# Build the example first with temper test -w . -b interp -b elixir.
set -eu
cd "$(dirname "$0")"
if [ "$#" -eq 0 ]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    curl --fail --location --silent --show-error \
        https://codeload.github.com/elixir-plug/plug/tar.gz/refs/tags/v1.18.1 \
        -o "$work/plug.tar.gz"
    (cd "$work" && echo '59b69cd2708895b5dbe8f807f717a1b1d8f44ec316d547bd2d9755f334ad9e5f  plug.tar.gz' | sha256sum -c -)
    tar -xzf "$work/plug.tar.gz" -C "$work"
    source_dir="$work/plug-1.18.1"
else
    source_dir="$1"
fi
for variant in reference generated; do
    elixir upstream.exs "$source_dir" "$variant"
done
