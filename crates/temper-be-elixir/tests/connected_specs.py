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
export let check(input: String, size: Int, cb: fn(String, Int): Boolean): Boolean;
@connected
export let supply(cb: fn(): String): String;
@connected
export let update<T>(input: T, cb: fn(T): T): T;
@connected
export let unsupported<T>(cb: fn(T): Boolean): Boolean;
@connected
export let count(): Int;
@connected
export let entries(items: List<Pair<String, Int?>>): List<Pair<String, Int?>>;
@connected
export let identity<T>(input: T): T;
@connected
export let append<C>(data: C, text: String): C;
@connected
export let choose<T>(left: T, right: T, first: Boolean): T;
@connected
export let handoff<C, W>(conn: C, worker: W, cb: fn(C, W): Boolean): Boolean;
@connected
export let history<C>(conn: C, items: List<Pair<String, C?>>): List<Pair<String, C?>>;
@connected
export let unknown<T>(items: List<T>): Boolean;
@connected
export class Box<T>(private value: T) {
  public mapValue(cb: fn(T): T): T;
  public history(): List<Pair<String, T?>>;
  public testValue(cb: fn(T): Boolean): Boolean;
}
@connected
export class Mutable<T>(private var value: T) {
  public read(): T;
}
@connected
export class Label(private value: String) {
  public text(enabled: Boolean): String?;
}
@connected
export class Counter(private var value: Int) {
  public read(): Int;
}
export let relay<W, C>(worker: W, input: C, cb: fn(C, W): Boolean): Boolean {
  handoff<C, W>(input, worker, cb)
}
export let partial<C, U>(input: C, other: U): Pair<C, U> { new Pair<C, U>(append<C>(input, "ok"), other) }
export let conflicting<T>(first: T, second: T, cb: fn(T, T): Boolean): Boolean {
  handoff<T, T>(first, second, cb)
}
let inspectBox<T>(v: T): List<Pair<String, T?>> { new Box<T>(v).history() }
export let inspectWrapped<T>(v: T): List<Pair<String, T?>> { inspectBox<T>(v) }
export let throughConflict<T>(first: T, second: T, cb: fn(T, T): Boolean): Boolean {
  conflicting<T>(first, second, cb)
}
export let recursive<T>(input: T, n: Int): T {
  if (n <= 0) { append<T>(input, "ok") } else { recursive<T>(input, n - 1) }
}
export let unbound<T>(input: T, n: Int): T {
  if (n <= 0) { input } else { unbound<T>(input, n - 1) }
}
""")
    for name, expression in {
        "upper": "&String.upcase/1",
        "check": "fn text, size, cb -> cb.(text, size) end",
        "supply": "fn cb -> cb.() end",
        "update": "fn value, cb -> cb.(value) end",
        "unsupported": "fn _cb -> false end",
        "count": "fn -> 42 end",
        "entries": "&Function.identity/1",
        "identity": "&Function.identity/1",
        "append": "fn data, text -> %{data | text: data.text <> text} end",
        "choose": "fn left, right, first -> if first, do: left, else: right end",
        "handoff": "fn conn, worker, cb -> cb.(conn, worker) end",
        "history": "fn _conn, items -> items end",
        "unknown": "fn items -> items == [] end",
        "Box/constructor": "fn data -> data end",
        "Box/mapValue": "fn value, cb -> cb.(value) end",
        "Box/history": 'fn value -> [{"old", nil}, {"new", value}] end',
        "Box/testValue": "fn value, cb -> cb.(value) end",
        "Mutable/constructor": "&Elixir.Function.identity/1",
        "Mutable/read": "fn value -> {value, value} end",
        "Label/constructor": "&Function.identity/1",
        "Label/text": "fn value, enabled -> if enabled, do: value end",
        "Counter/constructor": "&Function.identity/1",
        "Counter/read": "fn value -> {value, value} end",
    }.items():
        path = root / "_connected" / (name + ".ex")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(expression + "\n")

    command = [os.environ.get("TEMPER", "temper"), "build", "-w", str(root), "-b", "elixir"]
    for name, binding in [
        ("handoff", '{"C":"Example.Data"}'),
        ("handoff", '{"C":"Example.Data","X":"pid()"}'),
        ("handoff", '{"C":"Example.Data","W":"pid() | nil"}'),
        ("handoff", '{"C":"Example.Data","W":"Elixir.Hidden"}'),
        ("Label", '{"C":"Example"}'),
        ("Mutable", '{"T":"Example"}'),
        ("Box", '{"T":"Example"}'),
        ("Box", '{"X":"Example"}'),
        ("upper", '{"C":"Example"}'),
        ("unknown", '{"T":"Example"}'),
        ("append", '{"T":"Example"}'),
        ("append", '{"C":"Example","D":"Other"}'),
        ("append", '{"C":"Example.t()"}'),
    ]:
        path = root / "_connected" / f"{name}.types.json"
        path.write_text(binding)
        run = subprocess.run(command, capture_output=True, text=True, timeout=30)
        assert run.returncode and path.name in run.stderr, run
        path.unlink()
        if name == "Box":
            (root / "_connected/Box/constructor.ex").write_text("&Elixir.Function.identity/1\n")
    (root / "_connected/Box.types.json").write_text('{"T":"Example.Data"}')
    (root / "_connected/handoff.types.json").write_text('{"W":"pid()","C":"Example.Data"}')
    (root / "_connected/history.types.json").write_text('{"C":"Example.Data"}')
    (root / "_connected/append.types.json").write_text('{"C":"Example.Data"}')
    subprocess.run(command, check=True, timeout=30)
    module = root / "temper.out/elixir/contracts/lib/main.ex"
    script = root / "check.exs"
    script.write_text("""
