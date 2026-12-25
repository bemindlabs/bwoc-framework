# 2026-12-26 — memory keeps its speaker

Phase 9 item 3.27, to the proposal in `notes/2026-12-25_phase-9-proposal.md` (#670): attribution travels with the write, and recall can filter on it — without changing what any existing `deepMemoryCmd` must understand.

## What changed

- `crates/bwoc-core/src/deep_memory.rs` — `MemoryScope` (`team` | `participant` | `personal`), `Attribution` (speaker + scope) and `MemoryFilter` (by speaker / scope). Two **default** trait methods, `mine_with` and `search_with`, so a backend that cannot record attribution keeps working: it falls back to the unattributed call. `ShellDeepMemory` forwards them as `--speaker/--scope` and `--by/--scope`.
- `crates/bwoc-deep-memory` — two columns (`speaker`, `scope`) with the same add-if-missing migration the store already used for `embed_model`; `insert_attributed` / `search_filtered` beside the 6-argument `insert` and 3-argument `search`, which keep their signatures so every existing caller and test compiles; `Memory` carries the fields, and `render`'s rows are unchanged.
- `crates/bwoc-cli` — `bwoc memory mine` sends the agent's id as the speaker unless `--speaker` names someone else, with `--scope` defaulting to `team`; `bwoc memory search --tier 2` passes `--by`/`--scope` through.
- `crates/bwoc-harness` — a run mines its transcript as the agent (speaker = agent id, scope = team).

## Decisions

- **Additive, not breaking.** `mine_with`/`search_with` default to the old behaviour, and the store's new entry points sit beside the old ones. A third-party `deepMemoryCmd` that knows nothing about 3.27 sees two unexpected flags at worst — and the framework's own backend parses them.
- **`team` is the default scope.** What an agent learns in a team's service is shared with that team; marking a memory `personal` is a deliberate act.
- **The agent is the speaker of its own run.** That is the honest attribution for a transcript an agent distilled; a person's note comes through `--speaker`.

## Status / deferred

- No approval flow yet for serving a `personal` memory: the store filters by scope, but the *consent* rule (who may lift a `personal` hit) is 3.29's visibility file, not written.
- 3.28 (a decision names the messages it rests on) and 3.29 follow.
- The executor integration test `the_worktree_is_hidden_unless_the_skill_asks` flaked once under a full-workspace parallel run (`EBADF`) and passes alone — pre-existing, not this change.

## Related

- `notes/2026-12-25_phase-9-proposal.md` — the shape this follows.
- `crates/bwoc-core/src/deep_memory.rs` — the interface doc now lists the flags.
