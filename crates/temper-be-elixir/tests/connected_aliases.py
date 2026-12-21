"""Compile the same connected source against two explicitly selected modules."""

import json
import os
import subprocess
import tempfile
from pathlib import Path


def check(root):
    connected = root / "_connected"
    connected.mkdir()
    config = connected / "elixir.aliases.json"
    (root / "main.temper").write_text("""@connected
export let direct(input: String): String;
@connected
export class Label(private input: String) {
  public render(): String;
}
""")
    (connected / "direct.ex").write_text("&Host.Text.label/1")
    (connected / "Label").mkdir()
    (connected / "Label/constructor.ex").write_text("&Function.identity/1")
    (connected / "Label/render.ex").write_text(
        'fn text -> "Host.Text.label " <> Host.Text.label(text) end'
    )

    def build(name, aliases, reject=False):
        (root / "config.temper.md").write_text(f'    export let name = "{name}";\n')
        config.write_text(json.dumps(aliases))
        run = subprocess.run(
            [os.environ.get("TEMPER", "temper"), "build", "-w", str(root), "-b", "elixir"],
            capture_output=True, text=True, timeout=30,
        )
        if reject:
            assert run.returncode and "_connected/elixir.aliases.json" in run.stderr, run
            return
        assert run.returncode == 0, run
        return (root / f"temper.out/elixir/{name}/lib/main.ex").read_text()

    for aliases in [{"Bad.Key": "A"}, {"Elixir": "A"}, {"Host": "A; bad()"},
                    {"Host": "Elixir.A"}, {"Host": 0}]:
        build("invalid", aliases, reject=True)
    first = build("one", {"Host": "First"})
    second = build("two", {"Host": "Second.Nested"})
    script = root / "run.exs"
    script.write_text("""
defmodule First.Text do
  def label(text), do: "first " <> text
end
defmodule Second.Nested.Text do
  def label(text), do: "second " <> text
end
""" + first + "\n" + second + """
"first x" = Temper.One.direct("x")
"second x" = Temper.Two.direct("x")
"Host.Text.label first x" = Temper.One.Label.render(Temper.One.Label.new("x"))
"Host.Text.label second x" = Temper.Two.Label.render(Temper.Two.Label.new("x"))
""")
    subprocess.run(["elixir", str(script)], check=True, timeout=30)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(tmp))
