# 2026-12-26 — the site's palette in the CLI and both terminal UIs

The CLI and the TUIs carried their own colours (cyan accent, pale yellow-green successes, near-invisible `DarkGray` chrome), so the terminal product did not look like `bwoc.bemind.tech`.

## What changed

- `bwoc-core::design::color` now holds the site's palette with the same semantic names: `ACCENT`/`TITLE` saffron `#f5a524`, `TEXT` `#f4f1ea`, `ON_ACCENT` `#1a1203`, `SELECTION_BG` `#2a2f42`, `WORKING`/`SUCCESS` run-green `#34d399`, `IDLE`/`WARNING` `#ffd48a`, `RUNNING`/`USER` grey-blue `#9eadDB`, `STALE` `#7c8296`, `MUTED` `#a6adc0`, `DANGER` `#ff4038`, and a new `SECONDARY` lotus `#e879a8` for "submitted, waiting".
- `ColorToken::fg_escape(bold)` and `design::truecolor()` are new. The escape helper emits the exact RGB on a 24-bit terminal and the named ANSI colour otherwise; the decision is cached in a `OnceLock` and its pure half is tested.
- `bwoc-tui::tone` and a new `bwoc-loop-tui::tone` prefer the RGB half; every hardcoded `Color::*` in both crates now goes through a token (selection backgrounds, activity dots, panes, footers, the loop's task glyphs and plan states).
- `bwoc-cli` builds the banner and help palettes from the tokens instead of literal SGR codes (`bold_cyan` is now `TEXT`, `yellow` is `ACCENT`); the update and what's-new notices use `ACCENT`.

## Decisions

- **Brand first, theme second.** The module's principle 4 used to say terminal UIs always use the `ansi` half. That made a "brand palette" invisible on the terminals most people run, so `tone()` now takes the RGB when the terminal says it can, and falls back to the named colour otherwise. Themes still win on every 16-colour terminal.
- **No new dependency.** `truecolor()` reads `COLORTERM`/`TERM` with `std` only, keeping `bwoc-core` lean.
- **`SECONDARY` for the loop's magenta states** ("submitted, awaiting review", "plan required") rather than overloading `WARNING`: waiting is not a warning. It is the site's lotus, the second voice.

## Verified

- `cargo test -p bwoc-core --lib design` — six tests, including "every token is a colour the site uses" and the truecolor decision.
- `cargo test -p bwoc-cli --bins` 1103 pass; `cargo test -p bwoc-tui --lib` 99 pass; `bwoc-loop-tui` builds; clippy and `cargo fmt --check` clean.
- Real output: `COLORTERM=truecolor bwoc about` emits `38;2;245;165;36`; without it, `1;33`. The chat TUI frame carries `38;2;245;165;36` borders and `48;2;245;165;36` status bar.

## Status / deferred

- The desktop chat (`bwoc-chat`, egui) is a separate repository and reads the `rgb` half; it picks the new values up when it next builds against this crate.
- Agent panes in `bwoc fleet` inherit the same `tone()`.
