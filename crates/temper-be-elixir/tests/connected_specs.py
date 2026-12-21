"""Check the public typespecs that Elixir consumers see in compiled host wrappers."""

import os
import subprocess
import tempfile
from pathlib import Path


def check(root):
    (root / "config.temper.md").write_text('    export let name = "contracts";\n')
    (root / "main.temper").write_text("""@connected
export let upper(input: String): String;
@connected
export let count(): Int;
@connected
export let entries(items: List<Pair<String, Int?>>): List<Pair<String, Int?>>;
@connected
export let identity<T>(input: T): T;
@connected
export let unknown<T>(items: List<T>): Boolean;
@connected
export class Label(private value: String) {
  public text(enabled: Boolean): String?;
}
@connected
export class Counter(private var value: Int) {
  public read(): Int;
}
""")
    for name, expression in {
        "upper": "&String.upcase/1",
        "count": "fn -> 42 end",
        "entries": "&Function.identity/1",
        "identity": "&Function.identity/1",
        "unknown": "fn items -> items == [] end",
        "Label/constructor": "&Function.identity/1",
        "Label/text": "fn value, enabled -> if enabled, do: value end",
        "Counter/constructor": "&Function.identity/1",
        "Counter/read": "fn value -> {value, value} end",
    }.items():
        path = root / "_connected" / (name + ".ex")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(expression + "\n")

    subprocess.run([os.environ.get("TEMPER", "temper"), "build", "-w", str(root), "-b", "elixir"],
                   check=True, timeout=30)
    module = root / "temper.out/elixir/contracts/lib/main.ex"
    script = root / "check.exs"
    script.write_text("""
alias Temper.Contracts
alias Temper.Contracts.{Counter, Label}

specs =
  for {module, beam} <- Code.compile_file(hd(System.argv())), into: %{} do
    {:ok, entries} = Code.Typespec.fetch_specs(beam)
    signatures = Enum.map(entries, fn {{name, _}, [spec]} ->
      Code.Typespec.spec_to_quoted(name, spec) |> Macro.to_string()
    end)
    {module, Enum.sort(signatures)}
  end

[
  "count() :: integer()",
  "entries([{binary(), integer() | nil}]) :: [{binary(), integer() | nil}]",
  "upper(binary()) :: binary()"
] = Map.fetch!(specs, Contracts)
[
  "new(binary()) :: %Temper.Contracts.Label{value: term()}",
  "text(%Temper.Contracts.Label{value: term()}, boolean()) :: binary() | nil"
] = Map.fetch!(specs, Label)
[] = Map.fetch!(specs, Counter)

"CAFÉ" = Contracts.upper("café")
42 = Contracts.count()
[{"a", nil}, {"b", 3}] = Contracts.entries([{"a", nil}, {"b", 3}])
:ok = Contracts.identity(:ok)
true = Contracts.unknown([])
label = Label.new("visible")
"visible" = Label.text(label, true)
nil = Label.text(label, false)
{counter, state} = Counter.new(%{}, 42)
{42, ^state} = Counter.read(state, counter)
""")
    subprocess.run(["elixir", str(script), str(module)], check=True, timeout=30)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(tmp))