defmodule Example.Data do
  defstruct text: ""
  @type t :: %__MODULE__{text: binary()}
end

alias Temper.Contracts
alias Temper.Contracts.{Box, Counter, Label}

specs =
  for {module, beam} <- Code.compile_file(hd(System.argv())), into: %{} do
    {:ok, entries} = Code.Typespec.fetch_specs(beam)
    signatures = Enum.map(entries, fn {{name, _}, [spec]} ->
      Code.Typespec.spec_to_quoted(name, spec)
      |> Code.quoted_to_algebra()
      |> Inspect.Algebra.format(:infinity)
      |> IO.iodata_to_binary()
    end)
    {module, Enum.sort(signatures)}
  end

[
  "append(Example.Data.t(), binary()) :: Example.Data.t()",
  "check(binary(), integer(), (binary(), integer() -> boolean())) :: boolean()",
  "choose(t, t, boolean()) :: t when t: var",
  "count() :: integer()",
  "entries([{binary(), integer() | nil}]) :: [{binary(), integer() | nil}]",
  "handoff(Example.Data.t(), pid(), (Example.Data.t(), pid() -> boolean())) :: boolean()",
  "history(Example.Data.t(), [{binary(), Example.Data.t() | nil}]) :: [{binary(), Example.Data.t() | nil}]",
  "identity(t) :: t when t: var",
  "inspect_wrapped(Example.Data.t()) :: [{binary(), Example.Data.t() | nil}]",
  "recursive(Example.Data.t(), integer()) :: Example.Data.t()",
  "relay(pid(), Example.Data.t(), (Example.Data.t(), pid() -> boolean())) :: boolean()",
  "supply((-> binary())) :: binary()",
  "update(t, (t -> t)) :: t when t: var",
  "upper(binary()) :: binary()"
] = Map.fetch!(specs, Contracts)
[
  "new(binary()) :: %Temper.Contracts.Label{value: term()}",
  "text(%Temper.Contracts.Label{value: term()}, boolean()) :: binary() | nil"
] = Map.fetch!(specs, Label)
[] = Map.fetch!(specs, Counter)
[
  "history(t()) :: [{binary(), Example.Data.t() | nil}]",
  "map_value(t(), (Example.Data.t() -> Example.Data.t())) :: Example.Data.t()",
  "new(Example.Data.t()) :: t()",
  "test_value(t(), (Example.Data.t() -> boolean())) :: boolean()"
] = Map.fetch!(specs, Box)

"CAFÉ" = Contracts.upper("café")
true = Contracts.check("π", 2, fn text, n -> byte_size(text) == n end)
"reply" = Contracts.supply(fn -> "reply" end)
%{ok: true} = Contracts.update(%{}, &Map.put(&1, :ok, true))
42 = Contracts.count()
[{"a", nil}, {"b", 3}] = Contracts.entries([{"a", nil}, {"b", 3}])
data = struct!(Example.Data)
%{text: "ok"} = Contracts.append(data, "ok")
true = Contracts.handoff(data, self(), fn item, worker -> item === data and worker == self() end)
true = Contracts.relay(self(), data, fn item, worker -> item === data and worker == self() end)
items = [{"old", nil}, {"new", data}]
^items = Contracts.history(data, items)
^items = Contracts.inspect_wrapped(data)
%{text: "ok"} = Contracts.recursive(data, 3)
:ok = Contracts.unbound(:ok, 3)
box = Box.new(data)
^items = Box.history(box)
%{text: "mapped"} = Box.map_value(box, &Contracts.append(&1, "mapped"))
true = Box.test_value(box, &(&1.text == ""))
%{text: ""} = data
:second = Contracts.choose(:first, :second, false)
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
