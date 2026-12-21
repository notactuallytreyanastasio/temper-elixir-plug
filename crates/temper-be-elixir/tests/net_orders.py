# /// script
# requires-python = ">=3.11"
# ///
"""Check the Plug example's typed client against a scripted HTTP transcript."""

import json
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from net_loopback import run_client

CLIENT = Path(__file__).resolve().parents[1] / "examples/plug/net_client.temper"
FORM = "application/x-www-form-urlencoded"
PATH = "/book/media?note=query&_method=DELETE"
FIRST = "1: tea"
SECOND = "2: tea\n☕"
# Request type and bytes, write response, then independent GET response.
CASES = [
    ("text/plain", "note=ignored", 415, "unsupported media", 404, "missing"),
    (FORM + "; charset=UTF-8", "note=tea", 201, FIRST, 200, FIRST),
    ("application/json", "_method=DELETE", 415, "unsupported media", 200, FIRST),
    ("multipart/form-data; boundary=x", "_method=DELETE", 415, "unsupported media", 200, FIRST),
    ("broken", "_method=DELETE", 415, "unsupported media", 200, FIRST),
    ("", "_method=DELETE", 415, "unsupported media", 200, FIRST),
    (FORM + "; charset=iso-8859-1", "_method=PUT&note=%FF", 400, "invalid form", 200, FIRST),
    ('Application/X-Www-Form-Urlencoded; charset="utf-8"', "_method=PATCH&note=%E2%98%95",
     200, SECOND, 200, SECOND),
    (FORM, "_method=PUT&note=café", 200, "3: café", 200, "3: café"),
    (FORM, "_method=DELETE", 200, "cancelled", 404, "missing"),
]


class Endpoint(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.connection.settimeout(2)
        size = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(size)
        index = len(self.server.trace)
        self.server.trace.append(
            (self.command, self.path, self.headers.get_all("Content-Type", []), size, body)
        )
        status, text = self.server.replies[index]
        data = text.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_POST = do_GET


def check(root, backend):
    with HTTPServer(("127.0.0.1", 0), Endpoint) as server:
        server.trace, server.replies = [], []
        trace, lines = [], []
        url = f"http://127.0.0.1:{server.server_port}{PATH}"
        source = CLIENT.read_text() + "\nasync { (): GeneratorResult<Empty> extends GeneratorFn =>\n"
        for i, (mime, form, status, body, read_status, read_body) in enumerate(CASES):
            data = form.encode()
            trace.extend([("POST", PATH, [mime], len(data), data), ("GET", PATH, [], 0, b"")])
            server.replies.extend([(status, body), (read_status, read_body)])
            lines.append(f"{i} {status} [{body}] {read_status} [{read_body}]")
            source += f'''
  do {{
    let pair = await submitWithType("{url}", {json.dumps(form, ensure_ascii=False)}, {json.dumps(mime)});
    let write = pair.write.body ?? "null";
    let read = pair.read.body ?? "null";
    console.log("{i} ${{pair.write.status}} [${{write}}] ${{pair.read.status}} [${{read}}]");
  }} orelse console.log("{i} broken");
'''
        (root / "main.temper").write_text(source + "}\n")
        result = run_client(root, backend, server, "client")
        assert server.trace == trace, (backend, server.trace)
        assert result.splitlines() == "\n".join(lines).splitlines(), (backend, result)
        print(f"{backend}: {len(CASES)} submissions, {len(trace)} requests")



# One order, multiple revisions. Drop or damage the response only after
# recording the write. A clean GET always reads the current revision.
FAULTS = [
    "drop-write", "drop-read",
    "short-write", "short-read",
    "invalid-write", "invalid-read",
    "ok",
]


class InterruptedOrder(Endpoint):
    def handle_order(self):
        self.connection.settimeout(2)
        size = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(size)
        self.server.trace.append((self.command, self.path, body))
        if self.command == "POST":
            self.server.notes.append(body.removeprefix(b"note="))
        note = self.server.notes[-1]
        data = str(len(self.server.notes)).encode() + b": " + note
        fault = self.path.partition("?")[2]
        phase = "write" if self.command == "POST" else "read"
        if fault == "drop-" + phase:
            return
        if fault == "invalid-" + phase:
            data = b"\xff"
        self.send_response(201 if self.command == "POST" else 200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data[:-1] if fault == "short-" + phase else data)

    do_POST = do_GET = handle_order


def check_interruptions(root, backend):
    with HTTPServer(("127.0.0.1", 0), InterruptedOrder) as server:
        server.trace, server.notes = [], []
        trace, lines = [], []
        path = "/book/recovery"
        url = f"http://127.0.0.1:{server.server_port}{path}"
        source = CLIENT.read_text() + '''
let observe(url: String, fault: String): Promise<String> {
  let result = new PromiseBuilder<String>();
  async { (): GeneratorResult<Empty> extends GeneratorFn =>
    let pending = submitOrder("${url}?${fault}", "note=${fault}");
    do {
      let pair = await pending;
      let write = pair.write.body ?? "null";
      let read = pair.read.body ?? "null";
      console.log("${fault} ${pair.write.status} [${write}] ${pair.read.status} [${read}]");
    } orelse console.log("${fault} broken");
    do {
      let again = await pending;
      console.log("again ${again.write.status} ${again.read.status}");
    } orelse console.log("again broken");
    do {
      let clean = await readOrder(url);
      let body = clean.body ?? "null";
      result.complete("clean ${clean.status} [${body}]");
    } orelse result.breakPromise();
  }
  result.promise
}
async { (): GeneratorResult<Empty> extends GeneratorFn =>
'''
        for revision, fault in enumerate(FAULTS, 1):
            target = f"{path}?{fault}"
            trace.append(("POST", target, f"note={fault}".encode()))
            if fault != "drop-write":
                trace.append(("GET", target, b""))
            trace.append(("GET", path, b""))
            saved = f"{revision}: {fault}"
            if fault.startswith("drop-"):
                lines.extend([f"{fault} broken", "again broken"])
            else:
                write = "null" if fault.endswith("-write") else saved
                read = "null" if fault.endswith("-read") else saved
                lines.extend([f"{fault} 201 [{write}] 200 [{read}]", "again 201 200"])
            lines.append(f"clean 200 [{saved}]")
            source += f'  do {{ console.log(await observe("{url}", "{fault}")); }} orelse console.log("clean broken");\n'
        (root / "main.temper").write_text(source + "}\n")
        result = run_client(root, backend, server, "client")
        assert server.trace == trace, (backend, server.trace)
        assert server.notes == [fault.encode() for fault in FAULTS], server.notes
        assert result.splitlines() == lines, (backend, result)
        print(f"{backend}: {len(FAULTS)} committed writes, {len(trace)} recovery requests")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "config.temper.md").write_text('    export let name = "client";\n')
        for backend in ("interp", "elixir"):
            check(root, backend)
            check_interruptions(root, backend)
