# Loop predicates and labelled jumps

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

## Short-circuit callbacks

The caller passes the list length once. The guard protects the indexed read and callback. The CLI checks the exact callback trace and a raised exception.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let prefixCount(items: List&lt;Int&gt;, accept: fn (Int): Boolean): Int {
  var i = 0;
  while (i &lt; items.length &amp;&amp; accept(items[i])) {
    i += 1;
  }
  i
}</code></pre></td>
<td valign="top"><pre><code>def prefix_count(items, accept) do
  i = 0
  prefix_count_loop(i, items, accept, length(items))
end

defp prefix_count_loop(i, items, accept, item_count) when i &lt; item_count do
  if accept.(temper_at(items, i)) do
    i = temper_wrap((i + 1), 32)
    prefix_count_loop(i, items, accept, item_count)
  else
    i
  end
end

defp prefix_count_loop(i, _, _, _), do: i</code></pre></td>
</tr>
</table>

## Callback predicates

The callback decides whether to run each iteration, including the last check.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let untilRejected(accept: fn (Int): Boolean): Int {
  var i = 0;
  while (accept(i)) { i += 1; }
  i
}</code></pre></td>
<td valign="top"><pre><code>def until_rejected(accept) do
  i = 0
  until_rejected_loop(i, accept)
end

defp until_rejected_loop(i, accept) do
  if accept.(i) do
    i = temper_wrap((i + 1), 32)
    until_rejected_loop(i, accept)
  else
    i
  end
end</code></pre></td>
</tr>
</table>

## Changing list bounds

The body replaces the list, so the next iteration reads its current length.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let changingItems(values: List&lt;Int&gt;): Int {
  var items = values;
  var i = 0;
  while (i &lt; items.length) {
    i += 1;
    items = [];
  }
  i
}</code></pre></td>
<td valign="top"><pre><code>def changing_items(values) do
  items = values
  i = 0
  {i, _} = changing_items_loop({i, items})
  i
end

defp changing_items_loop({i, items}) do
  if (i &lt; length(items)) do
    i = temper_wrap((i + 1), 32)
    items = []
    changing_items_loop({i, items})
  else
    {i, items}
  end
end</code></pre></td>
</tr>
</table>

## Direct jumps

The changing index and fixed stop value become explicit arguments of `skip_loop/2`. A local `continue outer` tail-calls that helper. `break outer` returns that index. Neither path needs a tag or an exception.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let skip(stop: Int): Int {
  var i = 0;
  outer: while (i &lt; 5) {
    i += 1;
    if (i &lt; stop) { continue outer; }
    break outer;
  }
  i
}</code></pre></td>
<td valign="top"><pre><code>def skip(stop) do
  i = 0
  skip_loop(i, stop)
end

defp skip_loop(i, stop) when i &lt; 5 do
  i = temper_wrap((i + 1), 32)
  if (i &lt; stop) do
    skip_loop(i, stop)
  else
    i
  end
end

defp skip_loop(i, _), do: i</code></pre></td>
</tr>
</table>

## Fixed string bounds

The caller takes the byte length once. The guard compares the byte cursor with that fixed bound. The body still advances by a Unicode code point, so counting `aé猫` from 7 yields 10. The name `byte_count_2` avoids a collision.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let measure(text: String, byteCount: Int): Int {
  var i = String.begin;
  var count = byteCount;
  while (text.hasIndex(i)) {
    i = text.next(i);
    count += 1;
  }
  count
}</code></pre></td>
<td valign="top"><pre><code>def measure(text, byte_count) do
  i = 0
  count = byte_count
  {_, count} = measure_loop({i, count}, text, byte_size(text))
  count
end

defp measure_loop({i, count}, text, byte_count_2) when i &lt; byte_count_2 do
  i = temper_step(text, i, 1)
  count = temper_wrap((count + 1), 32)
  measure_loop({i, count}, text, byte_count_2)
end

defp measure_loop(bindings, _, _), do: bindings</code></pre></td>
</tr>
</table>

