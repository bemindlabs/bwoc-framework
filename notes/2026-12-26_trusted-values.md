# 2026-12-26 — Trusted directories remember their values

Trust was a line in `trusted-dirs`: it said "this directory", not "what this directory said when I looked". A few values in its files take effect outside the sandbox, so an edit made later by a sandboxed command had the same standing as the operator's own.

## What changed

- `bwoc_core::trusted_values` holds the values (`deepMemoryCmd`, `cliCmd`, `baseUrl`, project `endpoint`) and the record, `~/.bwoc/trusted-values.jsonl`.
- `bwoc-harness` records a listed directory at start-up, before anything runs in it. Every other place only compares: `Manifest::endpoint`, the project config, the harness's deep memory, `bwoc memory --tier 2` and `bwoc connect`.
- `cliCmd` had no trust check in `bwoc connect`. It has one now, except for the vendor CLIs found on `PATH`.
- `bwoc workspace trust [PATH]` accepts the current values.

## Decisions

- **Record on first use.** Directories are already listed, and there was no command to list them with. Asking for all of them again would teach people to accept without reading.
- **Values, not a hash of the file.** The message can say what changed, and an unrelated manifest edit (a new model, say) costs nothing.
- **Hash the program too, when it is in the directory.** Otherwise the name stays the same while the content changes. The value of a `--long` option is skipped, because a data file goes there.
- **The hash function is passed in.** `bwoc-core` carries no crypto dependency.
- **A damaged record is an error.** Read as "no record", it would switch the check off.

## Alternatives considered

- Making the files read-only for every command, as in unattended directories: a command could then not create a file at the top of any project, which stops ordinary builds.

## Verified

- Unit tests for the record; the harness binary run against a changed command, an added one and an edited program; the same steps on 4.3.0 run the changed command.
