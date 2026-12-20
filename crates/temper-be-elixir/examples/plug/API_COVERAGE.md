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

29 of 101 upstream exports with specs have generated specs.
This counts name and arity only, including Erlang multipart functions.
It does not compare argument or return types.

| Upstream module | Matched | Missing | Extra |
| --- | ---: | --- | --- |
| `Inspect.Plug.Conn` | 0/1 | `__impl__/1` | — |
| `Plug` | 0/2 | `forward/4`, `run/3` | — |
| `Plug.Adapters.Test.Conn` | 0/0 | — | `conn/4` |
| `Plug.BasicAuth` | 0/4 | `basic_auth/2`, `encode_basic_auth/2`, `parse_basic_auth/1`, `request_basic_auth/2` | — |
| `Plug.Builder` | 1/1 | — | — |
| `Plug.CSRFProtection` | 0/0 | — | `call/2`, `delete_csrf_token/0`, `dump_state/0`, `dump_state_from_session/1`, `get_csrf_token/0`, `get_csrf_token_for/1`, `init/1`, `load_state/2`, `valid_state_and_csrf_token?/2` |
| `Plug.Conn` | 2/51 | `assign/3`, `chunk/2`, `clear_session/1`, `configure_session/2`, `delete_req_header/2`, `delete_resp_cookie/3`, `delete_resp_header/2`, `delete_session/2`, `fetch_cookies/2`, `fetch_query_params/2`, `fetch_session/2`, `get_cookies/1`, `get_http_protocol/1`, `get_peer_data/1`, `get_req_header/2`, `get_resp_cookies/1`, `get_resp_header/2`, `get_session/1`, `get_session/3`, `get_sock_data/1`, `get_ssl_data/1`, `halt/1`, `inform/3`, `inform!/3`, `merge_assigns/2`, `merge_private/2`, `merge_req_headers/2`, `merge_resp_headers/2`, `prepend_req_headers/2`, `prepend_resp_headers/2`, `put_private/3`, `put_req_header/3`, `put_resp_content_type/3`, `put_resp_cookie/4`, `put_resp_header/3`, `put_session/3`, `put_status/2`, `read_body/2`, `read_part_body/2`, `read_part_headers/2`, `register_before_send/2`, `resp/3`, `send_chunked/2`, `send_file/5`, `send_resp/1`, `send_resp/3`, `update_req_header/4`, `update_resp_header/4`, `upgrade_adapter/3` | — |
| `Plug.Conn.Adapter` | 0/0 | — | `conn/5` |
| `Plug.Conn.Query` | 0/5 | `decode/4`, `decode_done/2`, `decode_each/2`, `decode_init/0`, `encode/2` | — |
| `Plug.Conn.Status` | 3/3 | — | — |
| `Plug.Conn.Utils` | 0/6 | `content_type/1`, `list/1`, `media_type/1`, `params/1`, `token/1`, `validate_utf8!/3` | — |
| `Plug.Debugger` | 0/0 | — | `get_mfa/1` |
| `Plug.Exception` | 5/5 | — | — |
| `Plug.Exception.Any` | 1/1 | — | — |
| `Plug.HTML` | 2/2 | — | — |
| `Plug.MIME` | 0/0 | — | `valid?/1` |
| `Plug.Router` | 0/1 | `match_path/1` | — |
| `Plug.SSL` | 1/1 | — | — |
| `Plug.Session.Store` | 0/0 | — | `get/1` |
| `Plug.Test` | 4/5 | `conn/3` | — |
| `Plug.Upload` | 0/3 | `give_away/3`, `random_file/1`, `random_file!/1` | — |
| `:plug_multipart` | 10/10 | — | — |

Generated by `api_coverage.exs`. See [verification instructions](README.md#api-coverage).
