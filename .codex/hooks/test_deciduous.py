"""Run with python3 .codex/hooks/test_deciduous.py and Deciduous on PATH."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class Hooks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.cache = self.root / ".deciduous/codex"
        self.cache.mkdir(parents=True)
        shutil.copy(ROOT / ".deciduous/config.toml", self.cache.parent)
        (self.cache.parent / "graph.json").write_text(json.dumps(
            dict(version=1, edges={}, nodes={}, tags={}, themes={})))
        shutil.copytree(ROOT / ".codex", self.root / ".codex")
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        self.env = dict(os.environ, DECIDUOUS_HOOK_DEBUG="1", DECIDUOUS_AGENT_LABEL="dev")

    def hook(self, event, **kwargs):
        config = json.loads((self.root / ".codex/hooks.json").read_text())
        cmd = config["hooks"][event][0]["hooks"][0]["command"]
        data = dict(session_id="s1", hook_event_name=event, cwd=str(self.root), **kwargs)
        return subprocess.check_output(cmd, shell=True, cwd=self.cache, env=self.env,
                                       text=True, input=json.dumps(data)).strip()

    def test_mentions(self):
        fake = self.root / "deciduous"
        fake.write_text("""#!/bin/sh
[ "$*" = "board read --unanswered dev --since 0 --json" ] &&
echo '{"messages":[{"id":4,"body":"Hello"}],"latest_id":7}' ||
{ [ "$*" = "board read --unanswered dev --since 4 --json" ] && echo '{"messages":[]}'; }
""")
        fake.chmod(0o755)
        self.env["PATH"] = str(self.root) + ":" + os.environ["PATH"]
        self.assertIn("Hello", self.hook("SessionStart"))
        self.assertEqual("", self.hook("UserPromptSubmit"))
        self.assertIn("Hello", self.hook("SessionStart"))

    def test_cached_version(self):
        for latest, expected in [("99.0.0", True), ("0.0.1", False)]:
            (self.cache / "latest").write_text(latest)
            self.assertEqual(expected, "systemMessage" in self.hook("PreToolUse", tool_name="Bash"))

    def test_missing_cli(self):
        self.env.pop("DECIDUOUS_HOOK_DEBUG")
        self.env["PATH"] = str(self.root)
        for tool in ("git", "python3"):
            (self.root / tool).symlink_to(shutil.which(tool))
        self.assertEqual("", self.hook("SessionStart"))
        self.assertEqual("", self.hook("PreToolUse", tool_name="Bash"))

    def test_import_disabled(self):
        with (self.cache.parent / "config.toml").open("a") as config:
            config.write("\n[transcript]\nauto_import = false\n")
        path = self.root / "sample.jsonl"
        path.write_text(json.dumps(dict(
            type="event_msg", timestamp="2026-01-01T00:00:00Z",
            payload=dict(type="patch_apply_end", call_id="a", success=True,
                         changes={"src/lib.rs": ""}))))
        self.hook("SessionEnd", transcript_path=str(path))
        graph = subprocess.check_output(["deciduous", "graph"], cwd=self.root, text=True)
        self.assertEqual([], json.loads(graph)["nodes"])

    def test_import(self):
        path = self.root / "sample.jsonl"
        rows = [
            dict(type="user_message", message="PRIVATE"),
            dict(type="patch_apply_end", call_id="a", success=True,
                 changes={"src/lib.rs": "PRIVATE", "../PRIVATE": ""}),
            dict(type="function_call", name="exec_command", call_id="b",
                 arguments=json.dumps(dict(cmd="cargo test PRIVATE"))),
            dict(type="function_call_output", call_id="b",
                 output="Process exited with code 0\nOutput:\nPRIVATE"),
            dict(type="exec_command_end", call_id="b", command=["cargo", "test"], exit_code=0),
        ]
        path.write_text("bad line\n" + "".join(json.dumps(dict(
            type="event_msg", timestamp=f"2026-01-01T00:00:0{i}Z", payload=p
        )) + "\n" for i, p in enumerate(rows)))
        for _ in range(2):
            self.hook("SessionEnd", transcript_path=str(path))
            graph = subprocess.check_output(["deciduous", "graph"], cwd=self.root, text=True)
            self.assertNotIn("PRIVATE", graph)
            self.assertIn("src/lib.rs", graph)
            self.assertEqual(["action", "goal", "outcome"],
                             sorted(n["node_type"] for n in json.loads(graph)["nodes"]))


if __name__ == "__main__":
    unittest.main()
