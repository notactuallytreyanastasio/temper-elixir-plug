# /// script
# requires-python = ">=3.11"
# ///
"""Reuse a generated cache entry across a scripted sequence of HTTP replies."""
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from net_conditional import CLIENT
from net_loopback import run_client

A, B = 'W/"one,1"', '"two"'
# path, expected If-None-Match, status, response tags, bytes, cached text, cached tag
ROWS = [
    ("/a", [], 200, [A], b"tea", "tea", A),
    ("/a", [A], 304, [], b"", "tea", A),
    ("/a", [A], 200, [B], b"ice", "ice", B),
    ("/a", [B], 304, [B], b"", "ice", B),
    ("/b", [], 200, [A], b"pie", "pie", A),
    ("/b", [A], 404, [B], b"gone", "gone", None),
    ("/b", [], 200, [A, B], b"two", "two", None),
    ("/b", [], 200, ['"a", "b"'], b"list", "list", None),
    ("/b", [], 200, ['"bad tag"'], b"bad", "bad", None),
    ("/b", [], 200, [], b"none", "none", None),
    ("/b", [], 200, [B], b"\xff", None, None),
    ("/b", [], 200, ['""'], b"", "", '""'),
    ("/b", ['""'], 304, [], b"", "", '""'),
]


class Cache(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        index = len(self.server.trace)
        self.server.trace.append((self.path, self.headers.get_all("If-None-Match", [])))
        if index >= len(ROWS):
            return self.send_error(500)
        _, _, status, tags, data, _, _ = ROWS[index]
        self.send_response(status)
        for tag in tags:
            self.send_header("eTaG", tag)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def check(root, backend):
    with HTTPServer(("127.0.0.1", 0), Cache) as server:
        server.trace = []
        base = f"http://127.0.0.1:{server.server_port}"
        source = CLIENT.read_text() + "\nasync { (): GeneratorResult<Empty> extends GeneratorFn =>\n"
        source += "  var old: CachedOrder? = null;\n"
        lines = []
        for path, _, status, _, _, text, tag in ROWS:
            lines.append(f"{status} [{text}] [{tag}]")
            source += f'''
  do {{
    let entry = await refreshOrder("{base}{path}", old);
    let body = entry.body ?? "None";
    let tag = entry.validator ?? "None";
    console.log("${{entry.status}} [${{body}}] [${{tag}}]");
    old = entry;
  }} orelse console.log("broken");
'''
        (root / "main.temper").write_text(source + "}\n")
        output = run_client(root, backend, server, "client")
        assert server.trace == [(r[0], r[1]) for r in ROWS], (backend, server.trace, output)
        assert output.splitlines() == lines, (backend, output)
        print(f"{backend}: {len(lines)} cache transitions")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "config.temper.md").write_text('    export let name = "client";\n')
        for backend in ("interp", "elixir"):
            check(root, backend)
