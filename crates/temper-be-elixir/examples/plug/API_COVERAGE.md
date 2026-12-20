# Plug 1.18.1 export coverage

58 matching modules, 1 partial, 1 absent.
Generated peers expose 358 of 362 upstream exports across 60 modules.

Each match requires the same function or macro kind, name and arity.
Counts include deprecated exports and struct constructors. They do not measure
type contracts, implementation ownership, behavior or BEAM equality.
Only peers in the generated Mix application count, even when Plug is loaded.

| Upstream module | Status | Matched | Missing | Extra |
| --- | --- | ---: | --- | --- |
| `Inspect.Plug.Conn` | Absent | 0/2 | Entire module | — |
| `Plug` | Match | 3/3 | — | — |
| `Plug.Adapters.Cowboy` | Match | 8/8 | — | — |
| `Plug.Adapters.Test.Conn` | Match | 14/14 | — | — |
| `Plug.Application` | Match | 2/2 | — | — |
| `Plug.BadRequestError` | Match | 4/4 | — | — |
| `Plug.BasicAuth` | Match | 6/6 | — | — |
| `Plug.Builder` | Match | 7/7 | — | — |
| `Plug.CSRFProtection` | Match | 9/9 | — | — |
| `Plug.CSRFProtection.InvalidCSRFTokenError` | Match | 4/4 | — | — |
| `Plug.CSRFProtection.InvalidCrossOriginRequestError` | Match | 4/4 | — | — |
| `Plug.Conn` | Partial | 70/72 | `__struct__/0`, `__struct__/1` | — |
| `Plug.Conn.Adapter` | Match | 1/1 | — | — |
| `Plug.Conn.AlreadySentError` | Match | 4/4 | — | — |
| `Plug.Conn.CookieOverflowError` | Match | 4/4 | — | — |
| `Plug.Conn.Cookies` | Match | 3/3 | — | — |
| `Plug.Conn.InvalidHeaderError` | Match | 4/4 | — | — |
| `Plug.Conn.InvalidQueryError` | Match | 4/4 | — | — |
| `Plug.Conn.NotSentError` | Match | 4/4 | — | — |
| `Plug.Conn.Query` | Match | 11/11 | — | — |
| `Plug.Conn.Status` | Match | 3/3 | — | — |
| `Plug.Conn.Unfetched` | Match | 6/6 | — | — |
| `Plug.Conn.Utils` | Match | 6/6 | — | — |
| `Plug.Conn.WrapperError` | Match | 7/7 | — | — |
| `Plug.Debugger` | Match | 7/7 | — | — |
| `Plug.ErrorHandler` | Match | 3/3 | — | — |
| `Plug.Exception` | Match | 5/5 | — | — |
| `Plug.Exception.Any` | Match | 3/3 | — | — |
| `Plug.HTML` | Match | 2/2 | — | — |
| `Plug.Head` | Match | 2/2 | — | — |
| `Plug.Logger` | Match | 2/2 | — | — |
| `Plug.MIME` | Match | 4/4 | — | — |
| `Plug.MethodOverride` | Match | 2/2 | — | — |
| `Plug.Parsers` | Match | 2/2 | — | — |
| `Plug.Parsers.BadEncodingError` | Match | 4/4 | — | — |
| `Plug.Parsers.JSON` | Match | 2/2 | — | — |
| `Plug.Parsers.MULTIPART` | Match | 3/3 | — | — |
| `Plug.Parsers.ParseError` | Match | 4/4 | — | — |
| `Plug.Parsers.RequestTooLargeError` | Match | 4/4 | — | — |
| `Plug.Parsers.URLENCODED` | Match | 2/2 | — | — |
| `Plug.Parsers.UnsupportedMediaTypeError` | Match | 4/4 | — | — |
| `Plug.RequestId` | Match | 2/2 | — | — |
| `Plug.RewriteOn` | Match | 2/2 | — | — |
| `Plug.Router` | Match | 23/23 | — | — |
| `Plug.Router.InvalidSpecError` | Match | 4/4 | — | — |
| `Plug.Router.MalformedURIError` | Match | 4/4 | — | — |
| `Plug.Router.Utils` | Match | 11/11 | — | — |
| `Plug.SSL` | Match | 3/3 | — | — |
| `Plug.Session` | Match | 2/2 | — | — |
| `Plug.Session.COOKIE` | Match | 4/4 | — | — |
| `Plug.Session.ETS` | Match | 4/4 | — | — |
| `Plug.Session.Store` | Match | 1/1 | — | — |
| `Plug.Static` | Match | 2/2 | — | — |
| `Plug.Static.InvalidPathError` | Match | 4/4 | — | — |
| `Plug.Telemetry` | Match | 2/2 | — | — |
| `Plug.Test` | Match | 15/15 | — | — |
| `Plug.TimeoutError` | Match | 4/4 | — | — |
| `Plug.Upload` | Match | 14/14 | — | — |
| `Plug.UploadError` | Match | 4/4 | — | — |
| `:plug_multipart` | Match | 10/10 | — | — |

Additional generated Plug modules are absent.

## Behaviour callbacks

23 of 23 callbacks match by name, arity and required or optional status.
The separate contract tests compare the compiled callback typespecs.

