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
    if name == "scanBatches":
        plug = root.parent / "plug"
        profiles = (plug / "src/profile.test.temper").read_text()
        compiled = (plug / "temper.out/elixir/middleware/test/main_test.exs").read_text()
        left = function(profiles, "let scanBatches(", "\n}")
        right = function(compiled, "  defp scan_batches(", "\n  end")
    elif name == "stripSpaces":
        plug = root.parent / "plug"
        tokens = (plug / "src/token.temper").read_text()
        compiled = (plug / "temper.out/elixir/middleware/lib/main.ex").read_text()
        left = function(tokens, "let stripSpaces(", "\n}")
        right = function(compiled, "  defp strip_spaces(", "\n  end")
    else:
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

These tables pair [runnable Temper](src/loops.temper), the [Plug header scanner](../plug/src/token.temper)
and the [Plug revision scanner](../plug/src/profile.test.temper) with complete functions
from the generated Elixir library and tests. Only the outer module indentation changes.
The compiler emits shared helpers such as `temper_wrap/2` elsewhere in the module.

* [Direct jumps](#direct-jumps)
* [Three nested loops](#three-nested-loops)
* [Plug revision batches](#plug-revision-batches)
* [Post-test jumps](#post-test-jumps)
* [Returning a tuple once](#returning-a-tuple-once)
* [Keeping the latest state](#keeping-the-latest-state)
* [Plug header whitespace](#plug-header-whitespace)
* [A failed predicate](#a-failed-predicate)
* [A short-circuited predicate](#a-short-circuited-predicate)
* [Postfix in the predicate](#postfix-in-the-predicate)
* [Labelled jumps](#labelled-jumps)
* [Jumping from a predicate](#jumping-from-a-predicate)
* [Leaving the recovery boundary](#leaving-the-recovery-boundary)

To reproduce the comparisons from this directory with the local Tempest
binary on your path, run

```sh
TEMPER_STRICT_WARNINGS=1 temper test -w . -b interp -b elixir
temper test -w ../plug -b elixir
python3 compare.py
```
"""

sections = [
    intro,
    comparison("skip", "Direct jumps",
               "A local `continue outer` tail-calls the loop with the updated index. "
               "`break outer` returns that index. Neither path needs a tag or an exception."),
    comparison("relay", "Three nested loops",
               "The innermost loop can continue the middle loop at depth 1 or jump to the outer "
               "loop at depth 0. The middle loop handles its own continue and forwards the other "
               "results unchanged. The first call with stop 2 logs `11122122`."),
    comparison("scanBatches", "Plug revision batches",
               "A stale revision skips the rest of its batch. A match ends the whole search. "
               "Both results carry the latest revision. The normal path still checks for a "
               "failed parse, which returns the last accepted revision and false."),
    comparison("post", "Post-test jumps",
               "A continue reaches the predicate exactly once. A break skips it. "
               "The arithmetic recovery handles division by zero independently of the jumps."),
    comparison("reorder", "Returning a tuple once",
               "Only the outer conditional binds `{x, y}`. Every path returns that order, "
               "even when it writes `y` first or leaves one value unchanged. "
               "For `reorder(true, true)`, the final write reads the new `y` and the result is `54`."),
    comparison("record", "Keeping the latest state",
               "The final tuple also carries the state returned by the selected log append. "
               "The tests check both the numeric result and the accumulated text `ABAC`."),
    comparison("stripSpaces", "Plug header whitespace",
               "The scanner advances past the current character before checking leading spaces. "
               "The innermost branch places the advanced index directly in the start slot. "
               "The loop receives one tuple in the order `{i, start, leading, end_}`."),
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
    comparison("scan", "Jumping from a predicate",
               "The inner test increments `checks` before it continues row one or breaks on row three. "
               "Both jumps carry that increment to the outer loop. "
               "`scan(4)` returns `3411` after one body execution. "
               "`scan(1)` returns `3301` without entering the body. "
               "Only `scan(2)` takes the fallback, returning `2200`."),
    comparison("escape", "Leaving the recovery boundary",
               "The outer loop encloses the entire protected expression. "
               "Both labelled jumps bypass the fallback. Division by zero instead "
               "increments the failure count. Compare `escape(1) == 220` with `escape(0) == 443`."),
]
(root / "README.md").write_text("\n".join(sections))
