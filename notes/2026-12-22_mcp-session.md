# 2026-12-22 — `bwoc mcp-session` (HV3-5, first step)

One coding session over MCP on stdio, so another agent can hold a conversation
with it. It reuses the harness launch from `bwoc acp`.

## Decisions

- The caller gets no authority: untrusted principal, every permission request
  denied, session rooted at the server's own directory.
- One session and one tool. The server process is the conversation.

## Status / deferred

- Approving tool calls (by the operator elsewhere, or by the caller behind a
  flag) is not built; it is the owner's decision.
- A turn blocks the server, so MCP cancellation is not handled.
- Loopback HTTP and A2A surfaces are not built.
