# Plug loops in Temper and Elixir

These examples cover the 17 loop helpers that previously lacked guards.
Ten now check a cursor bound before evaluating the rest of a predicate.
Two take a fixed list length and three stop on a failed recovery flag.
The final example shows the callback and coroutine that need no guard.

* [Multipart token](#multipart-token)
* [Multipart content](#multipart-content)
* [Multipart parameters](#multipart-parameters)
* [Cookie segments](#cookie-segments)
* [Media parameters](#media-parameters)
* [Media types](#media-types)
* [Route segments](#route-segments)
* [Revision reads](#revision-reads)
* [Revision batches](#revision-batches)
* [Status order](#status-order)
* [Cipher order](#cipher-order)
* [Response stream](#response-stream)

Run the [comparison generator](../recovery/compare.py) after
[building the examples](../recovery/README.md). Each table shows the
generated caller followed by its private helpers.

## Multipart token

[Source](src/multipart_content.temper) · The guard checks the byte offset. Only an in-range offset reaches the byte callback.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>let multipartTokenEnd(start: Int64, size: Int64, byte: fn (Int64): Int): Int64 {
  var i = start;
  while (i &lt; size &amp;&amp; !multipartSeparator(byte(i))) { i += 1i64; }
  i
}</code></pre></td>
<td valign="top"><pre><code>defp multipart_token_end(start, size, byte) do
  i = start
  multipart_token_end_loop(i, size, byte)
end

defp multipart_token_end_loop(i, size, byte) when i &lt; size do
  if (not multipart_separator(byte.(i))) do
    i = temper_wrap((i + 1), 64)
    multipart_token_end_loop(i, size, byte)
  else
    i
  end
end

defp multipart_token_end_loop(i, _, _), do: i</code></pre></td>
</tr>
</table>

## Multipart content

[Source](src/multipart_content.temper) · The slash scan stops at the size boundary without calling the reader again.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let multipartContent&lt;T&gt;(
  media: Boolean, size: Int64, byte: fn (Int64): Int,
  invalid: fn (): T, accept: fn (Int64, Int64): T,
): T {
  if (!media) { return accept(0i64, multipartTokenEnd(0i64, size, byte)); }
  var slash = 0i64;
  while (slash &lt; size &amp;&amp; byte(slash) != 47) { slash += 1i64; }
  if (slash &gt;= size || slash + 1i64 == size) { return invalid(); }
  accept(slash, multipartTokenEnd(slash + 1i64, size, byte))
}</code></pre></td>
<td valign="top"><pre><code>def multipart_content(media, size, byte, invalid, accept) do
  if (not media) do
    accept.(0, multipart_token_end(0, size, byte))
  else
    slash = 0
    slash = multipart_content_loop(slash, size, byte)
    if ((slash &gt;= size) or (temper_wrap((slash + 1), 64) === size)) do
      invalid.()
    else
      accept.(slash, multipart_token_end(temper_wrap((slash + 1), 64), size, byte))
    end
  end
end

defp multipart_content_loop(slash, size, byte) when slash &lt; size do
  if (not (byte.(slash) === 47)) do
    slash = temper_wrap((slash + 1), 64)
    multipart_content_loop(slash, size, byte)
  else
    slash
  end
end

defp multipart_content_loop(slash, _, _), do: slash</code></pre></td>
</tr>
</table>

## Multipart parameters

[Source](src/multipart_content.temper) · All three scans check the offset first. Reader calls and escape handling stay in source order.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let multipartParameter&lt;T&gt;(
  start: Int64, size: Int64, byte: fn (Int64): Int, done: T, invalid: fn (): T,
  emit: fn (Int64, Int64, Int64, Int64, Boolean): T,
): T {
  var i = start;
  while (i &lt; size &amp;&amp; multipartSeparator(byte(i))) { i += 1i64; }
  if (i &gt;= size) { return done; }
  let key = i;
  // Even '=' can be the first byte of a parameter name.
  i += 1i64;
  while (i &lt; size &amp;&amp; byte(i) != 61) { i += 1i64; }
  if (i == size) { return emit(key, i, i, i, false); }
  let eq = i;
  i += 1i64;
  if (i == size || byte(i) != 34) {
    return emit(key, eq, i, multipartTokenEnd(i, size, byte), false);
  }
  i += 1i64;
  let value = i;
  while (i &lt; size &amp;&amp; byte(i) != 34 &amp;&amp; byte(i) != 13) {
    if (byte(i) == 92) { i += 1i64; }
    i += 1i64;
  }
  if (i &lt; size &amp;&amp; byte(i) == 34) { emit(key, eq, value, i, true) } else { invalid() }
}</code></pre></td>
<td valign="top"><pre><code>def multipart_parameter(start, size, byte, done, invalid, emit) do
  i = start
  i = multipart_parameter_loop(i, size, byte)
  if (i &gt;= size) do
    done
  else
    key = i
    i = temper_wrap((i + 1), 64)
    i = multipart_parameter_loop_2(i, size, byte)
    if (i === size) do
      emit.(key, i, i, i, false)
    else
      eq = i
      i = temper_wrap((i + 1), 64)
      if ((i === size) or (not (byte.(i) === 34))) do
        emit.(key, eq, i, multipart_token_end(i, size, byte), false)
      else
        i = temper_wrap((i + 1), 64)
        value = i
        i = multipart_parameter_loop_3(i, size, byte)
        if ((i &lt; size) and (byte.(i) === 34)) do
          emit.(key, eq, value, i, true)
        else
          invalid.()
        end
      end
    end
  end
end

defp multipart_parameter_loop(i, size, byte) when i &lt; size do
  if multipart_separator(byte.(i)) do
    i = temper_wrap((i + 1), 64)
    multipart_parameter_loop(i, size, byte)
  else
    i
  end
end

defp multipart_parameter_loop(i, _, _), do: i

defp multipart_parameter_loop_2(i, size, byte) when i &lt; size do
  if (not (byte.(i) === 61)) do
    i = temper_wrap((i + 1), 64)
    multipart_parameter_loop_2(i, size, byte)
  else
    i
  end
end

defp multipart_parameter_loop_2(i, _, _), do: i

defp multipart_parameter_loop_3(i, size, byte) when i &lt; size do
  if ((not (byte.(i) === 34)) and (not (byte.(i) === 13))) do
    i = if((byte.(i) === 92), do: temper_wrap((i + 1), 64), else: i)
    i = temper_wrap((i + 1), 64)
    multipart_parameter_loop_3(i, size, byte)
  else
    i
  end
end

defp multipart_parameter_loop_3(i, _, _), do: i</code></pre></td>
</tr>
</table>

## Cookie segments

[Source](src/cookies.temper) · Whitespace and delimiter checks run after the byte bound. The trailing scan also uses a fixed bound.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>let cookieSegment(cookies: Map&lt;String, String&gt;, part: String): Map&lt;String, String&gt; {
  var i = String.begin;
  while (part.hasIndex(i) &amp;&amp; (part[i] == 32 || part[i] == 9)) {
    i = part.next(i);
  }
  let start = i;
  while (part.hasIndex(i) &amp;&amp; part[i] != char'=') {
    let c = part[i];
    if (c == 32 || (c &gt;= 9 &amp;&amp; c &lt;= 13)) { return cookies; }
    i = part.next(i);
  }
  if (!part.hasIndex(i)) { return cookies; }
  let key = part.slice(start, i);
  if (key.isEmpty || cookies.has(key)) { return cookies; }
  i = part.next(i);
  let valueStart = i;
  var end = i;
  while (part.hasIndex(i)) {
    let c = part[i];
    if (c &gt;= 9 &amp;&amp; c &lt;= 13) { return cookies; }
    i = part.next(i);
    if (c != 32) { end = i; }
  }
  setEntry&lt;String, String&gt;(cookies, key, part.slice(valueStart, end))
}</code></pre></td>
<td valign="top"><pre><code>defp cookie_segment(cookies, part) do
  i = 0
  i = cookie_segment_loop(i, part, byte_size(part))
  start = i
  i = cookie_segment_loop_2(i, part, cookies, byte_size(part))
  if (not (byte_size(part) &gt; i)) do
    cookies
  else
    key = temper_slice(part, start, i)
    if ((key === "") or Map.has_key?(cookies, key)) do
      cookies
    else
      i = temper_step(part, i, 1)
      value_start = i
      end_ = i
      {_, end_} = cookie_segment_loop_3({i, end_}, part, cookies, byte_size(part))
      set_entry(cookies, key, temper_slice(part, value_start, end_))
    end
  end
catch
  {:temper_return, temper_result} -&gt; temper_result
end

defp cookie_segment_loop(i, part, byte_count) when i &lt; byte_count do
  if ((temper_get(part, i) === 32) or (temper_get(part, i) === 9)) do
    i = temper_step(part, i, 1)
    cookie_segment_loop(i, part, byte_count)
  else
    i
  end
end

defp cookie_segment_loop(i, _, _), do: i

defp cookie_segment_loop_2(i, part, cookies, byte_count_2) when i &lt; byte_count_2 do
  if (not (temper_get(part, i) === 61)) do
    c = temper_get(part, i)
    if ((c === 32) or ((c &gt;= 9) and (c &lt;= 13))) do
      throw({:temper_return, cookies})
    end
    i = temper_step(part, i, 1)
    cookie_segment_loop_2(i, part, cookies, byte_count_2)
  else
    i
  end
end

defp cookie_segment_loop_2(i, _, _, _), do: i

defp cookie_segment_loop_3({i, end_}, part, cookies, byte_count_3) when i &lt; byte_count_3 do
  c = temper_get(part, i)
  if ((c &gt;= 9) and (c &lt;= 13)) do
    throw({:temper_return, cookies})
  end
  i = temper_step(part, i, 1)
  end_ = if(not (c === 32), do: i, else: end_)
  cookie_segment_loop_3({i, end_}, part, cookies, byte_count_3)
end

defp cookie_segment_loop_3(bindings, _, _, _), do: bindings</code></pre></td>
</tr>
</table>

## Media parameters

[Source](src/media.temper) · The equals sign check stays in the body. An invalid key can still return early.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>let addParam(fields: Map&lt;String, String&gt;, raw: String): Map&lt;String, String&gt; {
  let part = stripSpaces(raw);
  var i = String.begin;
  while (part.hasIndex(i) &amp;&amp; part[i] != 61) {
    let c = part[i];
    if (special(c) || c == 32) { return fields; }
    i = part.next(i);
  }
  if (!part.hasIndex(i)) { return fields; }
  let key = lowerAscii(part.slice(String.begin, i));
  if (key.isEmpty || fields.has(key)) { return fields; }
  let value = token(part.slice(part.next(i), part.end));
  if (value == null) { return fields; }
  setEntry&lt;String, String&gt;(fields, key, value)
}</code></pre></td>
<td valign="top"><pre><code>defp add_param(fields, raw) do
  part = strip_spaces(raw)
  i = 0
  i = add_param_loop(i, part, fields, byte_size(part))
  if (not (byte_size(part) &gt; i)) do
    fields
  else
    key = lower_ascii(temper_slice(part, 0, i))
    if ((key === "") or Map.has_key?(fields, key)) do
      fields
    else
      value = token(temper_slice(part, temper_step(part, i, 1), byte_size(part)))
      if is_nil(value) do
        fields
      else
        set_entry(fields, key, value)
      end
    end
  end
catch
  {:temper_return, temper_result} -&gt; temper_result
end

defp add_param_loop(i, part, fields, byte_count) when i &lt; byte_count do
  if (not (temper_get(part, i) === 61)) do
    c = temper_get(part, i)
    if (special(c) or (c === 32)) do
      throw({:temper_return, fields})
    end
    i = temper_step(part, i, 1)
    add_param_loop(i, part, fields, byte_count)
  else
    i
  end
end

defp add_param_loop(i, _, _, _), do: i</code></pre></td>
</tr>
</table>

## Media types

[Source](src/media.temper) · The media character classifier runs only for valid positions.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let mediaType&lt;T&gt;(
  raw: String, wildcards: Boolean, invalid: T,
  accept: fn (String, String, Map&lt;String, String&gt;): T,
): T {
  let text = stripSpaces(raw);
  var i = String.begin;
  if (text.hasIndex(i) &amp;&amp; text[i] == 42) {
    i = text.next(i);
  } else {
    while (text.hasIndex(i) &amp;&amp; mediaChar(text[i])) { i = text.next(i); }
  }
  let major = text.slice(String.begin, i);
  if (major.isEmpty || !text.hasIndex(i) || text[i] != 47) { return invalid; }
  i = text.next(i);
  let start = i;
  if (text.hasIndex(i) &amp;&amp; text[i] == 42) {
    if (!wildcards) { return invalid; }
    i = text.next(i);
  } else {
    if (major == "*") { return invalid; }
    while (text.hasIndex(i)) {
      let c = text[i];
      if (!(mediaChar(c) || c == 46 || c == 43 || c == 95)) { break; }
      i = text.next(i);
    }
  }
  let minor = text.slice(start, i);
  let tail = stripSpaces(text.slice(i, text.end));
  if (!tail.isEmpty &amp;&amp; tail[String.begin] != 59) { return invalid; }
  let rest = if (tail.isEmpty) { "" } else { tail.slice(tail.next(String.begin), tail.end) };
  accept(lowerAscii(major), lowerAscii(minor), params(rest))
}</code></pre></td>
<td valign="top"><pre><code>def media_type(raw, wildcards, invalid, accept) do
  text = strip_spaces(raw)
  i = 0
  i = if ((byte_size(text) &gt; i) and (temper_get(text, i) === 42)) do
    i = temper_step(text, i, 1)
    i
  else
    i = media_type_loop(i, text, byte_size(text))
    i
  end
  major = temper_slice(text, 0, i)
  if ((major === "") or ((not (byte_size(text) &gt; i)) or (not (temper_get(text, i) === 47)))) do
    invalid
  else
    i = temper_step(text, i, 1)
    start = i
    i = if ((byte_size(text) &gt; i) and (temper_get(text, i) === 42)) do
      if (not wildcards) do
        throw({:temper_return, invalid})
      end
      i = temper_step(text, i, 1)
      i
    else
      if (major === "*") do
        throw({:temper_return, invalid})
      end
      i = media_type_loop_2(i, text, byte_size(text))
      i
    end
    minor = temper_slice(text, start, i)
    tail = strip_spaces(temper_slice(text, i, byte_size(text)))
    if ((not (tail === "")) and (not (temper_get(tail, 0) === 59))) do
      invalid
    else
      rest = if((tail === ""), do: "", else: temper_slice(tail, temper_step(tail, 0, 1), byte_size(tail)))
      accept.(lower_ascii(major), lower_ascii(minor), params(rest))
    end
  end
catch
  {:temper_return, temper_result} -&gt; temper_result
end

defp media_type_loop(i, text, byte_count) when i &lt; byte_count do
  if media_char(temper_get(text, i)) do
    i = temper_step(text, i, 1)
    media_type_loop(i, text, byte_count)
  else
    i
  end
end

defp media_type_loop(i, _, _), do: i

defp media_type_loop_2(i, text, byte_count_2) when i &lt; byte_count_2 do
  c = temper_get(text, i)
  if (not (media_char(c) or ((c === 46) or ((c === 43) or (c === 95))))) do
    i
  else
    i = temper_step(text, i, 1)
    media_type_loop_2(i, text, byte_count_2)
  end
end

defp media_type_loop_2(i, _, _), do: i</code></pre></td>
</tr>
</table>

## Route segments

[Source](src/routes.temper) · The guard checks the cursor before calling the route classifier.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let routeSegment&lt;T&gt;(
  text: String, last: Boolean, literal: T,
  capture: fn (String, String, String, Boolean): T,
  invalid: fn (String, String, Boolean): T,
): T {
  let colon = text.indexOf(":") as StringIndex orelse text.end;
  let star = text.indexOf("*") as StringIndex orelse text.end;
  let marker = if (colon &lt; star) { colon } else { star };
  if (marker == text.end) { return literal; }
  let start = text.next(marker);
  if (text.indexOf(":", start) is StringIndex || text.indexOf("*", start) is StringIndex) {
    return invalid("only one dynamic entry (:var or *glob) per path segment is allowed, got: ", text, true);
  }
  if (!text.hasIndex(start) || !routeInitial(text[start])) {
    return invalid("invalid dynamic path. The characters : and * must be immediately followed by lowercase letters or underscore, got: :", text.slice(start, text.end), false);
  }
  var stop = text.next(start);
  while (text.hasIndex(stop) &amp;&amp; routeContinuation(text[stop])) {
    stop = text.next(stop);
  }
  let glob = marker == star;
  if (glob &amp;&amp; stop != text.end) {
    return invalid("globs (*var) cannot be followed by suffixes, got: ", text, true);
  }
  if (glob &amp;&amp; !last) {
    return invalid("globs (*var) must always be in the last path, got glob in: ", text, true);
  }
  capture(text.slice(String.begin, marker), text.slice(start, stop), text.slice(stop, text.end), glob)
}</code></pre></td>
<td valign="top"><pre><code>def route_segment(text, last, literal, capture, invalid) do
  colon = case :binary.match(text, ":") do
    {temper_result, _} -&gt; temper_result
    :nomatch -&gt; byte_size(text)
  end
  star = case :binary.match(text, "*") do
    {temper_result, _} -&gt; temper_result
    :nomatch -&gt; byte_size(text)
  end
  marker = if((temper_compare(colon, star) &lt; 0), do: colon, else: star)
  if (marker === byte_size(text)) do
    literal
  else
    start = temper_step(text, marker, 1)
    cond do
      ((temper_search(text, ":", start) &gt;= 0) or (temper_search(text, "*", start) &gt;= 0)) -&gt;
        invalid.("only one dynamic entry (:var or *glob) per path segment is allowed, got: ", text, true)
      ((not (byte_size(text) &gt; start)) or (not route_initial(temper_get(text, start)))) -&gt;
        invalid.("invalid dynamic path. The characters : and * must be immediately followed by lowercase letters or underscore, got: :", temper_slice(text, start, byte_size(text)), false)
      true -&gt;
        stop = temper_step(text, start, 1)
        stop = route_segment_loop(stop, text, byte_size(text))
        glob = (marker === star)
        cond do
          (glob and (not (stop === byte_size(text)))) -&gt;
            invalid.("globs (*var) cannot be followed by suffixes, got: ", text, true)
          (glob and (not last)) -&gt;
            invalid.("globs (*var) must always be in the last path, got glob in: ", text, true)
          true -&gt;
            capture.(temper_slice(text, 0, marker), temper_slice(text, start, stop), temper_slice(text, stop, byte_size(text)), glob)
        end
    end
  end
end

defp route_segment_loop(stop, text, byte_count) when stop &lt; byte_count do
  if route_continuation(temper_get(text, stop)) do
    stop = temper_step(text, stop, 1)
    route_segment_loop(stop, text, byte_count)
  else
    stop
  end
end

defp route_segment_loop(stop, _, _), do: stop</code></pre></td>
</tr>
</table>

## Revision reads

[Source](src/profile.test.temper) · A failed iteration returns the partial result without re-running the predicate.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>let readRevisions(inputs: List&lt;String&gt;, initial: Int64): Pair&lt;Int, Int64&gt; {
  var accepted = 0;
  var revision = initial;
  let count = do {
    while (accepted &lt; inputs.length) {
      revision = profileRevision(inputs[accepted]);
      accepted = accepted + 1;
    }
    accepted
  } orelse accepted;
  new Pair(count, revision)
}</code></pre></td>
<td valign="top"><pre><code>defp read_revisions(inputs, initial) do
  accepted = 0
  revision = initial
  running = true
  {running, revision, accepted} = read_revisions_loop({running, revision, accepted}, inputs)
  attempt = if is_nil(running) do
    nil
  else
    accepted
  end
  recovered = if(is_nil(attempt), do: accepted, else: attempt)
  {recovered, revision}
end

defp read_revisions_loop({running, revision, accepted}, inputs) when not is_nil(running) do
  running = (try do (accepted &lt; length(inputs)) catch :temper_bubble -&gt; nil end)
  if running do
    step = (try do Temper.Middleware.profile_revision(temper_at(inputs, accepted)) catch :temper_bubble -&gt; nil end)
    {running, revision, accepted} = if is_nil(step) do
      {nil, revision, accepted}
    else
      revision = step
      {running, revision, temper_wrap((accepted + 1), 32)}
    end
    read_revisions_loop({running, revision, accepted}, inputs)
  else
    {running, revision, accepted}
  end
end

defp read_revisions_loop(bindings, _), do: bindings</code></pre></td>
</tr>
</table>

## Revision batches

[Source](src/profile.test.temper) · Both loops guard on their own failure flag. The parser and the labelled jumps remain in the body.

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

## Status order

[Source](src/middleware.test.temper) · The caller computes the fixed list length once. Each iteration still runs its assertion.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>test("standard HTTP statuses are ordered and distinct") {
  let codes = statuses();
  assert(codes.length == 63);
  assert(codes[0].key == 100);
  assert(codes[4].value == "OK");
  var i = 1;
  while (i &lt; codes.length) {
    assert(codes[i - 1].key &lt; codes[i].key);
    i += 1;
  }
  assert(codes[i - 1].key == 511);
}</code></pre></td>
<td valign="top"><pre><code>test "standard HTTP statuses are ordered and distinct" do
  Checks.run(fn test, state -&gt;
    codes = Temper.Middleware.statuses()
    actual = length(codes)
    expected = 63
    {_, state} = Checks.assert_soft(state, test, (actual === expected), fn state -&gt;
      {"expected codes.length == (#{expected}) not (#{actual})", state}
    end)
    text = temper_at(codes, 0)
    actual2 = elem(text, 0)
    expected2 = 100
    {_, state} = Checks.assert_soft(state, test, (actual2 === expected2), fn state -&gt;
      {"expected codes[0].key == (#{expected2}) not (#{actual2})", state}
    end)
    text_2 = temper_at(codes, 4)
    actual3 = elem(text_2, 1)
    expected3 = "OK"
    {_, state} = Checks.assert_soft(state, test, (actual3 === expected3), fn state -&gt;
      {"expected codes[4].value == (#{expected3}) not (#{actual3})", state}
    end)
    i = 1
    {i, state} = test_loop_5({i, state}, codes, test, length(codes))
    text_5 = temper_at(codes, temper_wrap((i - 1), 32))
    actual4 = elem(text_5, 0)
    expected4 = 511
    {_, state} = Checks.assert_soft(state, test, (actual4 === expected4), fn state -&gt;
      {"expected codes[i - 1].key == (#{expected4}) not (#{actual4})", state}
    end)
    {nil, state}
  end)
end

defp test_loop_5({i, state}, codes, test, item_count) when i &lt; item_count do
  text_3 = temper_at(codes, temper_wrap((i - 1), 32))
  text_4 = temper_at(codes, i)
  {_, state} = Checks.assert_soft(state, test, (elem(text_3, 0) &lt; elem(text_4, 0)), fn state -&gt;
    {"expected codes[i - 1].key &lt; codes[i].key", state}
  end)
  i = temper_wrap((i + 1), 32)
  test_loop_5({i, state}, codes, test, item_count)
end

defp test_loop_5(bindings, _, _, _), do: bindings</code></pre></td>
</tr>
</table>

## Cipher order

[Source](src/ssl.test.temper) · The for-loop also passes the list length as an invariant argument.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>test("Plug profile order keeps the strong entries first") {
  let strong = sslCiphers(false);
  let compatible = sslCiphers(true);
  assert(strong.length == 6);
  assert(compatible.length == 16);
  for (var i = 0; i &lt; strong.length; i += 1) {
    assert(strong[i] == compatible[i]);
  }
}</code></pre></td>
<td valign="top"><pre><code>test "Plug profile order keeps the strong entries first" do
  Checks.run(fn test, state -&gt;
    strong = Temper.Middleware.ssl_ciphers(false)
    compatible = Temper.Middleware.ssl_ciphers(true)
    actual = length(strong)
    expected = 6
    {_, state} = Checks.assert_soft(state, test, (actual === expected), fn state -&gt;
      {"expected strong.length == (#{expected}) not (#{actual})", state}
    end)
    actual2 = length(compatible)
    expected2 = 16
    {_, state} = Checks.assert_soft(state, test, (actual2 === expected2), fn state -&gt;
      {"expected compatible.length == (#{expected2}) not (#{actual2})", state}
    end)
    i = 0
    {_, state} = test_loop_18({i, state}, strong, compatible, test, length(strong))
    {nil, state}
  end)
end

defp test_loop_18({i, state}, strong, compatible, test, item_count) when i &lt; item_count do
  actual3 = temper_at(strong, i)
  expected3 = temper_at(compatible, i)
  {_, state} = Checks.assert_soft(state, test, (actual3 === expected3), fn state -&gt;
    {"expected strong[i] == (#{expected3}) not (#{actual3})", state}
  end)
  i = temper_wrap((i + 1), 32)
  test_loop_18({i, state}, strong, compatible, test, item_count)
end

defp test_loop_18(bindings, _, _, _, _), do: bindings</code></pre></td>
</tr>
</table>

## Response stream

[Source](src/stream.temper) · The streaming decision is a callback. It must run before requesting a chunk. The generated coroutine has an unconditional loop, so it needs no guard.

<table>
<tr><th>Temper</th><th>Generated Elixir</th></tr>
<tr>
<td valign="top"><pre><code>export let streamResponse&lt;T, R&gt;(
  count: Int, produce: fn (Int): T, initial: R,
  write: fn (R, T): R, accepted: fn (R): Boolean,
): R {
  let source: SafeGenerator&lt;T&gt; = chunkSource { (): GeneratorResult&lt;T&gt; extends GeneratorFn =&gt;
    for (var i = 0; i &lt; count; i += 1) {
      yield(produce(i));
    }
  };
  var current = initial;
  while (accepted(current)) {
    let step = source.nextSafe();
    if (step is ValueResult&lt;T&gt;) {
      current = write(current, step.value);
    } else {
      break;
    }
  }
  current
}</code></pre></td>
<td valign="top"><pre><code>def stream_response(state, count, produce, initial, write, accepted) do
  handler = fn  -&gt;
    state = %{}
    case_index = make_ref()
    state = Map.put(state, case_index, 0)
    i = make_ref()
    state = Map.put(state, i, 0)
    handler = fn _, state -&gt;
      try do
        state = converted_coroutine_loop(state, case_index, i, count, produce)
        {nil, state}
      catch
        {:temper_return, temper_result} -&gt; temper_result
      end
    end
    {handler, state}
  end
  source = chunk_source(handler)
  current = initial
  stream_response_loop({current, state}, accepted, source, write)
end

defp stream_response_loop({current, state}, accepted, source, write) do
  result = accepted.(current)
  if result do
    {step, state} = temper_next_safe(state, source)
    if match?({:value, _}, step) do
      current = write.(current, elem(step, 1))
      stream_response_loop({current, state}, accepted, source, write)
    else
      {current, state}
    end
  else
    {current, state}
  end
end

defp converted_coroutine_loop(state, case_index, i, count, produce) do
  case_index_local = Map.fetch!(state, case_index)
  state = %{state | case_index =&gt; -1}
  state = if (case_index_local === 0) do
    state = %{state | i =&gt; 0}
    state = %{state | case_index =&gt; 1}
    state
  else
    if (case_index_local === 1) do
      result = Map.fetch!(state, i)
      if (result &lt; count) do
        state = %{state | case_index =&gt; 2}
        state
      else
        state = %{state | case_index =&gt; -1}
        state
      end
    else
      if (case_index_local === 2) do
        state = %{state | case_index =&gt; 3}
        result_2 = Map.fetch!(state, i)
        result_3 = produce.(result_2)
        throw({:temper_return, {{:value, result_3}, state}})
      else
        if (case_index_local === 3) do
          result_4 = Map.fetch!(state, i)
          state = %{state | i =&gt; temper_wrap((result_4 + 1), 32)}
          state = %{state | case_index =&gt; 1}
          state
        else
          throw({:temper_return, {:done, state}})
        end
      end
    end
  end
  converted_coroutine_loop(state, case_index, i, count, produce)
end</code></pre></td>
</tr>
</table>