## Changing string bounds

The body replaces the input with an empty string. The next test reads the new byte length, so even `shorten("abc")` counts just one character.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let shorten(input: String): Int {
  var text = input;
  var i = String.begin;
  var count = 0;
  while (text.hasIndex(i)) {
    count += 1;
    i = text.next(i);
    text = "";
  }
  count
}</code></pre></td>
<td valign="top"><pre><code>def shorten(input) do
  text = input
  i = 0
  count = 0
  {count, _, _} = shorten_loop({count, i, text})
  count
end

defp shorten_loop({count, i, text}) do
  if (byte_size(text) &gt; i) do
    count = temper_wrap((count + 1), 32)
    i = temper_step(text, i, 1)
    text = ""
    shorten_loop({count, i, text})
  else
    {count, i, text}
  end
end</code></pre></td>
</tr>
</table>

## First write

The recursive clause ignores the previous `last` because the first write replaces it. The exit clause returns the entire tuple. This preserves the initial -1 if the loop never runs.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let overwrite(n: Int): Int {
  var i = 0;
  var last = -1;
  while (i &lt; n) {
    last = i;
    i += 1;
  }
  last
}</code></pre></td>
<td valign="top"><pre><code>def overwrite(n) do
  i = 0
  last = -1
  {last, _} = overwrite_loop({last, i}, n)
  last
end

defp overwrite_loop({_, i}, n) when i &lt; n do
  last = i
  i = temper_wrap((i + 1), 32)
  overwrite_loop({last, i}, n)
end

defp overwrite_loop(bindings, _), do: bindings</code></pre></td>
</tr>
</table>

## Three nested loops

The helper `relay_loop_2/4` receives the outer row for jumps and the log for writes. The innermost loop can continue the middle loop at depth 1 or jump to the outer loop at depth 0. The middle loop handles its own continue and forwards the other results unchanged. The first call with stop 2 logs `11122122`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let relay(log: StringBuilder, stop: Int): Int {
  var row = 0;
  var count = 0;
  outer: while (row &lt; 3) {
    row += 1;
    var column = 0;
    middle: while (column &lt; 2) {
      column += 1;
      while (count &lt; 9) {
        count += 1;
        log.append("${row}${column}");
        if (column == 1) { continue middle; }
        if (row == stop) { break outer; }
        continue outer;
      }
      log.append("x");
    }
    log.append("y");
  }
  count
}</code></pre></td>
<td valign="top"><pre><code>def relay(state, log, stop) do
  row = 0
  count = 0
  {_, count, state} = relay_loop({row, count, state}, log, stop)
  {count, state}
end

defp relay_loop({row, count, state}, log, stop) when row &lt; 3 do
  row = temper_wrap((row + 1), 32)
  column = 0
  case relay_loop_2({column, count, state}, log, row, stop) do
    {:ok, {_, count, state}} -&gt;
      state = temper_builder_append(state, log, "y")
      relay_loop({row, count, state}, log, stop)
    {:break, 0, temper_result} -&gt; temper_result
    {:continue, 0, temper_result} -&gt; relay_loop(temper_result, log, stop)
  end
end

defp relay_loop(bindings, _, _), do: bindings

defp relay_loop_2({column, count, state}, log, row, stop) when column &lt; 2 do
  column = temper_wrap((column + 1), 32)
  case (
    if (count &lt; 9) do
      count = temper_wrap((count + 1), 32)
      text = to_string(row)
      text_2 = to_string(column)
      state = temper_builder_append(state, log, (text &lt;&gt; text_2))
      if (column === 1) do
        {:continue, 1, {column, count, state}}
      else
        if (row === stop) do
          {:break, 0, {row, count, state}}
        else
          {:continue, 0, {row, count, state}}
        end
      end
    else
      {:ok, {count, state}}
    end
  ) do
    {:ok, {count, state}} -&gt;
      state = temper_builder_append(state, log, "x")
      relay_loop_2({column, count, state}, log, row, stop)
    {:continue, 1, temper_result} -&gt; relay_loop_2(temper_result, log, row, stop)
    temper_result -&gt; temper_result
  end
