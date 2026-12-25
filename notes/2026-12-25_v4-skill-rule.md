# 2026-12-25 — the 4.0.0 skill rule, and the framework's own five skills

Phase 8's rule — *a skill that names operations must be executable* — stops being a warning. The owner chose stubs for the five skills the framework ships (`documenter`, `auditor`, `engineering`, `ai-dlc`, `second-brain`), so the rule can fail without deleting anything.

## What changed

- `crates/bwoc-cli/src/check.rs` — `[contract].exposes` with no `[runtime]` is a **violation**; the message names the migration that writes a stub. The test that pinned "warns, does not fail" now pins the violation.
- `modules/skills/*` — the five shipped skills gained `run.py` (the stub `bwoc migrate --to 4` writes), `input.schema.json`, and a `[runtime]` block. `exposes` unchanged.
- `docs/{en,th}/SKILLS.*.md` — the paragraph now says violation, not "will be".

## Decisions

- **Stub, not deletion** (owner): the five frameworks skills are prose guidance, and under the rule they are either programs or they stop claiming work. A stub keeps every agent manifest that lists them valid, keeps their SPEC, and says `not implemented` when called — honest about the gap instead of hiding it.
- **The rule lands now, the version number later.** The behaviour is what 4.0.0 is *for*; calling it 3.19/3.20 would leave the contract describing a rule no build enforces. The release itself (version bump, deprecated entry points, notes) is a separate change so this diff stays reviewable.
- **Fixture files come with the helper.** `write_skill_manifest` now writes `run.py` and `in.json`, because a fixture that declares `[runtime]` names them and the audit checks they exist.

## Status / deferred

- Still to do for 4.0.0: remove the entry points deprecated in 3.2, bump the version, and the release notes.
- A migrated stub is not trusted; `bwoc skill trust <name>` is the next step for anyone who wants to run one, and the stub fails until its body is written.
- Workspaces outside this repo (the fleet's ~20 skills) will now fail `bwoc check` until they run `bwoc migrate <workspace> --to 4 --yes`.

## Related

- `notes/2026-12-25_migrate-to-4.md` (PR #664) — the migration this depends on.
- `notes/2026-12-25_skill-trust.md` (PR #662) — why a stub still needs trusting.
