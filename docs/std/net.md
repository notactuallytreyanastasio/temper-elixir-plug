# `std/net`: HTTP requests

```temper inert
let { NetRequest, NetResponse, getIfNoneMatch, postIfMatch, responseEtag } = import("std/net");
```

A small, best-effort HTTP client. `NetRequest` builds a request, and
only `send()` starts it, returning a promise of a `NetResponse`:

```temper inert
let { NetRequest } = import("std/net");

async { (): GeneratorResult<Empty> extends GeneratorFn =>
  let request = new NetRequest("https://example.com/api");
  request.post("""{"q": 1}""", "application/json");
  let response = await request.send() orelse panic();
  console.log("Status ${response.status.toString()}");
  let body = await response.bodyContent orelse panic();
  console.log(body ?? "no text");
}
```

| Member | What it does |
|---|---|
| `new NetRequest(url)` | A `GET` request for `url` |
| `post(content, mimeType)` | Makes it a `POST` with that textual body |
| `send()` | Sends it: a `Promise<NetResponse>`, broken if the backend can't |
| `NetResponse.status` | The HTTP status code |
| `NetResponse.contentType` | The body's content type, if any |
| `NetResponse.bodyContent` | A promise of the body's text, if it's textual |

Each backend connects these to its language's HTTP support; C++ needs
libcurl, and Lua needs LuaSocket.

### Conditional reads

On the interpreter and Elixir, `getIfNoneMatch(url, validator)` returns a
`Promise<NetResponse>`. Supply the complete If-None-Match value, including
quotes around an entity tag. The initial GET carries the field. Redirects
drop it. A 304 resolves with an empty body. The validator must be nonempty
printable ASCII. Invalid input and unsupported backends break the promise
without sending a request.

Use `responseEtag(response)` to read a validator for a later request to
the same URL. The interpreter and Elixir return the final response's
single ASCII entity tag, preserving quotes and the optional `W/` prefix.
Missing, duplicate or malformed fields and unsupported backends yield
`null`. Cache the body separately because a 304 carries no body text.

### Conditional writes

`postIfMatch(url, content, mimeType, validator)` sends a POST with the
supplied If-Match field and returns a `Promise<NetResponse>`. The same
backend and input restrictions as conditional reads apply. Pass a strong
ETag from a previous read to guard an edit. A 412 is a normal HTTP
response. If the connection fails before a reply, the server may
already have applied the write. The client never automatically repeats
the POST. Redirects to GET drop the body and validator. A 307 or 308
breaks the promise.

Source: [net.temper.md](../../lib/std/net/net.temper.md).