| Upstream module | Matched | Missing | Extra |
| --- | ---: | --- | --- |
| `Plug` | 2/2 | — | — |
| `Plug.Conn.Adapter` | 12/12 | — | — |
| `Plug.ErrorHandler` | 1/1 | — | — |
| `Plug.Exception` | 2/2 | — | — |
| `Plug.Parsers` | 2/2 | — | — |
| `Plug.Session.Store` | 4/4 | — | — |

## Function specs

100 of 101 upstream exports with specs have generated specs.
This counts name and arity only, including Erlang multipart functions.
The separate contract tests compare all upstream clauses, arguments and results.

| Upstream module | Matched | Missing | Extra |
| --- | ---: | --- | --- |
| `Inspect.Plug.Conn` | 0/1 | `__impl__/1` | — |
| `Plug` | 2/2 | — | — |
| `Plug.Adapters.Test.Conn` | 0/0 | — | `conn/4` |
| `Plug.BasicAuth` | 4/4 | — | — |
| `Plug.Builder` | 1/1 | — | — |
| `Plug.CSRFProtection` | 0/0 | — | `call/2`, `delete_csrf_token/0`, `dump_state/0`, `dump_state_from_session/1`, `get_csrf_token/0`, `get_csrf_token_for/1`, `init/1`, `load_state/2`, `valid_state_and_csrf_token?/2` |
| `Plug.Conn` | 51/51 | — | `request_url/1` |
| `Plug.Conn.Adapter` | 0/0 | — | `conn/5` |
| `Plug.Conn.Cookies` | 0/0 | — | `decode/1` |
| `Plug.Conn.Query` | 5/5 | — | — |
| `Plug.Conn.Status` | 3/3 | — | — |
| `Plug.Conn.Utils` | 6/6 | — | — |
| `Plug.Debugger` | 0/0 | — | `get_mfa/1` |
| `Plug.Exception` | 5/5 | — | — |
| `Plug.Exception.Any` | 1/1 | — | — |
| `Plug.HTML` | 2/2 | — | — |
| `Plug.MIME` | 0/0 | — | `valid?/1` |
| `Plug.Router` | 1/1 | — | — |
| `Plug.SSL` | 1/1 | — | — |
| `Plug.Session.Store` | 0/0 | — | `get/1` |
| `Plug.Test` | 5/5 | — | — |
| `Plug.Upload` | 3/3 | — | — |
| `:plug_multipart` | 10/10 | — | — |

## Upstream Plug references

17 direct imports and 17 behaviour declarations refer to upstream Plug.
Counts use the import and attribute tables of each generated BEAM.
They exclude dynamic dispatch, quoted macros, type references and struct tags.

| Generated module | Direct imports | Behaviours |
| --- | --- | --- |
| `Temper.Plug.Adapters.Test.Conn` | — | `Plug.Conn.Adapter` |
| `Temper.Plug.CSRFProtection` | — | `Plug` |
| `Temper.Plug.Conn` | `Plug.Conn.AlreadySentError.exception/1`, `Plug.Conn.CookieOverflowError.exception/1`, `Plug.Conn.InvalidHeaderError.exception/1`, `Plug.Conn.InvalidQueryError.exception/1` | — |
| `Temper.Plug.Exception.Any` | `Plug.Exception.impl_for/1` | — |
| `Temper.Plug.Head` | — | `Plug` |
| `Temper.Plug.Logger` | — | `Plug` |
| `Temper.Plug.MethodOverride` | — | `Plug` |
| `Temper.Plug.Parsers` | `Plug.Parsers.RequestTooLargeError.exception/1`, `Plug.Parsers.UnsupportedMediaTypeError.exception/1` | `Plug` |
| `Temper.Plug.Parsers.JSON` | `Plug.BadRequestError.exception/1`, `Plug.Parsers.ParseError.exception/1`, `Plug.TimeoutError.exception/1` | `Plug.Parsers` |
| `Temper.Plug.Parsers.MULTIPART` | `Plug.Parsers.ParseError.exception/1`, `Plug.UploadError.exception/1` | `Plug.Parsers` |
| `Temper.Plug.Parsers.URLENCODED` | `Plug.BadRequestError.exception/1`, `Plug.TimeoutError.exception/1` | `Plug.Parsers` |
| `Temper.Plug.RequestId` | — | `Plug` |
| `Temper.Plug.RewriteOn` | — | `Plug` |
| `Temper.Plug.Router.Utils` | `Plug.Router.InvalidSpecError.exception/1` | — |
| `Temper.Plug.SSL` | — | `Plug` |
| `Temper.Plug.Session` | — | `Plug` |
| `Temper.Plug.Session.COOKIE` | — | `Plug.Session.Store` |
| `Temper.Plug.Session.ETS` | — | `Plug.Session.Store` |
| `Temper.Plug.Static` | `Plug.Static.InvalidPathError.exception/1` | `Plug` |
| `Temper.Plug.Telemetry` | — | `Plug` |
| `Temper.Plug.Upload` | `Plug.UploadError.exception/1` | — |

Generated by `api_coverage.exs`. See [verification instructions](README.md#api-coverage).
