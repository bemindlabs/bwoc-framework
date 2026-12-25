# 2026-12-26 — one visibility rule per team

Phase 9 item 3.29, to the proposal in `notes/2026-12-25_phase-9-proposal.md` (#670). 3.27 gave a memory a scope; this says who may see it.

## What changed

- `crates/bwoc-core/src/team.rs` — `Visibility { see, personal, lift }` on `Team`, optional in `team.toml` and **skipped from the file when it is the default**, so a team written before 3.29 reads back identically. `allows_personal()` is true only when the team opted into `personal = "with-consent"` **and** `lift = "operator"` — a rule anyone can lift is not a rule.
- `crates/bwoc-deep-memory` — `Filter.exclude_scope` and `search --exclude-scope <scope>`, so "everything except personal" is expressible in one call (the existing `--scope` picks one scope, it cannot subtract).
- `crates/bwoc-harness` — `MemorySearch::excluding_personal()`, and a chat session resolves its team's rule from the `team.toml` beside `--team-chat`'s file. A solo session has no team roster to consult and therefore injects no `personal` memory either.

## Decisions

- **The rule lives in the team's own `team.toml`,** beside `tasks.jsonl` and `chat.jsonl`: a team's rules travel with the team, and one file answers "may this reach a turn?" for every surface.
- **The default needs no file.** `own` + `shared`, `personal` never. Absence is the safe reading, so an existing workspace is not broken by upgrading.
- **Only the operator may lift it.** `lift = "anyone"` is accepted as a value but `allows_personal()` refuses it: the field records an intention, the predicate keeps the guarantee.
- **Exclusion, not enumeration.** `--scope team` would also drop `participant` memories, which the default rule allows; `--exclude-scope personal` subtracts exactly what the rule forbids.

## Status / deferred

- Enforced today on the **memory recall** surface (the one that injects another participant's words into a turn). The team-chat block itself has no scoped messages yet, so there is nothing to filter there.
- 3.27's per-instance approval for serving a `personal` memory is still a rule without a prompt: `with-consent` can only be honoured by a team that also has an operator-driven approval path, which is 4.x work.
- The Council Decision Schema docs (`PLUGINS.en/th.md`) still do not list `grounds`/`kind` from 3.28 — a docs PR of its own.

## Related

- `notes/2026-12-26_memory-speaker.md` — 3.27, the scope this rule governs.
- `notes/2026-12-26_decision-grounds.md` — 3.28.
