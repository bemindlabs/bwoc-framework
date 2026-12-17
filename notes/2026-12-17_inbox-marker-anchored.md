# 2026-12-17 — The inbox auto-reply marker is anchored

The template's Claude `Stop` hook now replies only to a marker that starts the prompt and names a message this agent actually received.

## What changed

- `re.search` over the whole prompt became an anchored `re.match`, tolerant of leading whitespace.
- The hook now looks the `messageId` up in the agent's own `.bwoc/inbox.jsonl` and requires the same `from`. No match, no reply.
- The marker is read from the most recent user event **that carried text**. After a tool call the latest user event is the tool result, whose text is empty, so every reply from a turn that used a tool was being dropped.
- `interconnect/messaging.md` and its Thai pair quote the pattern the code uses, and describe the inbox check.

## Decisions

- **Anchor, then verify.** Anchoring alone still lets a pasted block whose first line is a marker send 4,000 characters of the agent's answer to that sender. Requiring the id to exist from that sender removes the forged case without a signature.
- **Leading whitespace is tolerated.** A queued message or an attachment block can put text before the marker in some hosts; the cost is one more accepted shape, and the inbox check still applies.
- **Fail closed on an unreadable inbox.** A missing or unreadable `inbox.jsonl` sends nothing.

## Status / deferred

- A message the daemon refused is still in `inbox.jsonl`, so its id passes this check. The hook does not consult `inbox.refusals.jsonl`.
- A real marker that is not at the start (prefixed by other text) now drops the reply silently. No diagnostic line is written for that case.
