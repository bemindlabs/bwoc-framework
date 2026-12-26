# 2026-12-26 — Unattended directories

The operator wanted the fleet to work with no `[a]llow / [d]eny` prompt. Policy alone could not do it: once a session has read any tool output its turns are Untrusted, and the capability gate then sends `run_command` to the operator even in bypass mode (or refuses it in `bwoc run`). A builder agent could run a command only as its very first call.

## What changed

- `bwoc_core::workdir_trust::unattended_tools` reads `~/.bwoc/unattended.toml`: exact directory → gated tools allowed there.
- `Policy::unattended` carries the list. `ask` resolves to `deny`, and chat refuses a gated call instead of prompting.
- `policy::unattended_grant` lets a listed tool past Layer 0, in chat and in batch.
- `SessionTrust` latches a second bit, `outside`: taint from beyond the agent's own local tools. `Principal::Summary` and the checkpoint carry it, so compaction and resume keep it. Both read as `true` when absent.
- `JailSpec::seal_control_plane` makes `.bwoc/` and `config.manifest.json` read-only for executed programs in such a directory.
- A refused call's result is recorded as `(refused)`, not as the tool: a denied `webfetch` brought nothing in.

- The Linux jail and the per-command sandbox now handle `truncate(2)` (Landlock ABI 3). The write right does not cover it, because the call takes a path instead of an open file. Found by testing the seal; it applied to every path outside the working directory too.

## Decisions

- **The opt-in lives in the operator's home, not in `harness-policy.toml`.** The agent's directory holds that file, and a command can write there.
- **Local and outside taint are separated.** The daemon's autoprocess path feeds remote messages to a `--chat` harness and relies on denying its prompts. Opening the gate for all taint would have let a remote sender run commands in a listed directory.
- **The seal is part of the feature.** `config.manifest.json` names `deepMemoryCmd` and `baseUrl`, which the next session uses outside the sandbox. With nobody reviewing commands, a poisoned file could have edited the manifest and left the jail.
- **Landlock has no "all but these".** The top directory becomes read-only and each entry except the control files is writable, so a command cannot create a top-level entry. `write_file` still can: the gate checks its path.

## Alternatives considered

- A global "never ask" switch, or a looser default: rejected, it would change every user's sessions.
- Letting `bypass` mode cover gated calls: it does not reach `bwoc run`, and it is one key press away in any directory.

## Verified

- New tests: the list and its parse errors, the two kinds of taint, batch and chat grants, and what a sealed command can write (twelve ways to reach the control files, on the shipped binary).
- By hand with three agents on a hosted model: no prompt over ACP; the builder read a file, then ran a command; its writes to its own policy and manifest failed.

## Status / deferred

- macOS and Windows keep refusing the listed tools.
- A directory holding other agents has only its own top-level control files sealed; the docs say to list agent directories.
