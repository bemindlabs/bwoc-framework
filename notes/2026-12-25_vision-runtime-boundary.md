# 2026-12-25 — VISION: what "not a locked-in runtime" means after 4.0.0

Phase 8 makes a runtime mandatory for an *agent* while leaving the CLI usable without one. The Non-Goal said only the first half, so it could be read as contradicting the phase.

## What changed

- `VISION.md` and `VISION.th.md`, Non-Goals, bullet "Not a locked-in runtime": the CLI needs no model API and a bare session runs without `bwoc-harness`; an *agent* — a long-lived identity with skills and memory — needs a runtime it can be run by, from 4.0.0 on. An agent that cannot be run is an artifact, not an agent.

## Decisions

- **Clarify, do not reverse.** The original intent holds: BWOC is not a runtime you are locked into, and the runtime stays opt-in per machine and per model. What changed is that "agent" is now a stronger word than it was in 3.x, where a folder of prose could pass for one.
- **The README needs no change.** It already describes `bwoc-harness` as the session runtime and makes no "not a runtime" claim; only VISION carried the ambiguity.

## Status / deferred

- The Phase 8 4.0.0 row in `docs/*/ROADMAP.*` (on the #655 branch, not in `main` yet) still says the Non-Goals "describe BWOC as not-a-runtime". Once both land, that half of the row reads as done; the removal of the 3.2-deprecated entry points is what remains.

## Related

- `docs/en/ROADMAP.en.md` Phase 8 — items 3.20 (doctor confirms the runtime) and 3.24 (a worker may itself lead).
