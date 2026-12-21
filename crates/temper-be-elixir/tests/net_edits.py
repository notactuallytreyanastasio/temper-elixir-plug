# /// script
# requires-python = ">=3.11"
# ///
"""Check conditional POST fields, redirects, failed reads and rejected validators."""
import json
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from net_conditional import CLIENT, TAG
from net_loopback import run_client

FORM = "_method=PATCH&note=café"
MIME = "application/x-www-form-urlencoded"


class Endpoint(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def record(self):
        length = int(self.headers.get("Content-Length", "0"))
        self.server.trace.append((
            self.command, self.path, self.headers.get_all("If-Match", []),
            self.headers.get_all("If-None-Match", []), self.headers.get("Content-Type"),
            self.rfile.read(length),
        ))

    def reply(self, status, data):
        self.send_response(status)
        if 300 <= status < 400:
            self.send_header("Location", "/next")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        self.record()
        if self.path == "/lost":
            return
        if self.path in ("/303", "/307", "/308"):
            self.reply(int(self.path[1:]), b"")
        elif self.headers.get("If-Match") == TAG:
            self.reply(200, b"edited")
        else:
            self.reply(412, b"stale")

    def do_GET(self):
        self.record()
        self.reply(200, b"redirect" if self.path == "/next" else b"saved")


def check(root, backend):
    with HTTPServer(("127.0.0.1", 0), Endpoint) as server:
        server.trace = []
        base = f"http://127.0.0.1:{server.server_port}"
        source = CLIENT.read_text() + "\nasync { (): GeneratorResult<Empty> extends GeneratorFn =>\n"
        expected, lines = [], []
        for index, (path, tag, result) in enumerate([
            ("/order", TAG, "200 edited 200 saved"),
            ("/order", 'W/"order-v2"', "412 stale 200 saved"),
            ("/303", TAG, "200 redirect 200 saved"),
            ("/307", TAG, "broken"),
            ("/308", TAG, "broken"),
            ("/lost", TAG, "broken"),
            ("/invalid", "", "broken"),
            ("/invalid", "bad\r\nInjected: yes", "broken"),
            ("/invalid", "bad\x00", "broken"),
            ("/invalid", "café", "broken"),
            ("/order", TAG, "200 edited 200 saved"),
        ]):
            if path != "/invalid":
                expected.append(("POST", path, [tag], [], MIME, FORM.encode()))
            if path == "/303":
                expected.append(("GET", "/next", [], [], None, b""))
            if result != "broken":
                expected.append(("GET", path, [], [], None, b""))
            lines.append(f"{index} {result}")
            literal = json.dumps(tag, ensure_ascii=False).replace(r"\u0000", r"\u{0}")
            source += f'''
  do {{
    let value = await editOrder("{base}{path}", "{FORM}", {literal});
    let write = value.write.body ?? "null";
    let read = value.read.body ?? "null";
    console.log("{index} ${{value.write.status}} ${{write}} ${{value.read.status}} ${{read}}");
  }} orelse console.log("{index} broken");
'''
        (root / "main.temper").write_text(source + "}\n")
        output = run_client(root, backend, server, "client")
        assert server.trace == expected, (backend, server.trace, output)
        assert output.splitlines() == lines, (backend, output)
        print(f"{backend}: {len(lines)} edit outcomes, {len(expected)} requests")


class Recreation(Endpoint):
    # Drop the first DELETE acknowledgement, then recreate the same order.

    def do_POST(self):
        self.record()
        _, _, tags, _, _, data = self.server.trace[-1]
        if data == b"note=tea":
            self.server.tag = '"replacement"'
            self.reply(201, b"1: tea")
        elif self.server.tag is None:
            self.reply(404, b"missing")
        elif tags != [self.server.tag]:
            self.reply(412, b"stale")
        else:
            self.server.tag = None
            self.close_connection = True

    def do_GET(self):
        self.record()
        if self.server.tag is None:
            return self.reply(404, b"missing")
        hit = self.headers.get("If-None-Match") == self.server.tag
        data = b"" if hit else b"1: tea"
        self.send_response(304 if hit else 200)
        self.send_header("ETag", self.server.tag)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def check_recreation(root, backend):
    with HTTPServer(("127.0.0.1", 0), Recreation) as server:
        server.trace = []
        server.tag = TAG
        url = f"http://127.0.0.1:{server.server_port}/order"
        source = CLIENT.read_text() + f'\nlet target = "{url}";\n' + '''
async { (): GeneratorResult<Empty> extends GeneratorFn =>
  do {
    let original = await refreshOrder(target, null);
    let tag = original.validator ?? "missing";
    let pending = editOrder(target, "_method=DELETE", tag);
    do { let unexpected = await pending; console.log("unexpected"); } orelse console.log("lost");
    do { let unexpected = await pending; console.log("unexpected"); } orelse console.log("lost again");
    let absent = await editOrder(target, "_method=DELETE", tag);
    console.log("absent ${absent.write.status} ${absent.read.status}");
    let created = await submitOrder(target, "note=tea");
    console.log("created ${created.write.status} ${created.read.status}");
    let stale = await editOrder(target, "_method=DELETE", tag);
    let saved = stale.read.body ?? "null";
    console.log("retry ${stale.write.status} ${stale.read.status} [${saved}]");
    let replacement = await refreshOrder(target, original);
    let hit = await refreshOrder(target, replacement);
    let body = hit.body ?? "null";
    console.log("refresh ${replacement.status} ${hit.status} [${body}]");
  } orelse console.log("broken");
}
'''
        (root / "main.temper").write_text(source)
        output = run_client(root, backend, server, "client")
        read = ("GET", "/order", [], [], None, b"")
        delete = ("POST", "/order", [TAG], [], MIME, b"_method=DELETE")
        create = ("POST", "/order", [], [], MIME, b"note=tea")
        assert server.trace == [
            read, delete, delete, read, create, read, delete, read,
            ("GET", "/order", [], [TAG], None, b""),
            ("GET", "/order", [], ['"replacement"'], None, b""),
        ], (backend, server.trace, output)
        assert output.splitlines() == [
            "lost", "lost again", "absent 404 404", "created 201 200",
            "retry 412 200 [1: tea]", "refresh 200 304 [1: tea]",
        ], (backend, output)
        print(f"{backend}: identical recreation, {len(server.trace)} requests")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "config.temper.md").write_text('    export let name = "client";\n')
        for backend in ("interp", "elixir"):
            check(root, backend)
            check_recreation(root, backend)
