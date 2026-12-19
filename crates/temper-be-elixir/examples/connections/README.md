# Branches and connection values

This small example models a request path and an HTTP status. It has no Plug dependency.
Run these commands from this directory with Elixir installed. The first command
regenerates the library and requires the experimental Tempest CLI. The packaged
example already includes the generated files.

```sh
temper test -w . -b interp -b elixir -v
elixir temper.out/elixir/connections/test/main_test.exs
elixir compare.exs
```

The comparison compiles the handwritten reference and generated library in
the same Elixir VM under the same virtual filename. It compares complete module
binaries, including debug data. The reference deliberately uses the generated
module names and matching line layout. Elixir 1.18.3 on OTP 27 produces identical
bytes for both modules. Changing formatting, versions or build options can
change metadata even when runtime behavior agrees. These are example modules,
and the comparison makes no claim about the Plug library.
