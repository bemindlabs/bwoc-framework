# 2026-12-29 — A chat in the TUI is saved when you quit

The TUI sent `Quit` and killed the harness in the same breath. The harness answers `Quit` with `Bye` and only then runs `deepMemoryCmd … mine`, so an interactive chat never reached deep memory.

## What changed

- `crates/bwoc-tui/src/closing.rs` (new) — `Closing` is a harness that was told to quit. It is polled until it ends, for up to 10 s in total when the TUI quits.
- `crates/bwoc-tui/src/lib.rs`, `session.rs` — every way out hands its harness to `Closing`: `Ctrl-C`, `/quit`, `/new`, `/session`, `/fork`, `/settings`, `/quit` in an agent pane, and the fleet. When the TUI quits, all of them are waited for together.
- `crates/bwoc-harness/src/deep_memory.rs`, `main.rs` — the harness ignores SIGHUP once a chat is over and only the save is left.

## Decisions

- **Wait, then leave it running.** The harness gives `mine` 60 s, and tries twice. Nobody should sit through that to quit, and killing the save would lose it. After 10 s, or at a second `Ctrl-C`, the TUI exits and the harness finishes by itself; its own timeouts end it.
- **The wait stays on the TUI's screen.** In raw mode a second `Ctrl-C` is a key. On the plain terminal it would be SIGINT to the whole group, the save included.
- **SIGHUP only during the save.** When the TUI is the first process of its terminal (a window opened for it, `ssh -t host bwoc …`), its exit hangs up the terminal and killed the background save. Ignoring it for the whole session would let an unattended turn go on after the window closed.
- **A running turn is cancelled first, one `Cancel` per open message.** The harness queues what was typed during a turn and runs it as the next one before it reads `Quit`. A turn that is still running after 3 s is in a tool; the harness is killed as before, and the user is told.
- **A `/settings` restart saves too.** The new runtime may not start, and mining the same text twice stores it once.
- **A harness that is still starting is ended at once.** It has nothing to save and does not read `Quit` yet.
- **After a `Cancel` at a prompt, the rest of the batch is refused without asking.** Each further prompt took the next input line as its answer, so a second `Cancel` or the `Quit` was used up and a typed-ahead message ran as a full turn.

## Alternatives considered

- *Never wait, always save in the background.* A search right after quitting would miss the chat, and a machine that shuts down would lose it.
- *Make `Quit` cancel a turn in the harness.* Piped sessions send a message and `Quit` together and expect the answer.

## Bugs surfaced, not fixed here

- Closing the terminal window ends the harness without a save. The conversation file is kept, so the next quit from that conversation saves it.
- `--fleet` runs every session with the workspace root as its workdir, so an agent's own `deepMemoryCmd` is not read there and nothing is saved.
- A save in the background can still get a `Ctrl-C` when the TUI was started by a script that goes on in the same terminal. Ignoring SIGINT would also stop a `Ctrl-C` from ending a piped chat whose memory backend hangs.
- `bwoc connect` and the daemon's auto-process session also end their harness without waiting for the save; the warm harness waits 2 s.
- A command that is running when its harness is killed goes on by itself.

## Related

- `notes/2026-12-29_memory-search-stores.md`
