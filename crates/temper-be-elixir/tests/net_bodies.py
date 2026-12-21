# /// script
# requires-python = ">=3.11"
# ///
"""Check repeated reads, the interpreter's byte limit and incomplete HTTP responses."""

import os
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

LIMIT = 10 * 1024 * 1024
# The fixture uses ASCII so the character count also gives the byte count.
# -1 represents null. Only a disconnect before headers breaks the promise.
CASES = {
    "fixed-below": (200, LIMIT - 1),
    "fixed-at": (200, -1),
    "fixed-above": (200, -1),
    "chunked-below": (200, LIMIT - 1),
    "chunked-at": (200, -1),
    "chunked-above": (200, -1),
    "error-above": (404, -1),
    "fixed-cut": (200, -1),
    "error-cut": (404, -1),
    "partial-cut": (206, -1),
    "chunked-cut": (200, -1),
    "disconnect": None,
    "close": (200, 3),
    "ok": (200, 3),
}


class Endpoint(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        self.connection.settimeout(5)
        self.close_connection = True
        path = self.path[1:]
        self.server.trace.append(path)
        if path == "disconnect":
            return
        status = 404 if path.startswith("error") else 206 if path.startswith("partial") else 200
        suffix = path.split("-")[-1]
        size = {"below": LIMIT - 1, "at": LIMIT, "above": LIMIT + 1}.get(suffix, 3)
        chunked = path.startswith("chunked")
        self.send_response(status)
        self.send_header("Connection", "close")
        self.send_header("Content-Type", "text/plain")
        if status == 206:
            self.send_header("Content-Range", "bytes 0-19/40")
        if chunked:
            self.send_header("Transfer-Encoding", "chunked")
        elif path != "close":
            self.send_header("Content-Length", str(20 if suffix == "cut" else size))
        self.end_headers()
        try:
            while size:
                block = b"a" * min(size, 65536)
                size -= len(block)
                if chunked:
                    block = b"%x\r\n" % len(block) + block + b"\r\n"
                self.wfile.write(block)
            if chunked and suffix != "cut":
                self.wfile.write(b"0\r\n\r\n")
        except ConnectionError:
            # A reader can close early when it reaches the byte limit.
            if suffix not in ("at", "above"):
                raise


def check(root, backend):
    source = """let { NetRequest, NetResponse } = import("std/net");
let size(value: String?): Int {
  if (value == null) { -1 } else { value.countBetween(String.begin, value.end) }
}
async { (): GeneratorResult<Empty> extends GeneratorFn =>
"""
    expected = []
    with HTTPServer(("127.0.0.1", 0), Endpoint) as server:
        server.trace = []
        for path, result in CASES.items():
            source += f'''
  do {{
    let response: NetResponse = await new NetRequest("http://127.0.0.1:{server.server_port}/{path}").send();
    let first = await response.bodyContent;
    let second = await response.bodyContent;
    let mime = response.contentType ?? "none";
    console.log("{path} ${{response.status}} ${{mime}} ${{size(first)}} ${{size(second)}}");
  }} orelse console.log("{path} broken");
'''
            if result is None:
                expected.append(f"{path} broken")
            else:
                status, length = result
                expected.append(f"{path} {status} text/plain {length} {length}")
        (root / "main.temper").write_text(source + "}\n")
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            run = subprocess.run(
                [os.environ.get("TEMPER", "temper"), "run", "-w", str(root),
                 "-b", backend, "--library", "body"],
                stdout=subprocess.PIPE, text=True, check=True, timeout=90,
            )
        finally:
            server.shutdown()
            thread.join()
        assert server.trace == list(CASES), (backend, server.trace)
        assert run.stdout.splitlines() == expected, (backend, run.stdout)
        print(f"{backend}: {len(expected)} response body checks passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "config.temper.md").write_text('    export let name = "body";\n')
        for backend in ("interp", "elixir"):
            check(root, backend)