end

defp relay_loop_2(bindings, _, _, _), do: {:ok, bindings}</code></pre></td>
</tr>
</table>

## Plug revision batches

A stale revision skips the rest of its batch. A match ends the whole search. Both results carry the latest revision. The normal path still checks for a failed parse, which returns the last accepted revision and false.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>let scanBatches(groups: List&lt;List&lt;String&gt;&gt;, target: Int64): Pair&lt;Int64, Boolean&gt; {
  var batch = 0;
  var current = 0i64;
  var candidate = 0i64;
  let ok = do {
    outer: while (batch &lt; groups.length) {
      let inputs = groups[batch];
      batch += 1;
      var index = 0;
      while (index &lt; inputs.length &amp;&amp; (do {
        candidate = profileRevision(inputs[index]);
        index += 1;
        true
      })) {
        if (candidate &lt;= current) { continue outer; }
        current = candidate;
        if (current == target) { break outer; }
      }
    }
    true
  } orelse false;
  new Pair(current, ok)
}</code></pre></td>
<td valign="top"><pre><code>defp scan_batches(groups, target) do
  batch = 0
  current = 0
  candidate = 0
  running = true
  {running, _, _, current} = scan_batches_loop({running, batch, candidate, current}, groups, target)
  attempt = if is_nil(running) do
    nil
  else
    true
  end
  recovered = if(is_nil(attempt), do: false, else: attempt)
  {current, recovered}
end

defp scan_batches_loop({running, batch, candidate, current}, groups, target) when not is_nil(running) do
  running = (try do (batch &lt; length(groups)) catch :temper_bubble -&gt; nil end)
  if running do
    step = (try do {:ok, temper_at(groups, batch)} catch :temper_bubble -&gt; nil end)
    if is_nil(step) do
      running = nil
      scan_batches_loop({running, batch, candidate, current}, groups, target)
    else
      inputs = elem(step, 1)
      batch = temper_wrap((batch + 1), 32)
      index = 0
      running2 = true
      case scan_batches_loop_2({running2, candidate, index, current}, inputs, running, batch, target) do
        {:ok, {running2, candidate, _, current}} -&gt;
          running = if is_nil(running2) do
            nil
          else
            running
          end
          scan_batches_loop({running, batch, candidate, current}, groups, target)
        {:continue, 0, temper_result} -&gt; scan_batches_loop(temper_result, groups, target)
        {:break, 0, temper_result} -&gt; temper_result
      end
    end
  else
    {running, batch, candidate, current}
  end
end

defp scan_batches_loop(bindings, _, _), do: bindings

defp scan_batches_loop_2({running2, candidate, index, current}, inputs, running, batch, target) when not is_nil(running2) do
  condition = false
  step = (try do (index &lt; length(inputs)) catch :temper_bubble -&gt; nil end)
  {running2, candidate, index, _} = if is_nil(step) do
    {nil, candidate, index, condition}
  else
    {completed, candidate, index, condition} = if step do
      step = (try do Temper.Middleware.profile_revision(temper_at(inputs, index)) catch :temper_bubble -&gt; nil end)
      if is_nil(step) do
        {nil, candidate, index, condition}
      else
        candidate = step
        index = temper_wrap((index + 1), 32)
        condition = true
        {true, candidate, index, condition}
      end
    else
      {true, candidate, index, condition}
    end
    if is_nil(completed) do
      {nil, candidate, index, condition}
    else
      {condition, candidate, index, condition}
    end
  end
  if running2 do
    if (candidate &lt;= current) do
      {:continue, 0, {running, batch, candidate, current}}
    else
      current = candidate
      if (current === target) do
        {:break, 0, {running, batch, candidate, current}}
      else
        scan_batches_loop_2({running2, candidate, index, current}, inputs, running, batch, target)
      end
    end
  else
    {:ok, {running2, candidate, index, current}}
  end
