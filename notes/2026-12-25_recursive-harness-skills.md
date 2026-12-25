# 2026-12-25 — a lead's workers inherit its runtime

Recursive agent harnessing is the goal of this line of work: an agent harnesses agents, which harness agents. The first thing that stops it today is not a missing feature but a missing *inheritance* — a lead that was given runtime skills spawned workers with none.

## What changed

- `crates/bwoc-harness/src/worker.rs` — `WorkerConfig` and `WorkerSpec` carry `skills`, and `build_worker_argv` appends one `--skill <dir>` per entry.
- `crates/bwoc-harness/src/main.rs` — `run_lead_mode` forwards `args.skill`, canonicalized once: a worker's cwd is its own worktree, so a relative path from the lead's directory would point nowhere.
- `crates/bwoc-harness/src/queue.rs` — the spec built per work item copies the config's skills.
- ROADMAP Phase 8 gains 3.23 (this) and 3.24 (a worker may itself lead).

## Decisions

- **Recursion is bounded by resources, not by permission.** Token/cost budgets, concurrency capacity, the worker timeout and the container's process limits already bound a fan-out. A depth rule would be a second, weaker control that also forbids the shape the phase exists to enable — so the plan says 3.24 out loud, and what stops a runaway tree is the budget each child is handed.
- **Absolute paths at the boundary.** The lead canonicalizes once; the worker never resolves a skill path relative to its own worktree.
- **No new trust.** A skill is still loaded by the same rules in every process; nothing is remembered between them (3.22 is untouched).

## Status / deferred

- 3.24 is not built: a worker still receives one `--task` prompt and no task list, so it cannot itself drain sub-tasks. The shape that fits is a worker decomposing its task into a JSONL it then leads — the same `--lead --tasks` path the operator uses.
- The `subagent` tool keeps its depth-1 child registry for now; changing it belongs with 3.24, where the budget a nested child receives can be set explicitly rather than inherited by accident.

## Related

- `notes/2026-12-25_skill-run.md` — `bwoc skill run`, which makes a worker's skills testable without a model.
- `docs/en/ROADMAP.en.md` Phase 8.
