# 2026-12-25 — proposal: `facts`, and what `bwoc migrate --to 4` does to a prose skill

Phase 8 item 3.21, written down before any code. The rule it implements: a skill that names operations must be executable, so a document-only skill has exactly two honest futures — become *data* (`facts`) or become *code* (a runtime skill). Deleting it is not one of them, and neither is leaving it claiming operations it cannot perform.

**Nothing here is implemented.**

## What exists, and why `facts` is small

`crates/bwoc-core/src/doc_kind.rs` already models a document kind: `{ name, dir, committed, template }`, with built-ins (`notes`, `retrospectives`, `research`) and per-workspace custom kinds driven by `[[kind]]`. `bwoc doc new|list|view <kind>` dispatches through one engine (`doc_cmd.rs`) and is already the generic path.

So `facts` is **one built-in descriptor**, not a subsystem:

```rust
fn builtin_facts() -> DocKind {
    DocKind { name: "facts", dir: "facts", committed: true, template: ... }
}
```

`bwoc doc new facts sla-tiers`, `bwoc doc list facts`, `bwoc doc view facts sla-tiers` then work with no new command. The directory is committed: a fact is meant to be read by an agent and reviewed by a human.

**Template.** A fact is a table, not an essay — the shape that survived the eval (`notes/2026-12-25_runtime-skill-prototype.md`: the prose arms lost to the structured ones):

```markdown
---
title: <Title>
tags: [type/facts]
---

# <Title>

| Fact | Value | Set by |
|---|---|---|
| … | … | … |
```

No frontmatter: the built-in templates are plain Markdown (checked while implementing it in #663), so `facts` matches them rather than inventing a difference.

**What belongs here, and what does not.** Belongs: our SLA table, a scope boundary, who approves what, which model a workspace pins. Does not belong: how to think, checklists, advice — the Phase 8 decision is that general guidance goes, not that it moves house.

## What `bwoc migrate --to 4` does

Input: every `modules/skills/*/manifest.toml` with non-empty `[contract].exposes` and no `[runtime]` — today, all five shipped skills and most workspace copies.

For each, one of three outcomes, decided by a rule the operator can predict:

| Outcome | When | What is written |
|---|---|---|
| **facts** | the skill's SPEC is short and carries only local facts (values, scopes, names) | `facts/<skill>.md` with the table extracted from the SPEC; the skill's `[contract].exposes` is emptied (a skill that claims nothing needs no runtime) |
| **stub** | the skill describes an operation that must be *performed* | `modules/skills/<name>/run.py` returning a non-zero exit and "not implemented — see SPEC.md", plus `[runtime]` in the manifest, keeping `exposes`: the tree is then honest about having an operation, and 4.0.0 accepts it |
| **untouched** | the classifier cannot tell (no SPEC, an operation that is neither data nor computable) | nothing; the skill is listed in the report with the reason and the operator decides by hand |

Rules that make it safe to run:

- **Idempotent.** A second run finds nothing to do; a facts file that exists is not overwritten.
- **Nothing deleted.** Not a skill, not a SPEC, not a line of prose. `exposes` is emptied only in the facts outcome, and the old value is printed.
- **A table, not a diff.** The run ends with `skill → facts | stub | untouched (reason)`, so the operator sees every decision it made on their behalf.
- **`--dry-run` by default, `--yes` to write**, matching the habit of the rest of `bwoc`.

## The decision this proposal asks for

| Question | Recommendation |
|---|---|
| Is `facts` a doc kind or a directory with a schema? | **A doc kind** — the engine exists, and a second document format is exactly the duplication Phase 8 is trying to avoid. |
| Workspace-level or agent-level facts? | **Workspace-level first**; an agent that needs its own facts already has `memories/`. |
| Stub that throws, or drop the operation? | **Stub.** Dropping `exposes` would silently delete a capability someone wrote down; a stub keeps the claim and fails honestly until implemented. |
| Who decides when the classifier is unsure? | **The operator**, via the `untouched` row. The tool never guesses on a capability. |
| Does `migrate --to 4` stamp a spec version? | **Not in 3.21.** The 4.0 schema stamp belongs with 4.0.0, where `COMPATIBILITY.en.md` defines what it means. |

## Status / deferred

- Implementation: one `DocKind` in `bwoc-core`, a `facts` arm in the migrate step walker, and tests over a fixture workspace with one prose skill of each shape.
- Roadmap: `docs/en/ROADMAP.en.md` Phase 8 item 3.21. Sibling proposal for 3.22: `notes/2026-12-25_skill-trust-proposal.md`.
