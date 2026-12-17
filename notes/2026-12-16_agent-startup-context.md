# 2026-12-16 — Agent start-up context

Trimmed and corrected what an agent reads when it starts: the template's `AGENTS.md`, the slot READMEs, and the text `bwoc new` writes into them.

## What changed

- `AGENTS.md`: 15.2 KB to 12.6 KB. Section 8.1 is now the one list of start steps, and it says to skip files that do not exist yet. A new agent has no `MEMORY.md` or `task-log.jsonl`.
- `persona/README.md`: identity, role, scope, constraints only. The harness loads this file, so the old authoring prompts ("Describe what this agent does…") reached the model as instructions.
- `bwoc new`: an undeclared scope is written as "not declared; …" instead of an empty code span.
- `bwoc doc new retrospectives` also reads `session-metrics.jsonl` in the workspace root and in each agent's folder, which is where the harness writes it.
- Three tests: undeclared scope, every file named in `AGENTS.md` exists, and the metrics locations.

## Decisions

- **Section numbers stay.** Code and docs cite §2.2, §3.3, §4.2, §6, §8b and §11.
- **Specification stays 3.0.** `bwoc check` validates the same things. One duty was dropped: agents were told to write a session-metrics record every session. Harness task runs write it, so §8b no longer asks agents to do it by hand. Chat, headless and other backends' sessions now leave no record. Existing agents are not touched and need no migration.
- **Config values are not copied into `AGENTS.md`.** Gate commands stay because agents need them in view; the text says the manifest wins when they differ.
- **`skills/` is still not loaded.** The text tells the agent to list it when a task starts.

## Bugs surfaced and fixed

- Appendix A listed placeholders, and `bwoc new` substituted them, so agents read rows such as `` `true` | yes | user edit ``.
- `AGENTS.md` said no backend loads `persona/` or `mindsets/`. `system_prompt.rs` does, for chat and headless sessions.
- It named `docs/en/THREAT-MODEL.md` (missing), a metrics path nothing writes to, and hooks that only the harness has.
- The retrospective prefill never looked where the harness writes metrics.
- Worktree paths differed between 2.2, 4.1 and 8c.

## Status / deferred

- Existing agents keep the old text. A refresh command is not part of this change.
- Chat and headless sessions have no telemetry. Adding it is a separate change.
- The gate placeholders still drift after a manifest edit; the text handles it, the CLI does not.

## Related

- [2026-09-15 lean, honest claims](2026-09-15_lean-honest-claims.md)
