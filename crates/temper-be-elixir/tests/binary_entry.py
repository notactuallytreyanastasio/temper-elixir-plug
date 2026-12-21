"""Exercise typed connected map lookups outside the Plug application."""

import os
import subprocess
import tempfile
from pathlib import Path


def check(root):
    directory = root / "_connected/Record"
    directory.mkdir(parents=True)
    (directory / "constructor.ex").write_text("&Function.identity/1\n")
    (root / "config.temper.md").write_text('    export let name = "records";\n')

    def build(binding, key="String", result="String?", mutable=False, error=None):
        field = "var " if mutable else ""
        (root / "main.temper").write_text(f"""@connected
export class Record<C>(private {field}data: C) {{
  public lookup(name: {key}): {result};
}}
""")
        (directory / "lookup.ex").write_text(binding + "\n")
        run = subprocess.run(
            [os.environ.get("TEMPER", "temper"), "build", "-w", str(root), "-b", "elixir"],
            capture_output=True, text=True, timeout=30,
        )
        if error:
            assert run.returncode and "Record/lookup.ex" in run.stderr and error in run.stderr, run
        else:
            assert run.returncode == 0, run

    binding = "Temper.Interop.binary_entry(:attributes)"
    for field in ["", "42", "a.b", "key) + unsafe(", "x" * 256]:
        build(f"Temper.Interop.binary_entry(:{field})", error="literal field name")
    error = "immutable (String): String? method"
    build(binding, key="Int", error=error)
    build(binding, result="String", error=error)
    build(binding, mutable=True, error=error)
    build(binding)
    module = root / "temper.out/elixir/records/lib/main.ex"
    subprocess.run(["elixir", "-r", str(module), "-e", '''
alias Temper.Records.Record
for fields <- [nil, [], %{}, %{id: "atom"}, %{"id" => ["a"]}, %{"id" => %{}}, %{"id" => 5}] do
  nil = Record.lookup(Record.new(%{attributes: fields}), "id")
end
record = Record.new(%{attributes: %{"id" => "", "name" => "café", "bytes" => <<255>>}})
"" = Record.lookup(record, "id")
"café" = Record.lookup(record, "name")
<<255>> = Record.lookup(record, "bytes")
nil = Record.lookup(record, "missing")
'''], check=True, timeout=30)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(tmp))
