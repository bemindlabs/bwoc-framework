# 2026-12-25 — `bwoc doctor` reports per-agent runtime resolution

Phase 8 item 3.20. The owner chose `bwoc doctor` over a new manifest field: an agent's runtime is already recorded — as the `backend` in `.bwoc/agents.toml` — so the framework can report on it without breaking the 3.0 manifest schema.

## What changed

- `crates/bwoc-cli/src/doctor.rs` — `check_agent_runtimes`, one result per active agent: an unknown backend warns; a vendor-CLI backend (`claude`, `agy`, `codex`, …) warns that the agent runs its own tools and therefore has no BWOC runtime, sandbox or skills; a harness-driven backend (`ollama`, `litellm`, `openai-compatible`, `anthropic`, …) passes when `bwoc-harness` is found and warns when it is not.
- ROADMAP Phase 8, 3.20 row (EN + TH) now states the doctor mechanism instead of a manifest key.

## Decisions

- **No `backend` key in `config.manifest.json`.** Real manifests carry only `primaryModel`; the backend lives in the registry. Adding a manifest field would be a 3.0 schema break for a value that already exists, and it would have to be kept in sync with `agents.toml`.
- **The registry's backend decides, not the model id.** A model name says nothing reliable about whether BWOC can drive it; the backend enum does, because `cli_name().is_some()` is exactly "this execs somebody else's agent loop".
- **WARN now, violation at 4.0.0.** Six of the ten agents in `~/workspaces/bwoc` run the `claude` CLI today; failing them now would block the fleet on the decision the major exists to make.

## Status / deferred

- `check_agent_runtimes` has no `--auto` fix: moving an agent to a harness backend changes how it runs, so it stays the operator's call.
- 3.19 (skill `[runtime]` in the spec and in `check`) is in review; this change does not depend on it.

## Related

- `docs/en/ROADMAP.en.md` Phase 8 — the phase both items belong to.
- `crates/bwoc-cli/src/spawn.rs` — `Backend::cli_name`, the classification this uses.
