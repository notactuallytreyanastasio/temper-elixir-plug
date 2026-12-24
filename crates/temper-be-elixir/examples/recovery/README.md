# Loop predicates and labelled jumps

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

## Direct jumps

A local `continue outer` tail-calls the loop with the updated index. `break outer` returns that index. Neither path needs a tag or an exception.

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
  temper_loop = fn temper_recur, i -&gt;
    if (i &lt; 5) do
      i = temper_wrap((i + 1), 32)
      if (i &lt; stop) do
        temper_recur.(temper_recur, i)
      else
        i
      end
    else
      i
    end
  end
  i = temper_loop.(temper_loop, i)
  i
end</code></pre></td>
</tr>
</table>

## Three nested loops

The innermost loop can continue the middle loop at depth 1 or jump to the outer loop at depth 0. The middle loop handles its own continue and forwards the other results unchanged. The first call with stop 2 logs `11122122`.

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
  temper_loop = fn temper_recur, {row, count, state} -&gt;
    if (row &lt; 3) do
      row = temper_wrap((row + 1), 32)
      column = 0
      temper_loop = fn temper_recur, {column, count, state} -&gt;
        if (column &lt; 2) do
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
              temper_recur.(temper_recur, {column, count, state})
            {:continue, 1, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
            temper_result -&gt; temper_result
          end
        else
          {:ok, {column, count, state}}
        end
      end
      case temper_loop.(temper_loop, {column, count, state}) do
        {:ok, {_, count, state}} -&gt;
          state = temper_builder_append(state, log, "y")
          temper_recur.(temper_recur, {row, count, state})
        {:break, 0, temper_result} -&gt; temper_result
        {:continue, 0, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
      end
    else
      {row, count, state}
    end
  end
  {_, count, state} = temper_loop.(temper_loop, {row, count, state})
  {count, state}
end</code></pre></td>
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
  temper_loop = fn temper_recur, {running, batch, candidate, current} -&gt;
    running = if is_nil(running) do
      nil
    else
      (try do (batch &lt; length(groups)) catch :temper_bubble -&gt; nil end)
    end
    if (case running do nil -&gt; false; temper_result -&gt; temper_result end) do
      step = (try do {:ok, temper_at(groups, batch)} catch :temper_bubble -&gt; nil end)
      if is_nil(step) do
        running = nil
        temper_recur.(temper_recur, {running, batch, candidate, current})
      else
        inputs = elem(step, 1)
        batch = temper_wrap((batch + 1), 32)
        index = 0
        running2 = true
        temper_loop = fn temper_recur, {running2, candidate, index, current} -&gt;
          {running2, candidate, index} = if is_nil(running2) do
            {running2, candidate, index}
          else
            condition = false
            step = (try do (index &lt; length(inputs)) catch :temper_bubble -&gt; nil end)
            if is_nil(step) do
              {nil, candidate, index}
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
                {nil, candidate, index}
              else
                {condition, candidate, index}
              end
            end
          end
          if (case running2 do nil -&gt; false; temper_result -&gt; temper_result end) do
            if (candidate &lt;= current) do
              {:continue, 0, {running, batch, candidate, current}}
            else
              current = candidate
              if (current === target) do
                {:break, 0, {running, batch, candidate, current}}
              else
                temper_recur.(temper_recur, {running2, candidate, index, current})
              end
            end
          else
            {:ok, {running2, candidate, index, current}}
          end
        end
        case temper_loop.(temper_loop, {running2, candidate, index, current}) do
          {:ok, {running2, candidate, _, current}} -&gt;
            running = if is_nil(running2) do
              nil
            else
              running
            end
            temper_recur.(temper_recur, {running, batch, candidate, current})
          {:continue, 0, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
          {:break, 0, temper_result} -&gt; temper_result
        end
      end
    else
      {running, batch, candidate, current}
    end
  end
  {running, _, _, current} = temper_loop.(temper_loop, {running, batch, candidate, current})
  attempt = if is_nil(running) do
    nil
  else
    true
  end
  recovered = if(is_nil(attempt), do: false, else: attempt)
  {current, recovered}
end</code></pre></td>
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
  temper_loop = fn temper_recur, {tests, running, first_iteration, i} -&gt;
    {tests, running} = if is_nil(running) do
      {tests, running}
    else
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
      if is_nil(completed) do
        {tests, nil}
      else
        {tests, condition}
      end
    end
    if (case running do nil -&gt; false; temper_result -&gt; temper_result end) do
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
          temper_recur.(temper_recur, {tests, running, first_iteration, i})
        {:break, 0, temper_result} -&gt; temper_result
        {:continue, 0, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
      end
    else
      {tests, running, first_iteration, i}
    end
  end
  {tests, running, _, i} = temper_loop.(temper_loop, {tests, running, first_iteration, i})
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((i * 100), 32) + temper_wrap((tests * 10), 32)), 32) + recovered), 32)
end</code></pre></td>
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

