# 2026-12-17 — `bwoc inbox` shows trust-gate refusals

The human output now marks a message the daemon's trust gate refused.

## What changed

- `print_envelope` (per-agent list), `print_tagged_envelope` (merged tail) and the `--all` one-line list print `(refused by the trust gate: <reason>; missing: <qualities>)`. In `--all` it sits on the header line, before the body.
- `bwoc inbox --clear` truncates the sibling `inbox.refusals.jsonl` along with the inbox.
- `interconnect/trust.md` and its Thai pair give a `jq` expression that works against the current `--json` shape.

## Decisions

- **Clear the sidecar, not just the inbox.** Refusal records are keyed by byte offset in `inbox.jsonl`. Truncating the inbox alone lets a later message land at an offset with a stale record, and the display would then label a delivered message as refused.
- **Header line in `--all`.** That list prints one (possibly multi-line) message per entry; a note at the end of a long body is off-screen.
- **`--json` is unchanged.** The `refused` field was already there.

## Status / deferred

- `--watch` does not show the note: the tail readers print lines straight from the file and do not merge the sidecar, and the daemon writes the refusal record after it reads the line. A watcher still sees a refused request as an ordinary one.
- The offset join still trusts the offset alone. Clearing keeps the two files in step; a record whose `envelopeTs`/`envelopeFrom` disagree with the envelope is not detected.
