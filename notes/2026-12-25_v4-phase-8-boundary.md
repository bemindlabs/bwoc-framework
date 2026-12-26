# 2026-12-25 — Phase 8 (*āyatana*): runtime required, and the boundary with Mind

The owner set the direction for 4.0.0: an agent that is only prose is out of support, and the work is as much a boundary with Mind as a build. This records the decision and the evidence for it, so the phase can be read without this session.

## What changed

- `docs/en/ROADMAP.en.md` and `docs/th/ROADMAP.th.md` — Phase 8 *āyatana* added: definition of done, the BWOC/Mind ownership table, the item table (3.19 → 4.0.0), and what is deliberately not in 4.0. "No next phase is defined" is now a dated decision.
- Current Status in both files names Phase 8 as defined and not started.

## Decisions

- **A capability comes from what the environment supplies and enforces, not from text handed to a model.** Evidence: `notes/2026-12-25_runtime-skill-prototype.md` — the same six lines about CVSS metrics, as text, took a large model from 80% to 92% of exact scores on prose, and the computing tool to 100%. A 30B model was not repaired by the text; the tool repaired it on structured input only (4/4), not on prose (0/4). *(Corrected 2026-12-26: this said 80% to 100%, and that the tool was reliable without that limit.)*
- **BWOC holds the formats and the engine; Mind holds the environment and its evidence.** The formats (agent, `config.manifest.json`, skill `manifest.toml`, eval fixture), the backend adapters, the Rust turn-executor and sandbox, and the compatibility contract stay here. `fence`, `consent`, `ledger`, `memory`, `soul`, `a2a`, `fleet` and `mind eval` stay in Mind.
- **No second eval.** `bwoc eval` remains an offline fixture runner; job-level evidence is `mind eval` (`mind/evals@2`). No ledger, no scoring store, no model-graded judge here.
- **No rename.** *Environmental intelligence infrastructure* names the shared category, not a new name for BWOC.
- R1–R4 from the prototype decision become the phase's items: a skill that exposes operations must be executable; markdown without a runtime is `facts`; a chat-only vendor CLI is not a runtime.

## Alternatives considered

- **Fold BWOC into Mind** and ship it as Mind's open engine subset — rejected for now: it loses the standalone spec/compat contract, and 4.0 can still converge later if the boundary proves to be overhead.
- **Keep two independent brands and build BWOC's own eval, fence and consent** — rejected: Mind already ships those (`docs/fence.md`, `docs/eval.md`, `4,620` engine tests), so this duplicates months of work and would leave BWOC with no consumer.
- **Keep the old positioning and only add rules** — rejected: the phase title is the decision; the rules read as arbitrary without it.

## Status / deferred

- Nothing is implemented. 3.19 (skill runtime in the spec, `[runtime]` enforcement warning) is the first item.
- The gate that keeps this honest: within Phase 8, at least one turn must run through a Mind path and a BWOC path that agree — a BWOC runtime skill executed from Mind, or `mind` consuming a BWOC fixture. If that never happens, the infrastructure claim has no consumer and should be withdrawn rather than shipped.

## Related

- `notes/2026-12-25_runtime-skill-prototype.md` — the measurement this phase rests on.
- `docs/en/SKILLS.en.md` — the manifest the `[runtime]` table joins.
- Mind workspace: `~/workspaces/mindbot-platform` (`AGENTS.md`, `projects/mind-dev/docs/{eval,fence}.md`).
