"""Render the example source and compiler output together for GitHub."""
import re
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


def snake(name):
    return re.sub(r"([A-Z])", r"_\1", name).lower()


def generated(text, visibility, name):
    # Keep each helper verbatim, including the nested-loop definitions.
    parts = [function(text, f"  {visibility} {name}(", "\n  end")]
    helpers = generated_helpers(text, rf"{name}_loop(?:_\d+)?")
    if helpers:
        parts.append(helpers)
    return "\n\n".join(parts)


def generated_helpers(text, pattern):
    parts = []
    for match in re.finditer(rf"^  defp {pattern}\(.*$", text, re.M):
        # A guard and its single-line exit share a name and arity.
        head = match.group()
        if head.endswith(" do"):
            parts.append(function(text[match.start():], head, "\n  end"))
        else:
            assert ", do: " in head, head
            parts.append(dedent(head))
    return "\n\n".join(parts)


def comparison(name, title, note):
    if name == "scanBatches":
        plug = root.parent / "plug"
        profiles = (plug / "src/profile.test.temper").read_text()
        compiled = (plug / "temper.out/elixir/middleware/test/main_test.exs").read_text()
        left = function(profiles, "let scanBatches(", "\n}")
        right = generated(compiled, "defp", "scan_batches")
    elif name == "stripSpaces":
        plug = root.parent / "plug"
        tokens = (plug / "src/token.temper").read_text()
        compiled = (plug / "temper.out/elixir/middleware/lib/main.ex").read_text()
        left = function(tokens, "let stripSpaces(", "\n}")
        right = generated(compiled, "defp", "strip_spaces")
    else:
        left = function(source, f"export let {name}(", "\n}")
        right = generated(output, "def", snake(name))
    return table(title, note, left, right)


def table(title, note, left, right):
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
from the generated Elixir library and tests. Each function appears with its private loop helpers. Only the outer module indentation changes.
The compiler emits shared helpers such as `temper_wrap/2` elsewhere in the module.

* [The remaining 17 Plug helpers](../plug/LOOPS.md)
* [Short-circuit callbacks](#short-circuit-callbacks)
* [Callback predicates](#callback-predicates)
* [Changing list bounds](#changing-list-bounds)
* [Direct jumps](#direct-jumps)
* [Fixed string bounds](#fixed-string-bounds)
* [Changing string bounds](#changing-string-bounds)
* [First write](#first-write)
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
    comparison("prefixCount", "Short-circuit callbacks",
               "The caller passes the list length once. The guard protects the indexed read "
               "and callback. The CLI checks the exact callback trace and a raised exception."),
    comparison("untilRejected", "Callback predicates",
               "The callback decides whether to run each iteration, including the last check."),
    comparison("changingItems", "Changing list bounds",
               "The body replaces the list, so the next iteration reads its current length."),
    comparison("skip", "Direct jumps",
               "The changing index and fixed stop value become explicit arguments of `skip_loop/2`. A local `continue outer` tail-calls that helper. "
               "`break outer` returns that index. Neither path needs a tag or an exception."),
    comparison("measure", "Fixed string bounds",
               "The caller takes the byte length once. The guard compares the byte cursor "
               "with that fixed bound. The body still advances by a Unicode code point, "
               "so counting `aé猫` from 7 yields 10. The name `byte_count_2` avoids a collision."),
    comparison("shorten", "Changing string bounds",
               "The body replaces the input with an empty string. The next test reads "
               "the new byte length, so even `shorten(\"abc\")` counts just one character."),
    comparison("overwrite", "First write",
               "The recursive clause ignores the previous `last` because the first write "
               "replaces it. The exit clause returns the entire tuple. This preserves "
               "the initial -1 if the loop never runs."),
    comparison("relay", "Three nested loops",
               "The helper `relay_loop_2/4` receives the outer row for jumps and the log for writes. The innermost loop can continue the middle loop at depth 1 or jump to the outer "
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
               "The caller passes the byte length once. The scanner advances past the current character before checking leading spaces. "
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

# Each case starts from a real Plug source declaration. Keep helper clauses
# next to the caller, including the generated coroutine used by streamResponse.
plug = root.parent / "plug"
lib = (plug / "temper.out/elixir/middleware/lib/main.ex").read_text()
tests = (plug / "temper.out/elixir/middleware/test/main_test.exs").read_text()
cases = [
    ("Multipart token", "multipart_content", "multipartTokenEnd",
     "The guard checks the byte offset. Only an in-range offset reaches the byte callback."),
    ("Multipart content", "multipart_content", "multipartContent",
     "The slash scan stops at the size boundary without calling the reader again."),
    ("Multipart parameters", "multipart_content", "multipartParameter",
     "All three scans check the offset first. Reader calls and escape handling stay in source order."),
    ("Cookie segments", "cookies", "cookieSegment",
     "Whitespace and delimiter checks run after the byte bound. The trailing scan also uses a fixed bound."),
    ("Media parameters", "media", "addParam",
     "The equals sign check stays in the body. An invalid key can still return early."),
    ("Media types", "media", "mediaType",
     "The media character classifier runs only for valid positions."),
    ("Route segments", "routes", "routeSegment",
     "The guard checks the cursor before calling the route classifier."),
    ("Revision reads", "profile.test", "readRevisions",
     "A failed iteration returns the partial result without re-running the predicate."),
    ("Revision batches", "profile.test", "scanBatches",
     "Both loops guard on their own failure flag. The parser and the labelled jumps remain in the body."),
    ("Status order", "middleware.test", "standard HTTP statuses are ordered and distinct",
     "The caller computes the fixed list length once. Each iteration still runs its assertion."),
    ("Cipher order", "ssl.test", "Plug profile order keeps the strong entries first",
     "The for-loop also passes the list length as an invariant argument."),
    ("Response stream", "stream", "streamResponse",
     "The streaming decision is a callback. It must run before requesting a chunk. "
     "The generated coroutine has an unconditional loop, so it needs no guard."),
]


def plug_comparison(title, file, name, note):
    text = (plug / f"src/{file}.temper").read_text()
    compiled = tests if file.endswith(".test") else lib
    if " " in name:
        left = function(text, f'test("{name}")', "\n}")
        caller = function(compiled, f'  test "{name}" do', "\n  end")
        helper = re.search(r"test_loop_\d+", caller).group()
        right = caller + "\n\n" + generated_helpers(compiled, helper)
    else:
        start = ("export " if f"export let {name}" in text else "") + f"let {name}"
        left = function(text, start, "\n}")
        visibility = "def" if start.startswith("export") else "defp"
        slug = snake(name)
        right = generated(compiled, visibility, slug)
        if name == "streamResponse":
            right += "\n\n" + generated_helpers(lib, "converted_coroutine_loop")
    return table(title, f"[Source](src/{file}.temper) · {note}", left, right)


links = "\n".join(f"* [{t}](#{t.lower().replace(' ', '-')})" for t, *_ in cases)
overview = f"""# Plug loops in Temper and Elixir

These examples cover the 17 loop helpers that previously lacked guards.
Ten now check a cursor bound before evaluating the rest of a predicate.
Two take a fixed list length and three stop on a failed recovery flag.
The final example shows the callback and coroutine that need no guard.

{links}

Run the [comparison generator](../recovery/compare.py) after
[building the examples](../recovery/README.md). Each table shows the
generated caller followed by its private helpers.
"""
(plug / "LOOPS.md").write_text("\n".join([overview, *(plug_comparison(*case) for case in cases)]))
