# 2026-12-25 — `facts`, the doc kind for what stays text

Phase 8 item 3.21, first half: the destination. `bwoc migrate --to 4` is the second half and follows.

## What changed

- `crates/bwoc-core/src/doc_kind.rs` — a fourth built-in kind, `facts` (`dir = "facts/"`, committed), template a single table: `| Fact | Value | Set by |`.
- `crates/bwoc-cli/src/main.rs` — the `bwoc doc new` help text lists it.
- `docs/{en,th}/NAMING.*.md` — a section for the kind, beside notes/retrospectives/research.

Because the doc-kind engine is generic (`doc_cmd.rs`), `bwoc doc new|list|view facts` works with no new command — verified by creating `facts/2026-12-25_sla-tiers.md` in a fresh workspace.

## Decisions

- **A doc kind, not a subsystem** (owner decision, #660). The engine, the naming rule and the CLI surface already exist; a facts directory with its own schema would be duplication.
- **Table body, no prose.** The eval that led here (`notes/2026-12-25_runtime-skill-prototype.md`) showed prose arms losing to structured ones; a facts page is the smallest thing that stays readable to a person and parseable by a model.
- **No frontmatter.** The proposal assumed the other kinds carried YAML; they do not — built-in templates are plain Markdown — so `facts` matches them rather than inventing a difference.
- **Workspace-level, `facts/`, committed.** An agent that needs private values already has `memories/`; a fact is meant to be reviewed and to outlive a session.

## Status / deferred

- `bwoc migrate --to 4` is not written yet: it must classify each prose skill (facts vs runtime stub) and print every decision. The owner chose the **stub** outcome for a skill whose operation must be performed (#660).
- Nothing migrates existing skills automatically; the five shipped skills still warn in `bwoc check` until they are handled.

## Related

- `notes/2026-12-25_facts-and-migrate-4-proposal.md` (PR #660) — the proposal.
- `notes/2026-12-25_skill-trust.md` — the other half of Phase 8's document/program split.