end

defp scan_batches_loop_2(bindings, _, _, _, _), do: {:ok, bindings}</code></pre></td>
</tr>
</table>

## Post-test jumps

A continue reaches the predicate exactly once. A break skips it. The arithmetic recovery handles division by zero independently of the jumps.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let post(stop: Int): Int {
  var i = 0;
  var tests = 0;
  let result = do {
    outer: do {
      i += 1;
      while (i &lt; 5) {
        if (i == 3) { break outer; }
        continue outer;
      }
    } while (do {
      tests += 1;
      12 / (stop - tests) &gt; 0
    });
    1
  } orelse 0;
  i * 100 + tests * 10 + result
}</code></pre></td>
<td valign="top"><pre><code>def post(stop) do
  i = 0
  tests = 0
  first_iteration = true
  running = true
  {tests, running, _, i} = post_loop({tests, running, first_iteration, i}, stop)
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((i * 100), 32) + temper_wrap((tests * 10), 32)), 32) + recovered), 32)
end

defp post_loop({tests, running, first_iteration, i}, stop) when not is_nil(running) do
  condition = true
  {completed, tests, condition} = if first_iteration do
    {true, tests, condition}
  else
    tests = temper_wrap((tests + 1), 32)
    step = (try do (temper_wrap((try do div(12, temper_wrap((stop - tests), 32)) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 0) catch :temper_bubble -&gt; nil end)
    if is_nil(step) do
      {nil, tests, condition}
    else
      condition = step
      {true, tests, condition}
    end
  end
  running = if is_nil(completed) do
    nil
  else
    condition
  end
  if running do
    first_iteration = false
    i = temper_wrap((i + 1), 32)
    case (
      if (i &lt; 5) do
        if (i === 3) do
          {:break, 0, {tests, running, first_iteration, i}}
        else
          {:continue, 0, {tests, running, first_iteration, i}}
        end
      else
        {:ok, {}}
      end
    ) do
      {:ok, {}} -&gt;
        post_loop({tests, running, first_iteration, i}, stop)
      {:break, 0, temper_result} -&gt; temper_result
      {:continue, 0, temper_result} -&gt; post_loop(temper_result, stop)
    end
  else
    {tests, running, first_iteration, i}
  end
end

defp post_loop(bindings, _), do: bindings</code></pre></td>
</tr>
</table>

## Returning a tuple once

Only the outer conditional binds `{x, y}`. Every path returns that order, even when it writes `y` first or leaves one value unchanged. For `reorder(true, true)`, the final write reads the new `y` and the result is `54`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let reorder(a: Boolean, b: Boolean): Int {
  var x = 1;
  var y = 2;
  if (a) {
    x = 3;
    if (b) {
      y = x + 1;
      x = y + 1;
    }
  } else {
    y = 6;
    if (b) { x = 7; } else { y = 8; }
  }
  x * 10 + y
}</code></pre></td>
<td valign="top"><pre><code>def reorder(a, b) do
  x = 1
  y = 2
  {x, y} = if a do
    x = 3
    if b do
      y = temper_wrap((x + 1), 32)
      {temper_wrap((y + 1), 32), y}
    else
      {x, y}
    end
  else
    y = 6
    if b do
      {7, y}
    else
      {x, 8}
    end
  end
  temper_wrap((temper_wrap((x * 10), 32) + y), 32)
end</code></pre></td>
</tr>
</table>

## Keeping the latest state

The final tuple also carries the state returned by the selected log append. The tests check both the numeric result and the accumulated text `ABAC`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let record(log: StringBuilder, first: Boolean, second: Boolean): Int {
  var x = 1;
  var y = 2;
  if (first) {
    log.append("A");
    x = 3;
    if (second) {
      log.append("B");
      y = x + 1;
    } else {
      log.append("C");
      x = y + 1;
    }
  } else {
    y = 5;
  }
  x * 10 + y
}</code></pre></td>
<td valign="top"><pre><code>def record(state, log, first, second) do
  x = 1
  y = 2
  {x, y, state} = if first do
    state = temper_builder_append(state, log, "A")
    x = 3
    if second do
      state = temper_builder_append(state, log, "B")
      {x, temper_wrap((x + 1), 32), state}
    else
      state = temper_builder_append(state, log, "C")
      {temper_wrap((y + 1), 32), y, state}
    end
  else
    {x, 5, state}
  end
  {temper_wrap((temper_wrap((x * 10), 32) + y), 32), state}
end</code></pre></td>
</tr>
</table>

## Plug header whitespace

The caller passes the byte length once. The scanner advances past the current character before checking leading spaces. The innermost branch places the advanced index directly in the start slot. The loop receives one tuple in the order `{i, start, leading, end_}`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>let stripSpaces(text: String): String {
  var start = String.begin;
  var end = String.begin;
  var leading = true;
  var i = String.begin;
  while (text.hasIndex(i)) {
    let c = text[i];
    i = text.next(i);
    if (leading &amp;&amp; c == 13 &amp;&amp; text.hasIndex(i) &amp;&amp; text[i] == 10) {
      i = text.next(i);
      start = i;
    } else if (c == 32 || c == 9) {
      if (leading) { start = i; }
    } else {
      leading = false;
      end = i;
    }
  }
  if (leading) { "" } else { text.slice(start, end) }
}</code></pre></td>
<td valign="top"><pre><code>defp strip_spaces(text) do
  start = 0
  end_ = 0
  leading = true
  i = 0
  {_, start, leading, end_} = strip_spaces_loop({i, start, leading, end_}, text, byte_size(text))
  if leading do
    ""
  else
    temper_slice(text, start, end_)
  end
end

defp strip_spaces_loop({i, start, leading, end_}, text, byte_count) when i &lt; byte_count do
  c = temper_get(text, i)
  i = temper_step(text, i, 1)
  {i, start, leading, end_} = if (leading and ((c === 13) and ((byte_size(text) &gt; i) and (temper_get(text, i) === 10)))) do
    i = temper_step(text, i, 1)
    {i, i, leading, end_}
  else
    if ((c === 32) or (c === 9)) do
      if leading do
        {i, i, leading, end_}
      else
        {i, start, leading, end_}
      end
    else
      leading = false
      {i, start, leading, i}
    end
  end
  strip_spaces_loop({i, start, leading, end_}, text, byte_count)
end

defp strip_spaces_loop(bindings, _, _), do: bindings</code></pre></td>
</tr>
</table>

## A failed predicate

With `stop = 3`, the third test increments `tests` and then divides by zero. Two iterations completed, so the result is `320`. With `stop = 6`, the first test returns false normally and the result is `101`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let probe(stop: Int): Int {
  var tests = 0;
  var runs = 0;
  let status = do {
    while (do {
      tests += 1;
      12 / (stop - tests) &gt; 3
    }) {
      runs += 1;
    }
    1
  } orelse 0;
  tests * 100 + runs * 10 + status
}</code></pre></td>
<td valign="top"><pre><code>def probe(stop) do
  tests = 0
  runs = 0
  running = true
  {tests, running, runs} = probe_loop({tests, running, runs}, stop)
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((tests * 100), 32) + temper_wrap((runs * 10), 32)), 32) + recovered), 32)
end

