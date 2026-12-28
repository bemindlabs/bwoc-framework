# 2026-12-26 — one visibility rule per team

Phase 9 item 3.29, to the proposal in `notes/2026-12-25_phase-9-proposal.md` (#670). 3.27 gave a memory a scope; this says who may see it. Revised 2026-12-28, after 4.1.0 moved the `personal` default into the store (#680).

## What changed

- `crates/bwoc-core/src/team.rs` — `Visibility { see, personal, lift }` on `Team`, optional in the team's file and **skipped when it is the default**, so a team written before 3.29 reads back identically. `allows_personal()` is true only when the team opted into `personal = "with-consent"` **and** `lift = "operator"` — a rule anyone can lift is not a rule. `Team::for_chat_log` finds the team a chat log belongs to.
- `crates/bwoc-deep-memory` — `Filter.exclude_scope` and `search --exclude-scope <scope>`: "everything except this scope" in one call (`--scope` picks one scope, it cannot subtract).
- `crates/bwoc-harness` — a chat session's `memory_search` always excludes `personal`. When the session's team opted in, the session says on stderr that the opt-in has no effect yet.

## Decisions

- **The rule lives in the team's own file,** `.bwoc/teams/<id>.toml`, beside the directory that holds `tasks.jsonl` and `chat.jsonl`. It is the file `bwoc team create` writes.
- **The default needs no file.** `own` + `shared`, `personal` never. Absence, and a file that does not parse, are the safe reading.
- **Only the operator may lift it.** `lift = "anyone"` is accepted as a value but `allows_personal()` refuses it: the field records an intention, the predicate keeps the guarantee.
- **An opt-in is not consent.** The roadmap serves a `personal` memory only with that participant's approval for the one call (3.27), and no session can ask for it. So the opt-in is read and reported, and serves nothing. Dropping the exclusion for a team that opted in would have skipped that approval with any backend that does not hide `personal` by itself.
- **A backend that rejects `--exclude-scope` is asked again without it,** as `mine` already does. The contract in `bwoc-core::deep_memory` has such a backend leave `personal` out of a plain search.

## Bugs surfaced and fixed

- The session looked for `.bwoc/teams/<id>/team.toml`, which nothing writes, so no team's rule was ever read. #676 fixed the same mistake in `bwoc team say`.
- Every `memory_search` in a chat session failed with a backend that rejects unknown flags, because `--exclude-scope` was passed with no second try.

## Status / deferred

- The consent step itself (built in `2026-12-28_personal-memory-consent.md`). It has to settle who answers (the memory's owner, or the operator for them) and what happens afterwards: a session's transcript, tool results included, is mined with `team` scope, and its reply goes to the team's `chat.jsonl`, so a memory served once would otherwise become the team's.
- `see` is recorded and nothing reads it: the team-chat block has no scoped messages, so there is nothing to filter there.

## Related

- `notes/2026-12-26_memory-speaker.md` — 3.27, the scope this rule governs.
- `notes/2026-12-26_decision-grounds.md` — 3.28.
