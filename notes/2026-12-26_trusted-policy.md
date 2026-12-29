# 2026-12-26 — The permission policy is remembered too

The record from 4.3.1 covers programs and addresses. The permission policy of a trusted directory is the same kind of value: the operator read it once, and it is a file in the directory.

## What changed

- `trusted_values::current` also returns the policy's settings, one entry each: `default_mode`, `tools.<name>`, `patterns`.
- `Policy::accepted` holds the recorded policy when the file is no longer that one. `resolve_mode` takes the stricter answer of the two, and the fallback for an unanswered `ask` does the same with the two default modes.
- `workdir_trust::limit` replaces the same block in the batch and chat paths.
- `trusted_values::accept_value` lets `/settings endpoint` update the record. 4.3.1 missed that BWOC itself writes that value.

## Decisions

- **The stricter of the two, not the untrusted rule.** Treating a changed file as untrusted would deny every tool in `bwoc run` after a one-line edit, which stops a fleet that works at night. This way only the new permission is missing.
- **Settings, not a hash.** A comment, a reformat or `bwoc migrate` stamping `schema_version` is not a change, and the message can name the setting.
- **Entries have a version.** A 4.3.1 record has no policy in it, which must not read as "there was no policy".

## Verified

- Unit tests for the record, for the two policies together and for the unanswered `ask`; the harness binary for the message; by hand with a model that asks for a tool the edited policy allows.
