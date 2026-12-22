# 2026-12-22 — Working-directory trust (3.17.3)

A working directory can be a repository someone else wrote. Its files can no
longer, by themselves, run a program or widen the session's permissions.

## What changed

- New `crates/bwoc-harness/src/workdir_trust.rs`: a directory is trusted when
  its absolute path is a line in `~/.bwoc/trusted-dirs`, or the process sets
  `BWOC_TRUST_WORKDIR=1`.
- Untrusted: `deepMemoryCmd` is not run, and `.bwoc/harness-policy.toml` can
  only tighten the default policy.
- `deepMemoryCmd` runs with a scrubbed environment even when trusted.

## Decisions

- Exact-path match: trusting a directory does not trust what is inside it.
- Patch release, although it changes behaviour: action is needed by anyone
  relying on Tier 2 memory or a permissive project policy.

## Status / deferred

- A project `.bwoc/config.toml` can still select the model endpoint. To review.

## Related

- `docs/en/HARNESS.en.md`, "Working-directory trust".
