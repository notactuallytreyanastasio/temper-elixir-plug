# Deciduous hooks for Codex

Open this checkout in a trusted local Codex CLI project. Review the commands
and their Python handler in `/hooks` and approve the four project hooks.
Restart Codex for a fresh session. Requires Git, Python 3.9+, a POSIX shell
and Deciduous (tested with 1.2.0) on PATH. No user-level configuration
or graph server is required. Cloud chats may skip project command hooks.

* **SessionStart** reads unanswered board mentions for the optional
  `DECIDUOUS_AGENT_LABEL` environment variable. **UserPromptSubmit** reads
  new mentions since the last delivery for this session and label. Neither
  sends replies.
* **PreToolUse** for Bash checks crates.io at most daily and displays a
  notice for a newer stable Deciduous version. Installation stays manual.
* **SessionEnd** converts Codex rollout JSONL into temporary tool records
  for `deciduous transcript import --hook`. This can update the tracked
  `.deciduous/graph.json`. Review the diff before committing. Set
  `auto_import = false` under `[transcript]` in `.deciduous/config.toml`
  or disable SessionEnd in `/hooks` to opt out.

The importer uses session and turn identifiers, timestamps, repository
patch paths, and success or failure for recognized patches and simple
Cargo, Mix and Temper checks. Raw prompts, model text, diffs, shell
arguments and command output stay out of the graph. Compound commands,
shell-based file changes, unsupported records and incomplete results may
be omitted. Record design choices separately with `deciduous add` and
`deciduous link` so the graph explains why the changes were made.

Hooks are best effort. Codex limits SessionEnd to three seconds, so long
sessions may be missed. Local caches live under ignored `.deciduous/codex/`.
Run `python3 .codex/hooks/test_deciduous.py` from the root to exercise
the commands in temporary repositories. Set `DECIDUOUS_HOOK_DEBUG=1`
when diagnosing handler errors locally.
