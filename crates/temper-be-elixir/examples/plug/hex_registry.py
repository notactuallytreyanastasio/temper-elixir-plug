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
    project = root / "middleware"
    source = Path(__file__).parent / "temper.out/elixir/middleware"
    for name in ("lib", "test"):
        shutil.copytree(source / name, project / name)
    shutil.copyfile(source / "mix.exs", project / "mix.exs")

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

    def mix(*args):
        subprocess.run(["mix", *args], cwd=project, env=env, check=True, timeout=240)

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
            mix("deps.get")
        finally:
            server.shutdown()
            thread.join()

    missing = {f"/tarballs/{package}.tar" for package in ARCHIVES} - fetched
    if missing:
        raise RuntimeError(f"Missing registry downloads: {sorted(missing)}")
    env["HEX_OFFLINE"] = "1"
    mix("deps.get", "--check-locked")
    mix("test", "--warnings-as-errors")


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        check(Path(sys.argv[1]).resolve(), Path(tmp))
