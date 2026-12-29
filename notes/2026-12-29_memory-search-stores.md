# 2026-12-29 — `bwoc memory search --tier 2` reads every store of the agent

A search from the workspace root did not find what a chat had saved. `deepMemoryCmd` runs in whatever directory its caller is in, and the default store path is relative, so the same agent had more than one store.

| Started by | Store (default path) |
|---|---|
| `bwoc run`, piped `bwoc chat`, `bwoc spawn` | `agents/<name>/.bwoc/deep-memory.db` |
| chat TUI, `bwoc connect` | `<where it was started>/.bwoc/deep-memory.db` |
| `bwoc memory search`, `wake-up`, `mine` | `<current directory>/.bwoc/deep-memory.db` |

## What changed

- `crates/bwoc-cli/src/deep_memory_cmd.rs` — `store_dirs` lists the directories (the agent's, the workspace, the current one) where the store file exists, and `search` runs the command in each.

## Decisions

- **Read both, move nothing.** Pinning the command to the agent's directory everywhere is the cleaner end state, but agents already have memories in the workspace store, and a session would stop recalling them until someone merged two SQLite files.
- **Only where a store file exists.** Otherwise the reference backend would create an empty one, and a backend that keeps its store elsewhere would answer twice. With no known file, the command runs in the current directory, as before.
- **Lists are not merged.** The contract returns text, so the CLI cannot rank across stores. A session that saved in both shows up twice.
- **A script of the agent's directory runs only there.** The trust check hashes that file; from the root, `sh ./mem.sh` would have run another one.
- **`personal` is unchanged.** Each store gets the same filter, and the backend leaves `personal` out unless `--scope personal` is given.

## Bugs surfaced, not fixed here

- The chat TUI kills the harness right after sending it `quit`, so the `mine` at session end does not run and an interactive chat leaves nothing in deep memory (`crates/bwoc-tui/src/lib.rs`, after `event_loop`). What compaction saved during the session is kept.
- A session still recalls from one store only, the one of the directory it was started from.
- `bwoc memory wake-up` and `mine` still use the store of the current directory.

## Related

- `notes/2026-12-28_memory-search-in-session.md`
