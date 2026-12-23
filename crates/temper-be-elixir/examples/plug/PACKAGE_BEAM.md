# Plug 1.18.1 package byte comparison

The [package check](compare_package.sh) compares the original module names
across two independent compilations of each package in each profile.
All 60 reference modules and their 362 public exports must be present.
CI uses Elixir 1.18.3 and OTP 27.
See [build settings and interpretation](README.md#whole-package-byte-comparison).

| Profile | Exact files | Equal after stripping | Equal Code chunks | Different LitT chunks |
| --- | ---: | ---: | ---: | ---: |
| Full | 0 | 0 | 19 | 34 |
| Lean | 18 | 19 | 19 | 34 |

Exact means identical bytes before any processing. The full build retains
Elixir documentation, debug information and source lines. The lean build
disables them during compilation. Matching Code chunks can still reference
different literal, atom and import tables.

## Changed chunks by module

| Module | Full build | Lean build |
| --- | --- | --- |
| `:plug_multipart` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Meta StrT Type | AtU8 Attr Code Dbgi ExCk ExpT FunT ImpT LitT LocT Meta StrT Type |
| `Inspect.Plug.Conn` | AtU8 Attr Code Dbgi Docs ExpT ImpT Line LocT | AtU8 Attr Code ExpT ImpT LocT |
| `Plug` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Adapters.Cowboy` | AtU8 Attr Code Dbgi Docs ExpT ImpT Line LitT LocT | AtU8 Attr Code ExpT ImpT LitT LocT |
| `Plug.Adapters.Test.Conn` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.Application` | Dbgi Docs Line | **Exact** |
| `Plug.BadRequestError` | Dbgi Docs Line | **Exact** |
| `Plug.BasicAuth` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT StrT | AtU8 Attr Code ExpT FunT ImpT LitT LocT StrT |
| `Plug.Builder` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.CSRFProtection` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.CSRFProtection.InvalidCSRFTokenError` | Dbgi Docs Line | **Exact** |
| `Plug.CSRFProtection.InvalidCrossOriginRequestError` | Dbgi Docs Line | **Exact** |
| `Plug.Conn` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Conn.Adapter` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT |
| `Plug.Conn.AlreadySentError` | Dbgi Docs Line | **Exact** |
| `Plug.Conn.CookieOverflowError` | Dbgi Docs Line | **Exact** |
| `Plug.Conn.Cookies` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Conn.InvalidHeaderError` | Dbgi Docs Line | **Exact** |
| `Plug.Conn.InvalidQueryError` | Dbgi Docs Line | **Exact** |
| `Plug.Conn.NotSentError` | Dbgi Docs Line | **Exact** |
| `Plug.Conn.Query` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Conn.Status` | Dbgi Docs Line | **Exact** |
| `Plug.Conn.Unfetched` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Conn.Utils` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Conn.WrapperError` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LocT | AtU8 Attr Code ExCk ExpT FunT ImpT LocT |
| `Plug.Debugger` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.ErrorHandler` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT | AtU8 Attr Code ExpT FunT ImpT LitT LocT |
| `Plug.Exception` | Dbgi Docs Line | Dbgi |
| `Plug.Exception.Any` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LocT | AtU8 Attr Code ExCk ExpT FunT ImpT LocT |
| `Plug.HTML` | AtU8 Attr Code Dbgi Docs ExCk ExpT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT ImpT LitT LocT Type |
| `Plug.Head` | Dbgi Docs Line | **Exact** |
| `Plug.Logger` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT Type |
| `Plug.MIME` | AtU8 Attr Code Dbgi Docs ExCk ExpT ImpT Line LocT | AtU8 Attr Code ExCk ExpT ImpT LocT |
| `Plug.MethodOverride` | AtU8 Attr Code Dbgi Docs ExCk ExpT ImpT Line LitT LocT | AtU8 Attr Code ExCk ExpT ImpT LitT LocT |
| `Plug.Parsers` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Parsers.BadEncodingError` | Dbgi Docs Line | **Exact** |
| `Plug.Parsers.JSON` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT |
| `Plug.Parsers.MULTIPART` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.Parsers.ParseError` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LocT StrT | AtU8 Attr Code ExCk ExpT FunT ImpT LocT StrT |
| `Plug.Parsers.RequestTooLargeError` | Dbgi Docs Line | **Exact** |
| `Plug.Parsers.URLENCODED` | AtU8 Attr Code Dbgi Docs ExpT ImpT Line LitT LocT | AtU8 Attr Code ExpT ImpT LitT LocT |
| `Plug.Parsers.UnsupportedMediaTypeError` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LocT StrT | AtU8 Attr Code ExCk ExpT FunT ImpT LocT StrT |
| `Plug.RequestId` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT Type |
| `Plug.RewriteOn` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.Router` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.Router.InvalidSpecError` | Dbgi Docs Line | **Exact** |
| `Plug.Router.MalformedURIError` | Dbgi Docs Line | **Exact** |
| `Plug.Router.Utils` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.SSL` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Session` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExpT FunT ImpT LitT LocT Type |
| `Plug.Session.COOKIE` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.Session.ETS` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.Session.Store` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LocT | AtU8 Attr Code ExpT FunT ImpT LocT |
| `Plug.Static` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.Static.InvalidPathError` | Dbgi Docs Line | **Exact** |
| `Plug.Telemetry` | AtU8 Attr Code Dbgi Docs ExpT FunT ImpT Line LitT LocT | AtU8 Attr Code ExpT FunT ImpT LitT LocT |
| `Plug.Test` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT Type |
| `Plug.TimeoutError` | Dbgi Docs Line | **Exact** |
| `Plug.Upload` | AtU8 Attr Code Dbgi Docs ExCk ExpT FunT ImpT Line LitT LocT StrT Type | AtU8 Attr Code ExCk ExpT FunT ImpT LitT LocT StrT Type |
| `Plug.UploadError` | Dbgi Docs Line | **Exact** |

## Additional generated modules

These modules also have to reproduce byte for byte between builds. They
have no upstream counterpart and are excluded from the 60 comparisons.

- `Temper.Middleware`
- `Temper.Middleware.AdapterAdvanced`
- `Temper.Middleware.AdapterRejected`
- `Temper.Middleware.Anniversary`
- `Temper.Middleware.ChunkAccepted`
- `Temper.Middleware.ChunkFailed`
- `Temper.Middleware.ChunkUpdated`
- `Temper.Middleware.PairDecoder`
- `Temper.Middleware.Profile`
- `Temper.Middleware.ProfileJsonAdapter`
- `Temper.Middleware.Subscription`
- `Temper.Middleware.SubscriptionJsonAdapter`
- `Temper.Middleware.UploadMeasure`
- `Temper.Middleware.UploadWindow`
- `Temper.Middleware.VersionedProfile`
- `Temper.Middleware.VersionedProfileJsonAdapter`