The scanner advances past the current character before checking leading spaces. The innermost branch places the advanced index directly in the start slot. The loop receives one tuple in the order `{i, start, leading, end_}`.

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
  temper_loop = fn temper_recur, {i, start, leading, end_} -&gt;
    if (byte_size(text) &gt; i) do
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
      temper_recur.(temper_recur, {i, start, leading, end_})
    else
      {i, start, leading, end_}
    end
  end
  {_, start, leading, end_} = temper_loop.(temper_loop, {i, start, leading, end_})
  if leading do
    ""
  else
    temper_slice(text, start, end_)
  end
end</code></pre></td>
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
  temper_loop = fn temper_recur, {tests, running, runs} -&gt;
    {tests, running} = if is_nil(running) do
      {tests, running}
    else
      tests = temper_wrap((tests + 1), 32)
      running = (try do (temper_wrap((try do div(12, temper_wrap((stop - tests), 32)) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 3) catch :temper_bubble -&gt; nil end)
      {tests, running}
    end
    if (case running do nil -&gt; false; temper_result -&gt; temper_result end) do
      runs = temper_wrap((runs + 1), 32)
      temper_recur.(temper_recur, {tests, running, runs})
    else
      {tests, running, runs}
    end
  end
  {tests, running, runs} = temper_loop.(temper_loop, {tests, running, runs})
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((tests * 100), 32) + temper_wrap((runs * 10), 32)), 32) + recovered), 32)
end</code></pre></td>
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
  temper_loop = fn temper_recur, {i, last, running, state} -&gt;
    {i, last, running, state} = if is_nil(running) do
      {i, last, running, state}
    else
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
      if is_nil(completed) do
        {i, last, nil, state}
      else
        {i, last, condition, state}
      end
    end
    {resolved, state} = if is_nil(running) do
      {false, state}
    else
      {running, state}
    end
    if resolved do
      {running, state} = try do
        state = temper_builder_append(state, log, "b")
        {running, state}
      catch
        {:temper_bubble, state} -&gt;
          {nil, state}
      end
      temper_recur.(temper_recur, {i, last, running, state})
    else
      {i, last, running, state}
    end
  end
  {i, last, running, state} = temper_loop.(temper_loop, {i, last, running, state})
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
end</code></pre></td>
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
  temper_loop = fn temper_recur, {i, running, state} -&gt;
    {i, running, state} = if is_nil(running) do
      {i, running, state}
    else
      t = i
      i = temper_wrap((t + 1), 32)
      {i, (t &lt; 3), state}
    end
    {resolved, state} = if is_nil(running) do
      {false, state}
    else
      {running, state}
    end
    if resolved do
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
      temper_recur.(temper_recur, {i, running, state})
    else
      {i, running, state}
    end
  end
  {i, running, state} = temper_loop.(temper_loop, {i, running, state})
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
end</code></pre></td>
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
  temper_loop = fn temper_recur, {row, seen, running} -&gt;
    if ((case running do nil -&gt; false; temper_result -&gt; temper_result end) and (row &lt; 4)) do
      row = temper_wrap((row + 1), 32)
      running2 = true
      temper_loop = fn temper_recur, {seen, running2} -&gt;
        if ((case running2 do nil -&gt; false; temper_result -&gt; temper_result end) and (seen &lt; 10)) do
          seen = temper_wrap((seen + 1), 32)
          if (row &lt; 3) do
            {:continue, 0, {row, seen, running}}
          else
            step = (try do (temper_wrap((try do div(12, limit) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 1) catch :temper_bubble -&gt; nil end)
            if is_nil(step) do
              running2 = nil
              temper_recur.(temper_recur, {seen, running2})
            else
              if step do
                {:break, 0, {row, seen, running}}
              else
                {:ok, {seen, running2}}
              end
            end
          end
        else
          {:ok, {seen, running2}}
        end
      end
      case temper_loop.(temper_loop, {seen, running2}) do
        {:ok, {seen, running2}} -&gt;
          running = if is_nil(running2) do
            nil
          else
            running
          end
          temper_recur.(temper_recur, {row, seen, running})
        {:continue, 0, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
        {:break, 0, temper_result} -&gt; temper_result
      end
    else
      {row, seen, running}
    end
  end
  {row, seen, running} = temper_loop.(temper_loop, {row, seen, running})
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((row * 100), 32) + temper_wrap((seen * 10), 32)), 32) + recovered), 32)
end</code></pre></td>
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
  temper_loop = fn temper_recur, {row, checks, runs, running} -&gt;
    if ((case running do nil -&gt; false; temper_result -&gt; temper_result end) and (row &lt; 4)) do
      row = temper_wrap((row + 1), 32)
      running2 = true
      temper_loop = fn temper_recur, {checks, running2, runs} -&gt;
        if is_nil(running2) do
          if (case running2 do nil -&gt; false; temper_result -&gt; temper_result end) do
            runs = temper_wrap((runs + 1), 32)
            temper_recur.(temper_recur, {checks, running2, runs})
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
                temper_recur.(temper_recur, {checks, running2, runs})
              else
                {:ok, {checks, running2, runs}}
              end
            end
          end
        end
      end
      case temper_loop.(temper_loop, {checks, running2, runs}) do
        {:ok, {checks, running2, runs}} -&gt;
          running = if is_nil(running2) do
            nil
          else
            running
          end
          temper_recur.(temper_recur, {row, checks, runs, running})
        {:continue, 0, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
        {:break, 0, temper_result} -&gt; temper_result
      end
    else
      {row, checks, runs, running}
    end
  end
  {row, checks, runs, running} = temper_loop.(temper_loop, {row, checks, runs, running})
  attempt = if is_nil(running) do
    nil
  else
    1
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((temper_wrap((row * 1000), 32) + temper_wrap((checks * 100), 32)), 32) + temper_wrap((runs * 10), 32)), 32) + recovered), 32)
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
  temper_loop = fn temper_recur, {row, reads, misses} -&gt;
    if (row &lt; 4) do
      row = temper_wrap((row + 1), 32)
      running = true
      temper_loop = fn temper_recur, {reads, running} -&gt;
        if ((case running do nil -&gt; false; temper_result -&gt; temper_result end) and (reads &lt; 6)) do
          reads = temper_wrap((reads + 1), 32)
          if (row === 1) do
            {:continue, 0, {row, reads, misses}}
          else
            step = (try do (temper_wrap((try do div(12, divisor) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 0) catch :temper_bubble -&gt; nil end)
            if is_nil(step) do
              running = nil
              temper_recur.(temper_recur, {reads, running})
            else
              if step do
                {:break, 0, {row, reads, misses}}
              else
                {:ok, {reads, running}}
              end
            end
          end
        else
          {:ok, {reads, running}}
        end
      end
      case temper_loop.(temper_loop, {reads, running}) do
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
          temper_recur.(temper_recur, {row, reads, misses})
        {:continue, 0, temper_result} -&gt; temper_recur.(temper_recur, temper_result)
        {:break, 0, temper_result} -&gt; temper_result
      end
    else
      {row, reads, misses}
    end
  end
  {row, reads, misses} = temper_loop.(temper_loop, {row, reads, misses})
  temper_wrap((temper_wrap((temper_wrap((row * 100), 32) + temper_wrap((reads * 10), 32)), 32) + misses), 32)
end</code></pre></td>
</tr>
</table>
