# 2026-12-17 — Refuse an option-like task where the parser is unknown

`bwoc run` no longer passes a task beginning with `-` to a backend whose docs do not say that `--` ends the options.

## What changed

- `qodercli`, `mastracode` and `copilot` return `RunError::OptionLikeTask` for a task that starts with `-`, as `droid` already did.
- The error says the backend *may* read such a task as an option. That is what is known: the vendor docs are silent, and none of the three CLIs was run to find out.

## Decisions

- **Refuse rather than guess.** For each of these backends the task is the value of `-p`, and the risk is a flag that turns permission prompts off (`--yolo`, `--allow-all-tools`) — the opposite of the fail-closed posture those arms choose.
- **`grok` keeps its exemption.** Its arm records a check against grok 1.0.50, which answered such a task with a usage error.
- **`claude` keeps `--`.** Verified earlier: `claude -p -- --version` sends `--version` as the prompt.

## Status / deferred

- A manifest's `reasoningEffort` still reaches argv as the value of `--effort`, `-r`, `--thinking-level` or `--variant` with no leading-`-` check. Same class, not addressed here.
- Nothing re-checks these three parsers. If a vendor documents `--` for its CLI, the guard can be replaced by the `claude`/`opencode` shape.
