#!/bin/sh
# Run from the repository root. Keep dependency resolution on the caller's
# network settings. Only the offline local fixtures need direct loopback.
set -eu
cargo test --locked -p temper-be-elixir --no-run
# The interpreter uses ureq 3.1.2, which ignores NO_PROXY.
unset HTTP_PROXY HTTPS_PROXY ALL_PROXY http_proxy https_proxy all_proxy
export TEMPER_REQUIRE_CHECKERS=1 TEMPER_ELIXIR_NET=1 TEMPER_ELIXIR_MIX=1
export HEX_OFFLINE=1
exec cargo test --locked --offline -p temper-be-elixir -- --nocapture --test-threads=1 "$@"
