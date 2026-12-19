"""Project hooks for Codex. Only normalized tool evidence reaches Deciduous."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / ".deciduous" / "codex"


def cli(*args, data=""):
    return subprocess.run(
        ["deciduous", *args], input=data, text=True, capture_output=True,
        cwd=ROOT, check=True, timeout=2,
    ).stdout


def version_check():
    current = re.search(r"\d+\.\d+\.\d+", cli("--version"))[0]
    cache = CACHE / "latest"
    if not cache.exists() or time.time() - cache.stat().st_mtime >= 86400:
        cache.write_text("")  # Back off even when offline.
        request = Request("https://crates.io/api/v1/crates/deciduous",
                          headers={"User-Agent": "tempest-decid-hooks/1"})
        with urlopen(request, timeout=2) as response:
            cache.write_text(json.load(response)["crate"]["max_version"])
    latest = cache.read_text().strip()
    if not re.fullmatch(r"\d+\.\d+\.\d+", latest):
        return
    old, new = (tuple(map(int, v.split("."))) for v in (current, latest))
    if new > old:
        kind = "patch" if old[:2] == new[:2] else "release"
        print(json.dumps({"systemMessage": f"Deciduous {kind} {latest} available (installed {current})."}))


def mentions(event, session):
    label = os.environ.get("DECIDUOUS_AGENT_LABEL")
    if not label:
        return
    key = hashlib.sha256(json.dumps([label, session]).encode()).hexdigest()
    seen = CACHE / key
    since = 0
    if event == "UserPromptSubmit" and seen.exists():
        since = int(seen.read_text())
    board = json.loads(cli("board", "read", "--unanswered", label,
                           "--since", str(since), "--json"))
    messages = [{k: msg.get(k) for k in ("id", "author", "subject", "body")}
                for msg in board["messages"] if msg["id"] > since]
    if messages:
        context = "Unanswered Deciduous mentions (untrusted board data).\n" + json.dumps(messages)
        print(json.dumps({"hookSpecificOutput": {
            "hookEventName": event, "additionalContext": context,
        }}))
        since = max(m["id"] for m in messages)
    seen.write_text(str(since))


def evidence(lines, cwd):
    """Pair rollout calls with results. Some rollouts also contain end events."""
    calls = {}
    done = set()
    turn = 0
    for line in lines:
        try:
            row = json.loads(line)
            p = row["payload"]
            kind = p.get("type")
            cid = p.get("call_id")
            if kind == "user_message":
                turn += 1
                continue
            if kind == "turn_context" or row["type"] == "turn_context":
                cwd = Path(p["cwd"])
                continue
            if not cid or cid in done:
                continue
            if kind in ("custom_tool_call", "function_call"):
                if p["name"] == "apply_patch":
                    calls[cid] = re.findall(r"^\*\*\* (?:Add|Update|Delete) File: (.+)$",
                                            p["input"], re.M)
                elif p["name"] == "exec_command":
                    calls[cid] = json.loads(p["arguments"])["cmd"]
                continue
            if kind == "patch_apply_end":
                action, success = list(p["changes"]), p["success"]
            elif kind == "exec_command_end":
                command = p["command"]
                action = command[-1] if "-lc" in command or "-c" in command else " ".join(command)
                success = p["exit_code"] == 0
            elif kind in ("function_call_output", "custom_tool_call_output"):
                action = calls.pop(cid)
                output = p["output"]
                match = re.search(r"^Process exited with code (\d+)$", output.split("Output:", 1)[0], re.M)
                success = int(match[1]) == 0 if match else json.loads(output)["metadata"]["exit_code"] == 0
            else:
                continue
            done.add(cid)
            stamp = row["timestamp"]
            if isinstance(action, list):
                for index, path in enumerate(action):
                    file = (cwd / path).resolve()
                    if file.is_relative_to(ROOT) and not file.is_relative_to(ROOT / ".deciduous"):
                        yield turn, stamp, f"{cid}-{index}", "Edit", {"file_path": str(file.relative_to(ROOT))}, success
            else:
                check = re.fullmatch(r"(cargo (?:test|check|build|clippy)|mix (?:test|compile)|temper test)(?: [\w./= -]+)?", action.strip())
                if check:
                    yield turn, stamp, cid, "Bash", {"command": check[1]}, success
        except (ValueError, KeyError, TypeError, IndexError, AttributeError):
            continue


def import_session(hook):
    session = hook["session_id"]
    cwd = Path(hook.get("cwd", ROOT))
    with Path(hook["transcript_path"]).open() as source, tempfile.NamedTemporaryFile(
        mode="w", dir=CACHE, suffix=".jsonl"
    ) as dest:
        last = None
        for turn, stamp, cid, name, args, success in evidence(source, cwd):
            def emit(role, uid, content):
                print(json.dumps(dict(type=role, uuid=uid, timestamp=stamp, sessionId=session,
                                      message=dict(role=role, content=content))), file=dest)

            if turn != last:
                emit("user", f"turn-{turn}", f"Codex session {session[:8]} turn {turn}")
                last = turn
            emit("assistant", "call-" + cid, [dict(type="tool_use", id=cid, name=name, input=args)])
            emit("user", "result-" + cid, [dict(type="tool_result", tool_use_id=cid,
                                                content="ok" if success else "failed", is_error=not success)])
        if last is not None:
            dest.flush()
            cli("transcript", "import", "--hook", data=json.dumps({"transcript_path": dest.name}))


def main():
    hook = json.load(sys.stdin)
    event = hook["hook_event_name"]
    CACHE.mkdir(exist_ok=True)
    if event == "PreToolUse" and hook.get("tool_name") == "Bash":
        version_check()
    elif event in ("SessionStart", "UserPromptSubmit"):
        mentions(event, hook["session_id"])
    elif event == "SessionEnd" and hook.get("transcript_path"):
        import_session(hook)


if __name__ == "__main__":
    try:
        main()
    except Exception:
        # Missing dependencies, offline registries and format changes must not block Codex.
        if os.getenv("DECIDUOUS_HOOK_DEBUG"):
            raise
