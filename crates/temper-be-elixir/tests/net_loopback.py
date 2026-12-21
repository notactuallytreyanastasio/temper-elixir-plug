"""Run a Temper HTTP fixture while servicing its loopback requests."""

import os
import subprocess
import tempfile
import time


def run_client(root, backend, server, library, timeout=30):
    temper = os.environ.get("TEMPER", "temper")
    if backend == "elixir":
        subprocess.run([temper, "build", "-w", str(root), "-b", backend], check=True, timeout=timeout)
        command = ["elixir", str(root / f"temper.out/elixir/{library}/run.exs")]
    else:
        command = [temper, "run", "-w", str(root), "-b", backend, "--library", library]

    # Serve on the calling thread. Keep the response log out of the socket loop.
    server.timeout = 0.05
    with tempfile.TemporaryFile(mode="w+", encoding="utf-8") as output:
        with subprocess.Popen(command, stdout=output) as client:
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
