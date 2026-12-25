# 2026-12-25 — proposal: trusting a skill by content hash

Phase 8 item 3.22 says a skill with `[runtime]` "needs one explicit operator decision, remembered per skill and content hash". This is the proposal for that mechanism. **Nothing here is implemented.** It is written down so the decision can be made against a concrete shape, and so the shape matches the trust mechanism the framework already has.

## What exists

`crates/bwoc-core/src/workdir_trust.rs` already answers "may this directory's files do something to me?" for working directories and, since 3.18.1, for an agent whose `baseUrl` points at another machine:

- list: `$BWOC_HOME/trusted-dirs`, else `~/.bwoc/trusted-dirs`;
- one absolute path per line, `#` comments, exact match after `canonicalize()` — trusting a directory does not trust what is beneath it;
- per-process override `BWOC_TRUST_WORKDIR=1`, for CI and supervised daemons;
- the refusal message names the exact line to add.

A skill is a different question: the directory can stay where it is while its **code** changes under you. A path-only list would let an edited `run.py` keep its approval, which is the one thing `[runtime]` must not allow.

## Proposed shape

**List.** `$BWOC_HOME/trusted-skills`, else `~/.bwoc/trusted-skills`, mode 600. One entry per line:

```
<sha256-hex>  <absolute-skill-dir>
```

Hash first so a path containing spaces still parses from the right; two spaces so it cannot be read as a path. `#` comments, blank lines skipped — the same parser habit as `trusted-dirs`.

**What is hashed.** Exactly the bytes the loader uses, so the hash means "this is the code that will run":

1. the `script` file's bytes,
2. the `input` schema file's bytes,
3. the `[runtime]` values that change behaviour: `run`, `files`, `timeout_secs`.

Not hashed: `SPEC.md`, `description`, `maturity`, `[contract]` — prose and metadata cannot run, and re-approving a typo fix would train operators to approve without reading. The skill's **name** is not hashed either; the path in the entry pins which directory was approved.

**Where the check runs.** Inside `SkillTool::load`, the single choke point every path goes through (`bwoc-harness --skill`, `--skill-run`, and `bwoc skill run` which shells out to the harness). One check, no path that can skip it.

**Refusal.** `SkillTool::load` fails with the reason and the fix, in the same voice as `workdir_trust`:

```
skill /path/to/scorer: not trusted on this machine.
  approved for a different content (hash a1b2…); the script or its [runtime] changed.
  Trust it with:  bwoc skill trust /path/to/scorer
  or add this line to ~/.bwoc/trusted-skills:
  <new-hash>  /path/to/scorer
```

**The decision itself.** `bwoc skill trust <dir>` prints what it is about to trust — the resolved directory, the hash, and the three hashed inputs — then appends the line. `bwoc skill untrust <dir>` removes every entry for that directory. Both print the line they wrote or removed, so the change is auditable in shell history and in the file.

**Override.** `BWOC_TRUST_SKILL=1`, per process, mirroring `BWOC_TRUST_WORKDIR`. It exists for CI and for the eval fixtures, not for a shell.

## The decision this proposal asks for

| Question | Recommendation |
|---|---|
| Hash-pinned, or path-only like `trusted-dirs`? | **Hash-pinned.** A path-only list turns "approve once" into "approve forever", which is exactly the gap `[runtime]` introduces. |
| What is in the hash? | Script + schema + `[runtime]` values. Not prose, not metadata. |
| Where does the hash live? | The operator's home, beside `trusted-dirs`; never in the workspace, which the skill itself may write. |
| Who can add an entry? | Only the CLI on a human's behalf; the harness never writes the list. A model cannot approve its own skill. |

## What this does not cover

- **What a trusted skill may do at run time.** That stays the jail's business: no shell, no network, `files = "none"` unless asked, a bounded timeout. Trust decides *whether it runs*, not *what it can reach*.
- **Skills already in a workspace's `modules/skills/`.** They are the operator's own files; whether they need trust at all is part of the question above (recommendation: yes, once per hash, so a workspace pulled from someone else is not silently executable).
- **Trust between agents.** Phase 9 and the existing daemon gate; not this.

## Status / deferred

- Implementation is one new module beside `workdir_trust.rs`, a `bwoc skill trust|untrust` pair, and a call in `SkillTool::load`. Small enough to land as a single PR once the table above is agreed.
- Roadmap: `docs/en/ROADMAP.en.md` Phase 8 item 3.22.