defp probe_loop({tests, running, runs}, stop) when not is_nil(running) do
  tests = temper_wrap((tests + 1), 32)
  running = (try do (temper_wrap((try do div(12, temper_wrap((stop - tests), 32)) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 3) catch :temper_bubble -&gt; nil end)
  if running do
    runs = temper_wrap((runs + 1), 32)
    probe_loop({tests, running, runs}, stop)
  else
    {tests, running, runs}
  end
end

defp probe_loop(bindings, _), do: bindings</code></pre></td>
</tr>
</table>

## A short-circuited predicate

The right side updates the index and appends it to the log before division. A failure keeps those changes and the last successful quotient. When the left side is false, the right side does no work.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let gated(log: StringBuilder, stop: Int): Int {
  var i = 0;
  var last = 0;
  let ok = do {
    while (i &lt; 3 &amp;&amp; (do {
      i += 1;
      log.append("${i}");
      last = 12 / (stop - i);
      last &gt; 0
    })) {
      log.append("b");
    }
    1
  } orelse 0;
  i * 100 + last * 10 + ok
}</code></pre></td>
<td valign="top"><pre><code>def gated(state, log, stop) do
  i = 0
  last = 0
  running = true
  {i, last, running, state} = gated_loop({i, last, running, state}, log, stop)
  {attempt, state} = if is_nil(running) do
    {nil, state}
  else
    {1, state}
  end
  {recovered, state} = if is_nil(attempt) do
    {0, state}
  else
    {attempt, state}
  end
  {temper_wrap((temper_wrap((temper_wrap((i * 100), 32) + temper_wrap((last * 10), 32)), 32) + recovered), 32), state}
end

defp gated_loop({i, last, running, state}, log, stop) when not is_nil(running) do
  condition = false
  {i, completed, last, condition, state} = if (i &lt; 3) do
    i = temper_wrap((i + 1), 32)
    {step, state} = try do
      text = to_string(i)
      state = temper_builder_append(state, log, text)
      quotient = (try do temper_wrap((try do div(12, temper_wrap((stop - i), 32)) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) catch :temper_bubble -&gt; throw({:temper_bubble, state}) end)
      {quotient, state}
    catch
      {:temper_bubble, state} -&gt;
        {nil, state}
    end
    if is_nil(step) do
      {i, nil, last, condition, state}
    else
      last = step
      condition = (last &gt; 0)
      {i, true, last, condition, state}
    end
  else
    {i, true, last, condition, state}
  end
  {running, state} = if is_nil(completed) do
    {nil, state}
  else
    {condition, state}
  end
  if running do
    {running, state} = try do
      state = temper_builder_append(state, log, "b")
      {running, state}
    catch
      {:temper_bubble, state} -&gt;
        {nil, state}
    end
    gated_loop({i, last, running, state}, log, stop)
  else
    {i, last, running, state}
  end
end

defp gated_loop(bindings, _, _), do: bindings</code></pre></td>
</tr>
</table>

## Postfix in the predicate

The comparison uses the old index. A normal exit performs four tests for three iterations. A failure on the second iteration leaves the index at two and skips the next test.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let counted(log: StringBuilder, stop: Int): Int {
  var i = 0;
  let result = do {
    while (i++ &lt; 3) {
      log.append("${i}");
      let value = 12 / (stop - i);
      log.append("=${value},");
    }
    1
  } orelse 0;
  i * 10 + result
}</code></pre></td>
<td valign="top"><pre><code>def counted(state, log, stop) do
  i = 0
  running = true
  {i, running, state} = counted_loop({i, running, state}, log, stop)
  {attempt, state} = if is_nil(running) do
    {nil, state}
  else
    {1, state}
  end
  {recovered, state} = if is_nil(attempt) do
    {0, state}
  else
    {attempt, state}
  end
  {temper_wrap((temper_wrap((i * 10), 32) + recovered), 32), state}
end

defp counted_loop({i, running, state}, log, stop) when not is_nil(running) do
  t = i
  i = temper_wrap((t + 1), 32)
  running = (t &lt; 3)
  if running do
    {running, state} = try do
      text = to_string(i)
      state = temper_builder_append(state, log, text)
      value = (try do temper_wrap((try do div(12, temper_wrap((stop - i), 32)) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) catch :temper_bubble -&gt; throw({:temper_bubble, state}) end)
      text_2 = to_string(value)
      state = temper_builder_append(state, log, (("=" &lt;&gt; text_2) &lt;&gt; ","))
      {running, state}
    catch
      {:temper_bubble, state} -&gt;
        {nil, state}
    end
    counted_loop({i, running, state}, log, stop)
  else
    {i, running, state}
  end
end

defp counted_loop(bindings, _, _), do: bindings</code></pre></td>
</tr>
</table>

## Labelled jumps

Depth 0 identifies the outer loop and depth 1 the inner loop. Each jump carries the bindings of its target. `jump(2)` returns `331`, `jump(0)` returns `330` and `jump(12)` returns `441`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let jump(limit: Int): Int {
  var row = 0;
  var seen = 0;
  let ok = do {
    outer: while (row &lt; 4) {
      row += 1;
      while (seen &lt; 10) {
        seen += 1;
        if (row &lt; 3) { continue outer; }
        if (12 / limit &gt; 1) { break outer; }
        break;
      }
    }
    1
  } orelse 0;
  row * 100 + seen * 10 + ok
}</code></pre></td>
<td valign="top"><pre><code>def jump(limit) do
  row = 0
  seen = 0
  running = true
  {row, seen, running} = jump_loop({row, seen, running}, limit)
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((row * 100), 32) + temper_wrap((seen * 10), 32)), 32) + recovered), 32)
end

