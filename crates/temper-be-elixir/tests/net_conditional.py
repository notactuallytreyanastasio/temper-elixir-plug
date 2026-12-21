# /// script
# requires-python = ">=3.11"
# ///
"""Compare the interpreter and Elixir conditional GET on loopback."""
import json
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from net_loopback import run_client

CLIENT = Path(__file__).resolve().parents[1] / "examples/plug/net_client.temper"
TAG = '"order-v2"'


class Endpoint(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        values = self.headers.get_all("If-None-Match", [])
        self.server.trace.append((self.path, values))
        status = 302 if self.path == "/redirect" else 304 if values == [TAG] else 200
        data = "tea ☕".encode() if status == 200 else b""
        self.send_response(status)
        if status == 302:
            self.send_header("Location", "/next")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def check(root, backend):
    with HTTPServer(("127.0.0.1", 0), Endpoint) as server:
        server.trace = []
        base = f"http://127.0.0.1:{server.server_port}"
        source = CLIENT.read_text() + "\nasync { (): GeneratorResult<Empty> extends GeneratorFn =>\n"
        expected, lines = [], []
        for index, (path, tag, result) in enumerate([
            ("/order", TAG, "304 []"),
            ("/order", '"old"', "200 [tea ☕]"),
            ("/order", 'W/"old", "other"', "200 [tea ☕]"),
            ("/redirect", TAG, "200 [tea ☕]"),
            ("/invalid", "café", "broken"),
            ("/invalid", "", "broken"),
            ("/invalid", "bad\r\nX-Other: value", "broken"),
            ("/invalid", "bad\x00", "broken"),
            ("/order", TAG, "304 []"),
        ]):
            if result != "broken":
                expected.append((path, [tag]))
            if path == "/redirect":
                expected.append(("/next", []))
            lines.append(f"{index} {result}")
            literal = json.dumps(tag, ensure_ascii=False).replace(r"\u0000", r"\u{0}")
            source += f'''
  do {{
    let value = await revalidateOrder("{base}{path}", {literal});
    let text = value.body ?? "null";
    console.log("{index} ${{value.status}} [${{text}}]");
  }} orelse console.log("{index} broken");
'''
        (root / "main.temper").write_text(source + "}\n")
        output = run_client(root, backend, server, "client")
        assert server.trace == expected, (backend, server.trace, output)
        assert output.splitlines() == lines, (backend, output)
        print(f"{backend}: {len(lines)} results, {len(expected)} requests")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "config.temper.md").write_text('    export let name = "client";\n')
        for backend in ("interp", "elixir"):
            check(root, backend)
