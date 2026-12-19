# Plug interoperability

The example targets [Plug 1.18.1](https://github.com/elixir-plug/plug/tree/v1.18.1).
The code under `src` runs with either the Temper interpreter or the Elixir
backend. From this directory, run the following with the experimental
Tempest CLI, Elixir, Mix and Hex installed.

```sh
temper test -w . -b interp -b elixir -v
elixir compare.exs
```

The second command installs Plug 1.18.1 with Mix when Plug is absent from
the code path. It needs network access on the first run. The generated
library itself has no Plug dependency. The script also works in a project
that has already loaded and configured Plug 1.18.1.

| Plug reference | Temper code | Elixir boundary |
| --- | --- | --- |
| Plug.Head | head | Preserve every connection field except method |
| Plug.MethodOverride | methodOverride | Extract a binary _method from fetched body parameters |
| Plug.Conn.request_url | requestUrl | Project the scheme, host, port, path and query |
| Plug.HTML.html_escape | htmlEscape | Return UTF-8 text |
| Plug.Conn.Utils.token | token | Convert null to false and preserve empty strings |
| Plug.Conn.Utils.list | list | Return an ordered list of strings |

The adapters in `adapters.ex` implement the real Plug callbacks. The two
pipelines in `compare.exs` share Plug.Builder, the form parser and a final
response step. HEAD reaches that step as GET, while the adapter suppresses
the response body. Tests compare full connections separately from response
tuples, which contain request-specific adapter state.

The comparison exercises all ASCII pairs for escaping and both quoted and
unquoted tokens, mixed Unicode, raw URL queries and 1,000 header lists.
It checks behavior on these inputs. It does not establish binary equality
or cover arbitrary non-UTF-8 data. Temper strings contain valid Unicode.
HTML escaping currently builds a string, and the iodata API remains open.

## Remaining work

1. Move the handwritten boundary into compiler-supported foreign struct
   and behaviour bindings. Preserve unknown fields and host atom values.
2. Add ordered header pairs, maps, binary data and iodata. Extend callbacks
   to safely carry state and model response lifecycle errors.
3. Port request and response operations, then compose pipelines with halt
   and before-send callbacks. Test each transition against the host adapter.
4. Expand to routing, body readers, multipart parsing, sessions and the
   remaining library modules. Keep using established host cryptographic
   libraries for signing and encryption.
