# 2026-12-25 — a runtime skill must be trusted at this exact content

Phase 8 item 3.22, implemented to the shape proposed in `notes/2026-12-25_skill-trust-proposal.md` and approved by the owner: **hash-pinned**, list in `~/.bwoc/trusted-skills`, a stub rather than a dropped operation for the sibling item.

## What changed

- `crates/bwoc-core/src/skill_trust.rs` — the list format and what a fingerprint covers. `canonical_bytes` is length-prefixed and tagged so two different skills cannot collide by concatenation; `is_listed` / `listed_hash_for` / `forget` parse `<sha256>  <absolute-dir>` with `#` comments, exact match after `canonicalize()`.
- `crates/bwoc-harness/src/skill.rs` — `SkillTool::load` verifies the fingerprint and refuses with the new hash, the command to trust it, and the exact line to add; `load_unchecked` exists for tests only. The schema file's bytes are kept because they are part of the hash.
- `crates/bwoc-cli/src/skill.rs` + `main.rs` — `bwoc skill trust|untrust <name|dir>`; the directory is canonicalized once so a relative invocation writes the same entry an absolute one would match, and `trust` prints what it approved (run line, files, timeout, fingerprint).
- `docs/{en,th}/SKILLS.*.md` — the rule and the two commands, in both languages.

## Decisions

- **Hash-pinned, not path-only** (owner decision). A path-only list would let an edited script keep an approval it was never given; the list that already gates workdirs is the right *shape*, not the right *key*.
- **What is hashed** — script, input schema, `run`, `files`, `timeout_secs`. Not `SPEC.md`, `description`, `maturity`, `[contract]`: prose cannot run, and requiring re-approval for a typo trains operators to approve blind.
- **Where the check lives** — `SkillTool::load`, the one choke point behind `--skill`, `--skill-run` and `bwoc skill run`. The CLI never verifies on its own.
- **Who writes the list** — only the CLI, on a person's behalf. The harness reads it and never writes it, so a model cannot approve its own skill.
- **`BWOC_TRUST_SKILL=1`** exists for CI and eval fixtures, mirroring `BWOC_TRUST_WORKDIR`; the harness integration tests use it for their temp fixtures, which is also the only way those fixtures can run.

## Status / deferred

- A trusted skill is not a *safe* skill: the jail still decides what it can reach (no shell, no network, private tempdir unless `files = "worktree"`, bounded timeout). Trust decides whether it runs at all.
- The five shipped skills have no `[runtime]`, so nothing in the repo needs trusting today; the prototype skill must be trusted before `bwoc skill run` works on it.
- 3.21 (`facts` + `migrate --to 4`, stub outcome per the same decision) is next.

## Related

- `notes/2026-12-25_skill-trust-proposal.md` — the proposal this implements.
- `docs/en/ROADMAP.en.md` Phase 8, item 3.22.
