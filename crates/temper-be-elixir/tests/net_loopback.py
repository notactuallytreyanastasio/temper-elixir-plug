"""Run a Temper HTTP fixture while servicing its loopback requests."""

import argparse
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def run_client(root, backend, server, library, timeout=30):
    temper = os.environ.get("TEMPER", "temper")
    if backend == "elixir":
        subprocess.run([temper, "build", "-w", str(root), "-b", backend], check=True, timeout=timeout)
        command = ["elixir", str(root / f"temper.out/elixir/{library}/run.exs")]
    else:
        command = [temper, "run", "-w", str(root), "-b", backend, "--library", library]

    # Every target here is a loopback fixture. Some HTTP clients ignore
    # NO_PROXY, so isolate the client from developer and CI proxy settings.
    env = {k: v for k, v in os.environ.items()
           if k.lower() not in ("http_proxy", "https_proxy", "all_proxy")}

    # Serve on the calling thread. Keep the response log out of the socket loop.
    server.timeout = 0.05
    with tempfile.TemporaryFile(mode="w+", encoding="utf-8") as output:
        with subprocess.Popen(command, stdout=output, env=env) as client:
            deadline = time.monotonic() + timeout
            while client.poll() is None:
                if time.monotonic() >= deadline:
                    client.kill()
                    raise TimeoutError((backend, server.trace))
                server.handle_request()
            if client.returncode:
                raise subprocess.CalledProcessError(client.returncode, command)
        output.seek(0)
        return output.read()


def adopt_helpers():
    # Erlang's socket and DNS helpers can outlive beam.smp. In containers
    # whose PID 1 doesn't wait for them, repeated runs exhaust process slots.
    if sys.platform == "linux":
        import ctypes

        pr_set_child_subreaper = 36
        if ctypes.CDLL(None, use_errno=True).prctl(pr_set_child_subreaper, 1, 0, 0, 0):
            error = ctypes.get_errno()
            raise OSError(error, os.strerror(error))


def drain_helpers(timeout=5):
    # Only call from the standalone runner, after Popen has waited for the
    # direct child. Never consume another test's return status.
    if sys.platform != "linux":
        return
    deadline = time.monotonic() + timeout
    while True:
        try:
            pid, _ = os.waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            return
        if pid == 0:
            if time.monotonic() >= deadline:
                raise TimeoutError("HTTP fixture left a helper running")
            time.sleep(0.01)


def run_suite(*groups):
    parser = argparse.ArgumentParser(description="Run the Temper HTTP loopback comparisons")
    parser.add_argument("--backend", choices=("interp", "elixir"), help="default: run both")
    args = parser.parse_args()
    backends = (args.backend,) if args.backend else ("interp", "elixir")
    adopt_helpers()
    for library, *checks in groups:
        for backend in backends:
            for check in checks:
                print(f"{check.__module__}.{check.__name__} ({backend})", flush=True)
                with tempfile.TemporaryDirectory() as tmp:
                    root = Path(tmp)
                    (root / "config.temper.md").write_text(f'    export let name = "{library}";\n')
                    try:
                        check(root, backend)
                    finally:
                        drain_helpers()
