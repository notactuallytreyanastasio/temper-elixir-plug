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
        params = f"name: {key}" if key else ""
        extra = "" if error else """
  public title(key: String): String?;
  public encoded(key: String): String?;
  public label(): String;
  public present(key: String): Boolean;
  public enabled(): Boolean;
  public size(): Int;
  public offset(): Int64;
  public ratio(): Float64;"""
        (root / "main.temper").write_text(f"""@connected
export class Record<C>(private {field}data: C) {{
  public lookup({params}): {result};
  {extra}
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
    field = "Temper.Interop.field(:label)"
    present = "Temper.Interop.has_key(:attributes)"
    build(field, result="String", error="immutable (): scalar")
    build(field, key=None, error="immutable (): scalar")
    build(field, key=None, result="String", mutable=True, error="immutable (): scalar")
    build(present, error="immutable (String): Boolean")
    build(present, key="Int", result="Boolean", error="immutable (String): Boolean")
    build(present, result="Boolean", mutable=True, error="immutable (String): Boolean")
    build("Temper.Interop.has_key(:a.b)", result="Boolean", error="literal field name")
    build("Temper.Interop.field(:x())", key=None, result="String", error="literal field name")
    title = "Temper.Interop.struct_entry(:attributes, [URI, Example.Link], :path)"
    build(title, result="String", error=error)
    build(title, key="Int", error=error)
    build(title, mutable=True, error=error)
    for bad in ["[], :path", "[bad], :path", "[URI, Other()], :path", "[URI], :a.b",
                "[URI], :path, &Base.url_encode64(&2)", "[URI], :path, &local(&1)",
                "[URI], :path, &Base.url_encode64(&1, padding: unknown)"]:
        build(f"Temper.Interop.struct_entry(:attributes, {bad})", error="struct module list")
    (directory / "title.ex").write_text(title + "\n")
    (directory / "encoded.ex").write_text(
        "Temper.Interop.struct_entry(:attributes, [URI, Example.Link], :path, "
        "&Base.url_encode64(&1, padding: false))\n"
    )
    for name in ("label", "enabled", "size", "offset", "ratio"):
        (directory / (name + ".ex")).write_text(f"Temper.Interop.field(:{name})\n")
    (directory / "present.ex").write_text(present + "\n")
    build(binding)
    module = root / "temper.out/elixir/records/lib/main.ex"
    subprocess.run(["elixir", "-r", str(module), "-e", '''
alias Temper.Records.Record
defmodule Example.Link do
  defstruct [:path]
end
defmodule Example.Other do
  defstruct [:path]
end
for module <- [URI, Example.Link] do
  link = struct!(module, path: <<255>>)
  row = Record.new(%{attributes: %{"target" => link, "plain" => Map.from_struct(link)}})
  <<255>> = Record.title(row, "target")
  "_w" = Record.encoded(row, "target")
  nil = Record.encoded(row, "missing")
  nil = Record.encoded(row, "plain")
end
for other <- [struct!(Example.Other, path: nil), nil, [], "link"] do
  row = Record.new(%{attributes: %{"target" => other}})
  nil = Record.encoded(row, "target")
end
values = Record.new(%{enabled: false, size: -1, offset: 5_000_000_000, ratio: 0.25})
false = Record.enabled(values)
-1 = Record.size(values)
5_000_000_000 = Record.offset(values)
0.25 = Record.ratio(values)
for value <- [nil, false, 0, "", [], %{}] do
  item = Record.new(%{label: "café", attributes: %{"id" => value, other: true}})
  "café" = Record.label(item)
  true = Record.present(item, "id")
  false = Record.present(item, "other")
end
try do
  Record.present(Record.new(%{attributes: nil}), "id")
  raise "expected a bad map"
rescue
  BadMapError -> :ok
end
try do
  Record.label(Record.new(%{}))
  raise "expected a missing field"
rescue
  KeyError -> :ok
end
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
