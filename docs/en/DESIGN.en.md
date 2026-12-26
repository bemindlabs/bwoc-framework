---
title: Design System
parent: English
nav_order: 14
---

# Design System — tokens for BWOC's user interfaces

The single source of truth is **`bwoc-core::design`** (`crates/bwoc-core/src/design.rs`). Its palette is the one on `bwoc.bemind.tech` (`bwoc-site/src/styles/base.css`), so the CLI, both terminal UIs and the site read as one product. Consumers: `bwoc` output (banners, notices), `bwoc chat --tui` and `bwoc fleet` (`bwoc-tui`), `bwoc loop` (`bwoc-loop-tui`), and the desktop chat (`bwoc-chat`, egui, which uses the `rgb` half). Before tokens, each hardcoded its own palette and they drifted — yellow meant three different things on one screen, "muted" text was sometimes near-invisible, and two activity states shared a glyph.

Tokens are **plain data** (no ratatui/egui types) so `bwoc-core` stays dependency-lean and any frontend can consume them.

## Principles

1. **Redundant coding** — a state is never colour-only: every status pairs a *distinct glyph* with a label. The activity glyph set is pairwise distinct, guarded by a unit test.
2. **Signal economy** (Mattaññutā) — zero renders as `—`; attention indicators appear only when non-zero. Surface only what matters.
3. **One meaning per colour per screen** — selection must not reuse the idle/title hue (guarded by a test).
4. **Theme respect, brand first.** A terminal that advertises 24-bit colour (`COLORTERM=truecolor`/`24bit`, or `TERM=*direct*`) gets the token's exact `rgb`; every other terminal gets the `ansi` half, so the user's theme still decides the shade. Pixel UIs (egui) always use `rgb`. The CLI's line output uses `ColorToken::fg_escape`, which makes the same choice.

## Colour tokens (`design::color`)

Each token is a `ColorToken { ansi, rgb }` — pick by **role**, never by hue.

| Token | Role | Site source | ANSI | RGB |
|---|---|---|---|---|
| `ACCENT` | brand/interaction accent — active-pane borders, key labels, counts | `--saffron` | Yellow | `F5A524` |
| `TITLE` | product title / banner wordmark | `--saffron` | Yellow | `F5A524` |
| `TEXT` | primary text that is not a state | `--fg` | White | `F4F1EA` |
| `ON_ACCENT` | text drawn on `ACCENT` (status bar, selected command) | `--on-accent` | Black | `1A1203` |
| `SELECTION_BG` / `SELECTION_FG` | selected row (deliberately **not** saffron) | `--border` / `--fg` | Blue / White | `2A2F42` / `F4F1EA` |
| `WORKING` | session actively doing work | `--run` | Green | `34D399` |
| `IDLE` | live session, no recent output | trust shell | Yellow | `FFD48A` |
| `RUNNING` | process up (distinct from WORKING) | model dots | Cyan | `9EADDB` |
| `STALE` | marker present, process gone | scene muted | Gray | `7C8296` |
| `MUTED` | de-emphasised but readable (floors at Gray, never DarkGray) | `--fg-dim` | Gray | `A6ADC0` |
| `SUCCESS` / `WARNING` / `DANGER` | outcomes | `--run` / trust shell / unsigned envelope | Green / Yellow / Red | `34D399` / `FFD48A` / `FF4038` |
| `SECONDARY` | submitted and waiting; a second voice that is neither pass nor fail | `--lotus` | Magenta | `E879A8` |
| `USER` / `SYSTEM` | chat transcript roles | model dots / `--fg-dim` | Blue / Gray | `9EADDB` / `A6ADC0` |

A test holds every token to a value the site actually uses.

## Glyph tokens (`design::glyph`)

| Token | Glyph | Meaning |
|---|---|---|
| `ACTIVITY_WORKING` | `◉` | actively working |
| `ACTIVITY_IDLE` | `◑` | live, no recent output |
| `ACTIVITY_RUNNING` | `●` | process up |
| `ACTIVITY_STALE` | `○` | marker present, process gone |
| `ACTIVITY_NONE` | `—` | no session |
| `RUNTIME_ALIVE` / `RUNTIME_DEAD` | `●` / `○` | daemon liveness |

## Spacing & typography (`design::space`)

| Token | Value | Meaning |
|---|---|---|
| `MESSAGE_GAP` | `8.0` | vertical gap between transcript messages (egui points) |
| `LINE_HEIGHT_FACTOR` | `1.4` | body line height ÷ font size — room for stacked Thai vowel/tone marks |

## Consuming tokens

**ratatui** — each TUI carries this ~20-line `tone()` mapper: the exact RGB on a 24-bit terminal, the named colour otherwise.

```rust
use bwoc_core::design;
fn tone(t: design::ColorToken) -> Color {
    if design::truecolor() { let (r, g, b) = t.rgb; return Color::Rgb(r, g, b); }
    match t.ansi { Ansi::Yellow => Color::Yellow, /* … */ }
}
// e.g.
Style::default().fg(tone(design::color::ACCENT))
```

**Line-oriented CLI output** — `ColorToken::fg_escape(bold)` returns the SGR sequence, choosing RGB or the named colour the same way.

```rust
print!("{}BWOC{}", design::color::TITLE.fg_escape(true), "\x1b[0m");
```

**egui** — use the `rgb` half directly:

```rust
let (r, g, b) = design::color::USER.rgb;
egui::Color32::from_rgb(r, g, b)
```

Changing the palette is a one-file edit in `design.rs`; the invariant tests (glyphs pairwise distinct, selection ≠ idle/title hue, muted ≠ DarkGray) keep the principles enforced.

## See also

- `crates/bwoc-core/src/design.rs` — the tokens + invariant tests.
- [`HARNESS.en.md`](HARNESS.en.md) — the runtime behind the chat UIs.
