"""Render the example source and compiler output together for GitHub."""
from html import escape
from pathlib import Path
from textwrap import dedent

root = Path(__file__).resolve().parent
source = (root / "src/loops.temper").read_text()
output = (root / "temper.out/elixir/effects/lib/main.ex").read_text()


def function(text, start, end):
    begin = text.index(start)
    finish = text.index(end, begin) + len(end)
    return dedent(text[begin:finish])


def comparison(name, title, note):
    left = function(source, f"export let {name}(", "\n}")
    right = function(output, f"  def {name}(", "\n  end")
    return f"""## {title}

{note}

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>{escape(left, quote=False)}</code></pre></td>
<td valign="top"><pre><code>{escape(right, quote=False)}</code></pre></td>
</tr>
</table>
"""


intro = """# Loop predicates and labelled jumps

These tables pair [runnable Temper](src/loops.temper) with complete functions
from the generated Elixir library. Only the outer module indentation changes.
The compiler emits shared helpers such as `temper_wrap/2` elsewhere in the module.

* [A failed predicate](#a-failed-predicate)
* [A short-circuited predicate](#a-short-circuited-predicate)
* [Postfix in the predicate](#postfix-in-the-predicate)
* [Labelled jumps](#labelled-jumps)
* [Leaving the recovery boundary](#leaving-the-recovery-boundary)

To reproduce the comparisons from this directory with the local Tempest
binary on your path, run

```sh
TEMPER_STRICT_WARNINGS=1 temper test -w . -b interp -b elixir
python3 compare.py
```
"""

sections = [
    intro,
    comparison("probe", "A failed predicate",
               "With `stop = 3`, the third test increments `tests` and then divides by zero. "
               "Two iterations completed, so the result is `320`. With `stop = 6`, "
               "the first test returns false normally and the result is `101`."),
    comparison("gated", "A short-circuited predicate",
               "The right side updates the index and appends it to the log before division. "
               "A failure keeps those changes and the last successful quotient. "
               "When the left side is false, the right side does no work."),
    comparison("counted", "Postfix in the predicate",
               "The comparison uses the old index. A normal exit performs four tests "
               "for three iterations. A failure on the second iteration leaves the "
               "index at two and skips the next test."),
    comparison("jump", "Labelled jumps",
               "Depth 0 identifies the outer loop and depth 1 the inner loop. "
               "Each jump carries the bindings of its target. "
               "`jump(2)` returns `331`, `jump(0)` returns `330` and `jump(12)` returns `441`."),
    comparison("escape", "Leaving the recovery boundary",
               "The outer loop encloses the entire protected expression. "
               "Both labelled jumps bypass the fallback. Division by zero instead "
               "increments the failure count. Compare `escape(1) == 220` with `escape(0) == 443`."),
]
(root / "README.md").write_text("\n".join(sections))
