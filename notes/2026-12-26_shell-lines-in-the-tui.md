# 2026-12-26 — `!` runs a shell command in the chat TUI

The operator asked for the `!` line every other agent CLI has: `! gcloud auth login` should run the command, not send it to the model.

## What changed

- `complete::parse_shell` decides whether a submitted line is a shell line: the first non-space character is `!`, so `wow!` and `hello !world` stay prose. `!` alone answers with a one-line hint.
- `Flow::Shell` carries the line out of the key handler to the event loop, which owns the terminal. `run_shell` leaves the alternate screen and raw mode, runs `sh -c <line>` (or `cmd /C` on Windows) in the session's working directory with the terminal handed over, prints the exit status, waits for Enter, re-enters the screen, clears ratatui's cached buffer and adds one transcript line.
- `/help` lists `!cmd`.

## Decisions

- **The terminal is handed over rather than captured.** The example that asked for this — `gcloud auth login` — prompts and may open a browser; a captured pipe would break it, and an editor or `ssh` needs the screen. So the TUI suspends, the command owns the terminal, and the transcript keeps the status rather than the output (the output was on screen).
- **It runs outside the harness.** The line is the operator's, typed at their own keyboard, so it does not go through the permission policy, the capability gate or the sandbox, and the conversation is untouched: the model sees neither the command nor its output. Sending the output to the model would need a protocol message the harness does not have, and would put unscreened text into the context; left as a deliberate non-goal.
- **`sh -c`, not the user's login shell.** Predictable across machines and matches `run_command`'s shell. A person who needs zsh-specific syntax can name it: `!zsh -c '…'`.

## Verified

- `cargo test -p bwoc-tui` — 101 pass, including the parser and a real `sh -c echo` / `exit 3` through the same `shell_command` the key press uses; clippy and `cargo fmt --check` clean.
- By hand in tmux, `bwoc chat alpha --tui`: `!echo hi-from-bwoc; exit 4` printed the output, said `→ exit 4`, waited for Enter, returned to the TUI with the transcript line, and a bare `!` printed the hint.

## Status / deferred

- Agent panes (`/agents`) have their own input loop and do not take `!` yet.
- The footer still lists only `/ commands` and `@ files`; `!` is discoverable through `/help` and the docs. Adding it to the footer risks pushing `Ctrl-C exit` off a narrow terminal.
