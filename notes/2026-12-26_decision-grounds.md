# 2026-12-26 — a decision names the words it rests on

Phase 9 item 3.28, to the proposal in `notes/2026-12-25_phase-9-proposal.md` (#670). The council plugin already recorded *what* was decided and who voted; it now records *what the decision rests on*, and a vote says whether a person or an agent cast it.

## What changed

- `modules/plugins/council/council-sangha-7/protocol.sh` —
  - `propose --ground <path[:line]>` (repeatable) records `grounds: [{path, index?}]`. A path must be relative and inside the workspace (`/` and `..` are refused); `path:12` records line 12.
  - `vote --kind agent|human` records `kind` on the vote (default `agent`).
  - `resolve` refuses a decision whose `grounds` are empty, unless `--no-grounds` is passed — which records `grounds_waived: true` rather than pretending the decision had grounds.
- `SPEC.md` and `SPEC.th.md` document the three flags in the verb table, beside `--evidence` and `--rationale`.

## Decisions

- **Grounds are (path, line) pairs, not quotes.** A quote cannot be checked; a path and a line can. It costs the proposer one number.
- **The gate is on `resolve`, not `propose`.** A decision can be opened before its grounds are known — discussions produce them. What must not happen is closing one with nothing behind it.
- **`--no-grounds` is named, recorded, and narrow.** A decision made outside a conversation is legitimate; a record that hides which kind it was is not.
- **`kind` defaults to `agent`.** Existing voters change nothing, and the default is the safe reading: an unlabelled vote is not a person's.

## Status / deferred

- The record shape now carries `grounds`, `grounds_waived` and a per-vote `kind`; the Council Decision Schema section of `PLUGINS.en.md` is the next place to document them (a separate PR, EN/TH).
- 3.29 (one visibility rule per team) follows.
- No renderer shows grounds yet: `list`/`show` emit the record as-is, so the fields are visible but unformatted.

## Related

- `notes/2026-12-25_phase-9-proposal.md` — the proposal these flags follow.
- `notes/2026-12-26_memory-speaker.md` — 3.27, the item before this.
