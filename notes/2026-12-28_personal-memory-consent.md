# 2026-12-28 — a personal memory, with its owner's consent

The consent step that 3.27 and 3.29 left open: in a team that opted in, the person at the keyboard can let an agent use their own `personal` memories, one answer at a time.

## What changed

- `crates/bwoc-harness/src/deep_memory.rs` — `PersonalMemory`, the `memory_personal` tool: `<cmd> search <q> --by <owner> --scope personal`.
- `crates/bwoc-harness/src/chat_session.rs` — the tool's own path in `dispatch_call`: search, show the owner, ask, and only then tell the model. After a yes, `run_turn` refuses every other tool, and `forget_personal` takes the memory and the answer out of the history.
- `bwoc chat --as <name>`, passed through the TUI and the protocol route to `bwoc-harness --as`.
- The TUI's permission title shows the first line of the detail, so a long one no longer hides the keys. The transcript has all of it.

## Decisions

- **Only the owner is asked, so only the owner's memories are searched.** The roadmap serves a `personal` memory with *that participant's* approval. The session cannot reach anyone who is not at the keyboard, so it searches `--by` the person who is. An operator who approved for others would be easier to use and would not be consent.
- **`--as` is not proof.** Anyone who can start the session can also read the store with `bwoc memory search --scope personal`. The flag says whose memories to ask about; the machine's own accounts decide who gets that far.
- **The owner sees the text, not a request to look.** The search runs first and the prompt carries exactly what the model would get. When nothing is found there is no prompt.
- **A refusal does not say there was something to refuse.** The model reads the same words when nothing was found, the owner declined, or nobody could be asked.
- **One answer, and nothing after it.** A session's history is saved, resumed, compacted and mined with `team` scope, and the reply goes to the team's `chat.jsonl`. Taking only the tool result out would leave the answer that quotes it. So the answer goes too, and other tools are refused between the two, because `memory_write`, a file, another agent or the network would each carry it out of the turn. The cost: the agent does not remember that answer in the next message.
- **A tool of its own** rather than a flag on `memory_search`, so the tool that never asks cannot be talked into returning one.

## Alternatives considered

- Keep the memory for the whole session, and stop saving, mining and posting from then on. Follow-up questions would work, but one yes would cover every later answer, and the rest of the session would be lost on restart.

## Bugs surfaced, not fixed here

- `memory_search` never runs on Linux or macOS. The turn executor marshals only `default_registry` tools and refuses the rest, so the model always gets "cannot run in the isolated turn-executor". `memory_personal` runs in-process, like `webfetch`.
- A chat session mines its transcript as `agent-lead`, the default of `--agent`, not as the agent in the manifest.

## Status / deferred

- `see` is still recorded and not read.
- A person in a connector room cannot be asked: a remote user never approves a tool.

## Related

- `notes/2026-12-26_memory-speaker.md` — 3.27. `notes/2026-12-26_team-visibility.md` — 3.29.
