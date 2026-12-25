# 2026-12-22 — ACP adapter (`bwoc acp`)

An Agent Client Protocol v1 agent on stdio, so an editor can drive a `bwoc`
coding session. It only translates between ACP and `bwoc-harness --chat`.

## What changed

- `crates/bwoc-cli/src/acp.rs`; `runtime::resolve_for`; the `acp` subcommand.

## Decisions

- No new trust tier. Typed text is `local_operator`; a prompt carrying a
  resource is `unknown`.
- The harness argv is a closed list: never headless or unrestricted.
- Client MCP servers, additional directories and images are refused. So are
  `/`, `$HOME` and anything overlapping the bwoc home as `cwd`.
- Permissions are once-only and there is no bypass mode.
- No `Dispatch` seam: the adapter drives the existing chat protocol, so it is
  not a third consumer of turn execution.

## Bugs surfaced and fixed

- The harness asks permission before reporting a tool call, and never reports a
  denied one. The adapter announces the call first.

## Status / deferred

- Checked against a scripted client and a mock model, not against a real editor.
- Not supported: `session/load`, client fs/terminal, ACP diff blocks (the
  harness sends unified diffs, shown as text).
- Builds on working-directory trust (3.17.3).
