# 2026-12-28 — `memory_search` runs during a session

On Linux and macOS the model always got "cannot run in the isolated turn-executor" from `memory_search`, in chat and in `bwoc run`. The tool was added on 2026-06-05 (#205), and the executor that refuses everything outside `default_registry` came four days later (#238).

## What changed

- `crates/bwoc-harness/src/turn_executor.rs` — `execute_proceeded`, which chat and the batch loop share, runs `memory_search` in the parent. Every other tool that cannot be marshalled is still refused.
- `crates/bwoc-harness/src/deep_memory.rs` — `invoke` checks the directory's trust and the recorded command before every run. `MemorySearch` always leaves `personal` out, in batch too. A query cannot start with `-`.

## Decisions

- **In the parent, not in the child.** The child has no network, so a backend with an embedding server cannot answer, and it cannot reach a store outside the worktree. Opening either for the child would open it for every tool.
- **What this gives up.** The backend runs outside the sandbox during a turn. The harness already ran it that way at session start, on compaction and at session end. New is that the model picks the moment and the query text.
- **So the check moved into every run.** With `deepMemoryCmd: "sh ./mem.sh"`, an agent that may write files could edit `mem.sh` and then have `memory_search` run it unsandboxed. The same held for the `mine` at session end. The recorded hash now decides each time. With `BWOC_TRUST_WORKDIR=1` nothing is compared, as documented.
- **Capability gate unchanged.** After untrusted content is in the conversation, `memory_search` still needs an Allow in chat and is denied in a headless or batch session.

## Bugs surfaced, not fixed here

- A chat session mines its transcript as `agent-lead`, the default of `--agent`, not as the agent in the manifest.
