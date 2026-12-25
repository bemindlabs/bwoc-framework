# 2026-12-25 — skill `[runtime]` in the spec and in `bwoc check`

Phase 8 item 3.19, first half: the manifest table the harness loader already reads is now part of the spec, and the audit refuses to disagree with the loader about what will load.

## What changed

- `crates/bwoc-cli/src/check.rs` — `audit_skill_manifest` validates `[runtime]`: `run` non-empty array of strings, `script` and `input` plain files inside the skill directory, `files` ∈ `none|worktree`, `timeout_secs` 1..=120, and any unknown key is a violation. A skill with `[contract].exposes` and no `[runtime]` gets a warning.
- `docs/{en,th}/SKILLS.*.md` — the table in the manifest example, five field-reference rows, and a *Runtime skills* section on what the loader guarantees and what it does not.

## Decisions

- **Warn, not fail.** 4.0.0 turns it into a violation (ROADMAP Phase 8). Every shipped skill is prose today, so failing now would block the fleet on a decision that belongs to the major.
- **The audit mirrors the loader's key set.** The harness `Runtime` struct is `deny_unknown_fields`; if the audit accepted a key the loader refuses, a manifest would pass `bwoc check` and fail to load. Unknown keys are therefore violations on both sides.
- **No `bwoc skill run` in this change.** The loader lives in `bwoc-harness` and `bwoc-cli` does not depend on it; where a shared loader belongs is its own design step, not a docs change.

## Status / deferred

- The five shipped skills now warn. That is the migration signal, not a regression.
- Trust for loading a skill is Phase 8 item 3.22; nothing is remembered today.
- `--mcp` tools still never run on unix (turn-executor tool registry, since #238), unrelated but surfaced by the same work.

## Related

- #649 — the loader and the measurement behind the direction.
- `docs/en/ROADMAP.en.md` Phase 8 — the phase this item belongs to.