defp jump_loop({row, seen, running}, limit) when (running === true) and (row &lt; 4) do
  row = temper_wrap((row + 1), 32)
  running2 = true
  case jump_loop_2({seen, running2}, row, running, limit) do
    {:ok, {seen, running2}} -&gt;
      running = if is_nil(running2) do
        nil
      else
        running
      end
      jump_loop({row, seen, running}, limit)
    {:continue, 0, temper_result} -&gt; jump_loop(temper_result, limit)
    {:break, 0, temper_result} -&gt; temper_result
  end
end

defp jump_loop(bindings, _), do: bindings

defp jump_loop_2({seen, running2}, row, running, limit) when (running2 === true) and (seen &lt; 10) do
  seen = temper_wrap((seen + 1), 32)
  if (row &lt; 3) do
    {:continue, 0, {row, seen, running}}
  else
    step = (try do (temper_wrap((try do div(12, limit) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 1) catch :temper_bubble -&gt; nil end)
    if is_nil(step) do
      running2 = nil
      jump_loop_2({seen, running2}, row, running, limit)
    else
      if step do
        {:break, 0, {row, seen, running}}
      else
        {:ok, {seen, running2}}
      end
    end
  end
end

defp jump_loop_2(bindings, _, _, _), do: {:ok, bindings}</code></pre></td>
</tr>
</table>

## Jumping from a predicate

The inner test increments `checks` before it continues row one or breaks on row three. Both jumps carry that increment to the outer loop. `scan(4)` returns `3411` after one body execution. `scan(1)` returns `3301` without entering the body. Only `scan(2)` takes the fallback, returning `2200`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let scan(stop: Int): Int {
  var row = 0;
  var checks = 0;
  var runs = 0;
  let ok = do {
    outer: while (row &lt; 4) {
      row += 1;
      while (do {
        checks += 1;
        if (row == 1) { continue outer; }
        if (row == 3) { break outer; }
        checks &lt; 3 &amp;&amp; 12 / (stop - row) &gt; 0
      }) {
        runs += 1;
      }
    }
    1
  } orelse 0;
  row * 1000 + checks * 100 + runs * 10 + ok
}</code></pre></td>
<td valign="top"><pre><code>def scan(stop) do
  row = 0
  checks = 0
  runs = 0
  running = true
  {row, checks, runs, running} = scan_loop({row, checks, runs, running}, stop)
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((temper_wrap((row * 1000), 32) + temper_wrap((checks * 100), 32)), 32) + temper_wrap((runs * 10), 32)), 32) + recovered), 32)
end

