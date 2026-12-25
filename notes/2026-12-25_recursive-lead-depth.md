# 2026-12-25 — `--lead-depth`: a worker's task becomes a team's work

Phase 8 item 3.24. Recursion up to now stopped at one hop: a lead spawned workers, and a worker could only finish. This lets a worker hand work back instead of doing it, and the queue treats what it hands back exactly like a task the operator wrote.

## What changed

- `crates/bwoc-harness/src/worker.rs` — `WorkerSpec`/`WorkerConfig` carry `depth`/`max_depth` and the worktree base; `build_worker_argv` appends `SUBTASK_HINT` to the task prompt only when `depth < max_depth`, so a worker at the limit is told nothing and finishes.
- `crates/bwoc-harness/src/queue.rs` — `WorkItem` carries `depth`; the worker loop calls `hand_back` after a successful worker. `hand_back` reads `<worktree>/.bwoc/subtasks.jsonl`, validates each line (`parse_subtasks`, `is_task_id`), cuts a worktree from the same repository, and posts a `WorkItem` at `depth + 1` back through the queue's own sender.
- `crates/bwoc-harness/src/main.rs` — `--lead-depth N` (default 0) sets `max_depth` and the repo/worktree base.

## Decisions

- **The queue owns the children, not the worker.** A worker's turn is over when it writes the file; letting it spawn processes itself would put process fan-out inside a process the sandbox already constrains, and would duplicate the worktree logic. The queue already knows how to make a worktree and how to bound concurrency.
- **Children inherit the worker's config, not the lead's.** Model, skills, budget and vetted mode come from the same `WorkerConfig`, so a chain cannot upgrade itself by decomposing — and a relative `--skill` was already canonicalized one hop up.
- **The file is a contract, not a channel.** One JSON object per line; a malformed line is reported and dropped, because one bad line must not throw away the rest of a decomposition. Ids are validated as kebab-case because they become directory names.
- **Depth is a bound, not a permission.** What makes a deep tree safe is the budget each child is handed and the queue's concurrency; `--lead-depth` states how tall the operator is willing to let the tree get, and 0 keeps today's flat behaviour.

## Status / deferred

- Covered end to end (fe54373): two integration tests on a real repository make a runner hand a task back, then assert a child worktree exists and ran at depth 1 — and that at `max_depth = 0` the same file is not drained.
- Children's outcomes have no parent to report to (`result_tx` is dropped by design); a failed child appears on stderr only.
- The `subagent` tool keeps its depth-1 registry; unifying it with this mechanism is a separate decision, since it runs inside a turn while this runs between turns.

## Related

- `notes/2026-12-25_recursive-harness-skills.md` — inheritance, the hop before this one.
- `docs/en/ROADMAP.en.md` Phase 8, items 3.23 and 3.24.
