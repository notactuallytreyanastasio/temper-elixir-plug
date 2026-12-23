"""Resolve the generated Mix project against a disposable, signed Hex registry."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Thread

ARCHIVES = ("mime-2.0.6", "plug-1.18.1", "plug_crypto-2.1.1", "telemetry-1.3.0")


def check(cache, root):
    fixture = root / "fixture"
    shutil.copytree(Path(__file__).parent / "src", fixture / "src")
    (fixture / "src/elixir.package.json").write_text("""{
      "description": "Local installation test",
      "licenses": ["LicenseRef-LocalTest"],
      "links": {"Test": "https://example.invalid"}
    }""")
    with (fixture / "src/config.temper.md").open("a") as config:
        config.write('    export let version = "1.2.3";\n')
    # Package the portable policy without the gate's host HTTP bindings.
    policy = Path(__file__).parent / "key_policy"
    for name, source in (("policy", policy), ("key-validation", policy / "validation")):
        library = fixture / name
        library.mkdir()
        (library / "config.temper.md").write_text(f'    export let name = "{name}";\n')
        shutil.copyfile(source / "main.temper", library / "main.temper")
        shutil.copyfile(fixture / "src/elixir.package.json", library / "elixir.package.json")
    label = fixture / "label"
    label.mkdir()
    (label / "config.temper.md").write_text('    export let name = "web-label";\n')
    (label / "label.temper").write_text("""let { htmlEscape } = import("middleware");
let { record } = import("policy");
export let recordResponse(status: Int): Int { record(status) }
export let render(label: String): String { htmlEscape(label) }
""")
    shutil.copyfile(fixture / "src/elixir.package.json", label / "elixir.package.json")
    subprocess.run(
        [os.environ.get("TEMPER", "temper"), "build", "-w", fixture, "-b", "elixir"],
        check=True, timeout=240,
    )
    project = fixture / "temper.out/elixir/middleware"
    renderer = project.parent / "web-label"
    consumer = root / "consumer"
    consumer.mkdir()
    (consumer / "mix.exs").write_text("""defmodule RegistryConsumer do
  use Mix.Project

  def project do
    [app: :registry_consumer, version: "0.1.0", deps: [{:temper_web_label, "0.0.0"}]]
  end
end
""")
    (consumer / "check.exs").write_text("""alias Temper.Plug.Conn
true = File.exists?("deps/temper_middleware/LICENSE-PLUG")
true = Process.whereis(Temper.Plug.Upload) |> is_pid()
conn = Plug.Test.conn(:get, "/?label=hello+%26+world") |> Conn.fetch_query_params()
%{"label" => label} = conn.query_params
sent = Conn.send_resp(conn, 200, Temper.WebLabel.render(label))
{200, _, "hello &amp; world"} = Plug.Test.sent_resp(sent)
initial = Temper.WebLabel.temper_main()
{0, accepted} = Temper.WebLabel.record_response(initial, sent.status)
{1, rejected} = Temper.WebLabel.record_response(accepted, 400)
2 = Temper.Policy.responses(rejected)
1 = Temper.KeyValidation.rejected(rejected)
1 = Temper.Policy.responses(accepted)
0 = Temper.KeyValidation.rejected(initial)
^initial = Temper.WebLabel.temper_main()
IO.puts("Hex consumer served the decoded and escaped query")
""")

    registry = root / "public"
    tarballs = registry / "tarballs"
    tarballs.mkdir(parents=True)
    for package in ARCHIVES:
        archive = package + ".tar"
        shutil.copyfile(cache / archive, tarballs / archive)

    # Keep the caller's installed Hex archive but isolate configuration,
    # dependency caches, lockfile and build products from previous runs.
    env = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith(("HEX_", "MIX_")) and not key.lower().endswith("_proxy")
    }
    # Use the selected Erlang installation for escripts in relocated OTP builds.
    if emulator := shutil.which("erl"):
        env.setdefault("ESCRIPT_EMULATOR", emulator)
    home = Path(os.environ.get("MIX_HOME", Path.home() / ".mix"))
    rebar = root / "rebar3"
    shutil.copyfile(cache / "rebar3-3.22.0", rebar)
    rebar.chmod(0o700)
    env.update(
        MIX_REBAR3=str(rebar),
        MIX_ARCHIVES=os.environ.get("MIX_ARCHIVES", str(home / "archives")),
        MIX_HOME=str(root / "mix"),
        HEX_HOME=str(root / "hex"),
        MIX_ENV="test",
        HEX_HTTP_CONCURRENCY="1",
    )

    def mix(*args, cwd=project):
        subprocess.run(["mix", *args], cwd=cwd, env=env, check=True, timeout=240)

    generated = {
        "temper_middleware-1.2.3": project,
        "temper_key_validation-0.0.0": project.parent / "key-validation",
        "temper_policy-0.0.0": project.parent / "policy",
        "temper_web_label-0.0.0": renderer,
    }
    for name, directory in generated.items():
        mix("hex.build", cwd=directory)
        archive = name + ".tar"
        shutil.move(directory / archive, tarballs / archive)
    key = root / "registry.pem"
    subprocess.run(["openssl", "genrsa", "-out", key, "2048"], check=True, timeout=30)
    mix("hex.registry", "build", registry, "--name", "hexpm", "--private-key", key)
    # The registry offers no Hex installer upgrades.
    (registry / "installs").mkdir(exist_ok=True)
    (registry / "installs/hex-1.x.csv").touch()
    fetched = set()

    class Handler(SimpleHTTPRequestHandler):
        def log_request(self, code="-", size="-"):
            if code == 200:
                fetched.add(self.path)

    handler = partial(Handler, directory=str(registry))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        url = f"http://127.0.0.1:{server.server_port}"
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            mix("hex.repo", "set", "hexpm", "--url", url, "--public-key", registry / "public_key")
            mix("deps.get", cwd=consumer)
            mix("deps.get")
        finally:
            server.shutdown()
            thread.join()

    expected = {f"/tarballs/{package}.tar" for package in (*ARCHIVES, *generated)}
    missing = expected - fetched
    if missing:
        raise RuntimeError(f"Missing registry downloads: {sorted(missing)}")
    env["HEX_OFFLINE"] = "1"
    mix("deps.get", "--check-locked")
    mix("test", "--warnings-as-errors")
    # The downstream build must work after the original sources are gone.
    shutil.rmtree(fixture)
    mix("deps.get", "--check-locked", cwd=consumer)
    mix("run", "check.exs", cwd=consumer)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        check(Path(sys.argv[1]).resolve(), Path(tmp))