defp scan_loop({row, checks, runs, running}, stop) when (running === true) and (row &lt; 4) do
  row = temper_wrap((row + 1), 32)
  running2 = true
  case scan_loop_2({checks, running2, runs}, row, running, stop) do
    {:ok, {checks, running2, runs}} -&gt;
      running = if is_nil(running2) do
        nil
      else
        running
      end
      scan_loop({row, checks, runs, running}, stop)
    {:continue, 0, temper_result} -&gt; scan_loop(temper_result, stop)
    {:break, 0, temper_result} -&gt; temper_result
  end
end

defp scan_loop(bindings, _), do: bindings

defp scan_loop_2({checks, running2, runs}, row, running, stop) do
  if is_nil(running2) do
    if (case running2 do nil -&gt; false; temper_result -&gt; temper_result end) do
      runs = temper_wrap((runs + 1), 32)
      scan_loop_2({checks, running2, runs}, row, running, stop)
    else
      {:ok, {checks, running2, runs}}
    end
  else
    checks = temper_wrap((checks + 1), 32)
    if (row === 1) do
      {:continue, 0, {row, checks, runs, running}}
    else
      if (row === 3) do
        {:break, 0, {row, checks, runs, running}}
      else
        running2 = (try do ((checks &lt; 3) and (temper_wrap((try do div(12, temper_wrap((stop - row), 32)) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 0)) catch :temper_bubble -&gt; nil end)
        if (case running2 do nil -&gt; false; temper_result -&gt; temper_result end) do
          runs = temper_wrap((runs + 1), 32)
          scan_loop_2({checks, running2, runs}, row, running, stop)
        else
          {:ok, {checks, running2, runs}}
        end
      end
    end
  end
end</code></pre></td>
</tr>
</table>

## Leaving the recovery boundary

The outer loop encloses the entire protected expression. Both labelled jumps bypass the fallback. Division by zero instead increments the failure count. Compare `escape(1) == 220` with `escape(0) == 443`.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let escape(divisor: Int): Int {
  var row = 0;
  var reads = 0;
  var misses = 0;
  outer: while (row &lt; 4) {
    row += 1;
    let ok = do {
      while (reads &lt; 6) {
        reads += 1;
        if (row == 1) { continue outer; }
        if (12 / divisor &gt; 0) { break outer; }
        break;
      }
      true
    } orelse false;
    if (!ok) { misses += 1; }
  }
  row * 100 + reads * 10 + misses
}</code></pre></td>
<td valign="top"><pre><code>def escape(divisor) do
  row = 0
  reads = 0
  misses = 0
  {row, reads, misses} = escape_loop({row, reads, misses}, divisor)
  temper_wrap((temper_wrap((temper_wrap((row * 100), 32) + temper_wrap((reads * 10), 32)), 32) + misses), 32)
end

defp escape_loop({row, reads, misses}, divisor) when row &lt; 4 do
  row = temper_wrap((row + 1), 32)
  running = true
  case escape_loop_2({reads, running}, row, misses, divisor) do
    {:ok, {reads, running}} -&gt;
      attempt = if is_nil(running) do
        nil
      else
        true
      end
      recovered = if(is_nil(attempt), do: false, else: attempt)
      misses = if (not recovered) do
        temper_wrap((misses + 1), 32)
      else
        misses
      end
      escape_loop({row, reads, misses}, divisor)
    {:continue, 0, temper_result} -&gt; escape_loop(temper_result, divisor)
    {:break, 0, temper_result} -&gt; temper_result
  end
end

defp escape_loop(bindings, _), do: bindings

defp escape_loop_2({reads, running}, row, misses, divisor) when (running === true) and (reads &lt; 6) do
  reads = temper_wrap((reads + 1), 32)
  if (row === 1) do
    {:continue, 0, {row, reads, misses}}
  else
    step = (try do (temper_wrap((try do div(12, divisor) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 0) catch :temper_bubble -&gt; nil end)
    if is_nil(step) do
      running = nil
      escape_loop_2({reads, running}, row, misses, divisor)
    else
      if step do
        {:break, 0, {row, reads, misses}}
      else
        {:ok, {reads, running}}
      end
    end
  end
end

defp escape_loop_2(bindings, _, _, _), do: {:ok, bindings}</code></pre></td>
</tr>
</table>
