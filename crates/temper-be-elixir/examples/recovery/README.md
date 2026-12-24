# Loop predicates and labelled jumps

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
    attempt = nil
    attempt
  else
    attempt = 1
    attempt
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
        {completed, last, condition, state} = if is_nil(step) do
          completed = nil
          {completed, last, condition, state}
        else
          last = step
          condition = (last &gt; 0)
          completed = true
          {completed, last, condition, state}
        end
        {i, completed, last, condition, state}
      else
        completed = true
        {i, completed, last, condition, state}
      end
      {running, state} = if is_nil(completed) do
        running = nil
        {running, state}
      else
        running = condition
        {running, state}
      end
      {i, last, running, state}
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
    attempt = nil
    {attempt, state}
  else
    attempt = 1
    {attempt, state}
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
      running = (t &lt; 3)
      {i, running, state}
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
    attempt = nil
    {attempt, state}
  else
    attempt = 1
    {attempt, state}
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
      {row, seen, running} = try do
        row = temper_wrap((row + 1), 32)
        running2 = true
        temper_loop = fn temper_recur, {seen, running2} -&gt;
          if ((case running2 do nil -&gt; false; temper_result -&gt; temper_result end) and (seen &lt; 10)) do
            seen = temper_wrap((seen + 1), 32)
            if (row &lt; 3) do
              throw({:temper_continue, 0, {row, seen, running}})
            end
            step = (try do (temper_wrap((try do div(12, limit) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 1) catch :temper_bubble -&gt; nil end)
            running2 = if is_nil(step) do
              running2 = nil
              running2
            else
              if step do
                throw({:temper_break, 0, {row, seen, running}})
              end
              throw({:temper_break, 1, {seen, running2}})
            end
            temper_recur.(temper_recur, {seen, running2})
          else
            {seen, running2}
          end
        end
        {seen, running2} = try do
          temper_loop.(temper_loop, {seen, running2})
        catch
          {:temper_break, 1, result} -&gt; result
        end
        running = if is_nil(running2) do
          running = nil
          running
        else
          running
        end
        {row, seen, running}
      catch
        {:temper_continue, 0, next} -&gt; next
      end
      temper_recur.(temper_recur, {row, seen, running})
    else
      {row, seen, running}
    end
  end
  {row, seen, running} = try do
    temper_loop.(temper_loop, {row, seen, running})
  catch
    {:temper_break, 0, result} -&gt; result
  end
  attempt = if is_nil(running) do
    attempt = nil
    attempt
  else
    attempt = 1
    attempt
  end
  recovered = if(is_nil(attempt), do: 0, else: attempt)
  temper_wrap((temper_wrap((temper_wrap((row * 100), 32) + temper_wrap((seen * 10), 32)), 32) + recovered), 32)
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
      {row, reads, misses} = try do
        row = temper_wrap((row + 1), 32)
        running = true
        temper_loop = fn temper_recur, {reads, running} -&gt;
          if ((case running do nil -&gt; false; temper_result -&gt; temper_result end) and (reads &lt; 6)) do
            reads = temper_wrap((reads + 1), 32)
            if (row === 1) do
              throw({:temper_continue, 0, {row, reads, misses}})
            end
            step = (try do (temper_wrap((try do div(12, divisor) rescue ArithmeticError -&gt; throw(:temper_bubble) end), 32) &gt; 0) catch :temper_bubble -&gt; nil end)
            running = if is_nil(step) do
              running = nil
              running
            else
              if step do
                throw({:temper_break, 0, {row, reads, misses}})
              end
              throw({:temper_break, 1, {reads, running}})
            end
            temper_recur.(temper_recur, {reads, running})
          else
            {reads, running}
          end
        end
        {reads, running} = try do
          temper_loop.(temper_loop, {reads, running})
        catch
          {:temper_break, 1, result} -&gt; result
        end
        attempt = if is_nil(running) do
          attempt = nil
          attempt
        else
          attempt = true
          attempt
        end
        recovered = if(is_nil(attempt), do: false, else: attempt)
        misses = if (not recovered) do
          misses = temper_wrap((misses + 1), 32)
          misses
        else
          misses
        end
        {row, reads, misses}
      catch
        {:temper_continue, 0, next} -&gt; next
      end
      temper_recur.(temper_recur, {row, reads, misses})
    else
      {row, reads, misses}
    end
  end
  {row, reads, misses} = try do
    temper_loop.(temper_loop, {row, reads, misses})
  catch
    {:temper_break, 0, result} -&gt; result
  end
  temper_wrap((temper_wrap((temper_wrap((row * 100), 32) + temper_wrap((reads * 10), 32)), 32) + misses), 32)
end</code></pre></td>
</tr>
</table>
