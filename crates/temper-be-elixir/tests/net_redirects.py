# /// script
# requires-python = ">=3.11"
# ///
"""Compare both clients' results and every request received by a loopback server."""

import os
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

CLIENT = Path(__file__).resolve().parents[1] / "examples/plug/net_client.temper"
FORM = b"name=Jos%C3%A9"
MIME = "application/x-www-form-urlencoded"
CODES = (301, 302, 303, 307, 308, 204, 304, 200)


class Endpoint(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.connection.settimeout(2)
        length = int(self.headers.get("Content-Length", 0))
        # Record an invalid GET length without waiting for nonexistent bytes.
        body = self.rfile.read(length) if self.command == "POST" else b""
        self.server.trace.append(
            (self.command, self.path, self.headers.get("Content-Type"), length, body)
        )
        status = int(self.path.rsplit("/", 1)[1]) if self.path.startswith("/go/") else 200
        self.send_response(status)
        data = b""
        if status == 200:
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            data = b"\xff" if self.path == "/go/200" else b"done"
        elif status not in (204, 304):
            self.send_header("Location", f"../result?via={status}")
            data = b"redirect"
        if data:
            self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_POST = do_GET


def check(root, backend):
    expected, lines = [], []
    with HTTPServer(("127.0.0.1", 0), Endpoint) as server:
        server.trace = []
        source = CLIENT.read_text()
        for code in CODES:
            path = f"/go/{code}"
            follow = ("GET", f"/result?via={code}", None, 0, b"")
            expected.append(("GET", path, None, 0, b""))
            if code not in (200, 204, 304):
                expected.append(follow)
            expected.append(("POST", path, MIME, len(FORM), FORM))
            if code in (301, 302, 303):
                expected.append(follow)
                lines.append(f"{code} 200 [done] 200 [done]")
            elif code in (307, 308):
                lines.append(f"{code} broken")
            elif code == 200:
                lines.append("200 200 [null] 200 [null]")
            else:
                lines.append(f"{code} {code} [] {code} []")
            source += f'''
async {{ (): GeneratorResult<Empty> extends GeneratorFn =>
  do {{
    let value = await exchange("http://127.0.0.1:{server.server_port}{path}");
    let first = value.getBody ?? "null";
    let second = value.postBody ?? "null";
    console.log("{code} ${{value.getStatus}} [${{first}}] ${{value.postStatus}} [${{second}}]");
  }} orelse console.log("{code} broken");
}}
'''
        (root / "main.temper").write_text(source)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            run = subprocess.run(
                [os.environ.get("TEMPER", "temper"), "run", "-w", str(root),
                 "-b", backend, "--library", "client"],
                stdout=subprocess.PIPE, text=True, check=True, timeout=30,
            )
        finally:
            server.shutdown()
            thread.join()
        assert server.trace == expected, (backend, server.trace)
        assert run.stdout.splitlines() == lines, (backend, run.stdout)
        print(f"{backend}: {len(lines)} exchanges, {len(expected)} requests")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "config.temper.md").write_text('    export let name = "client";\n')
        for backend in ("interp", "elixir"):
            check(root, backend)
