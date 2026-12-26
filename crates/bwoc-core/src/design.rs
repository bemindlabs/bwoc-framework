//! Design tokens — the single source of truth for the colours, glyphs, and
//! spacing BWOC's user interfaces render with.
//!
//! Three UIs consume these tokens: `bwoc dashboard` (ratatui), `bwoc chat
//! --tui` (ratatui, the `bwoc-tui` crate), and the desktop chat (`bwoc-chat`,
//! egui). Before this module each hardcoded its own palette, which drifted:
//! yellow meant three different things in one screen, "muted" was sometimes
//! near-invisible `DarkGray`, and two activity states shared a glyph.
//!
//! ## Shape
//!
//! Tokens are **plain data** — no ratatui/egui types — so `bwoc-core` stays
//! dependency-lean and every frontend can consume them:
//!
//! - a [`ColorToken`] carries both an [`Ansi`] name (terminal UIs map it to
//!   their backend's *named* colour, so the user's terminal theme is
//!   respected) and an `rgb` value (pixel UIs like egui use it directly).
//! - glyphs are `&'static str` so a TUI cell and an egui label use the same
//!   character.
//! - spacing/typography are plain `f32` (egui points; TUIs take what maps).
//!
//! ## Principles (drawn from the dashboard's own conventions)
//!
//! 1. **Redundant coding** — a state is never colour-only: every status pairs
//!    a distinct glyph with a label ([`glyph`] keeps the activity set pairwise
//!    distinct; there is a test for it).
//! 2. **Signal economy** — zero renders as "—", attention indicators appear
//!    only when non-zero (Mattaññutā: surface only what matters).
//! 3. **One meaning per colour per screen** — selection no longer reuses the
//!    idle/title yellow; muted text floors at `Gray`, never `DarkGray`-on-dark.
//! 4. **Theme respect** — terminal UIs use the `ansi` half so user themes
//!    apply; only pixel UIs use the `rgb` half.

/// The 16-colour ANSI palette by name. Terminal frontends map these to their
/// own colour type (e.g. `ratatui::style::Color`) so the terminal theme keeps
/// authority over the exact shade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ansi {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    Gray,
    DarkGray,
    White,
}

/// One semantic colour token: the terminal-theme-respecting [`Ansi`] name and
/// the exact RGB pixel UIs render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorToken {
    pub ansi: Ansi,
    pub rgb: (u8, u8, u8),
}

impl ColorToken {
    /// The SGR foreground parameter for the terminal-theme half: `30`–`37`,
    /// `90` or `97`.
    pub fn ansi_fg(&self) -> u8 {
        match self.ansi {
            Ansi::Black => 30,
            Ansi::Red => 31,
            Ansi::Green => 32,
            Ansi::Yellow => 33,
            Ansi::Blue => 34,
            Ansi::Magenta => 35,
            Ansi::Cyan => 36,
            Ansi::Gray => 37,
            Ansi::DarkGray => 90,
            Ansi::White => 97,
        }
    }

    /// An SGR foreground escape for line-oriented output (the CLI's banners and
    /// notices): the exact brand RGB on a 24-bit terminal, the named colour
    /// everywhere else, so a plain terminal still shows the right hue family.
    pub fn fg_escape(&self, bold: bool) -> String {
        let mut s = String::from("\x1b[");
        if bold {
            s.push_str("1;");
        }
        if truecolor() {
            let (r, g, b) = self.rgb;
            s.push_str(&format!("38;2;{r};{g};{b}m"));
        } else {
            s.push_str(&format!("{}m", self.ansi_fg()));
        }
        s
    }
}

/// Does this terminal ask for 24-bit colour? `COLORTERM=truecolor|24bit` is what
/// modern emulators set; `TERM=*direct*` covers the rest. Cached: it is read on
/// every frame of a TUI.
pub fn truecolor() -> bool {
    use std::sync::OnceLock;
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        truecolor_from(
            std::env::var("COLORTERM").ok().as_deref(),
            std::env::var("TERM").ok().as_deref(),
        )
    })
}

/// The decision behind [`truecolor`], pure so it can be tested.
fn truecolor_from(colorterm: Option<&str>, term: Option<&str>) -> bool {
    matches!(colorterm, Some("truecolor" | "24bit"))
        || term.is_some_and(|t| t.contains("direct") || t.contains("truecolor"))
}

/// Semantic colour tokens. Names describe **meaning**, not hue — frontends
/// must pick by role so a palette change stays a one-file edit.
///
/// The values are the palette of `bwoc.bemind.tech` (`bwoc-site/src/styles/base.css`),
/// so a terminal, the site and the desktop app read as one product: saffron for
/// what the operator acts on, lotus for the second voice, run-green for health,
/// warm off-white for text.
pub mod color {
    use super::{Ansi, ColorToken};

    /// Brand/interaction accent: borders of the active pane, key labels,
    /// hotkey counts, links. The site's saffron.
    pub const ACCENT: ColorToken = ColorToken {
        ansi: Ansi::Yellow,
        rgb: (0xF5, 0xA5, 0x24),
    };
    /// Product title / banner heading — the same saffron, read as the wordmark.
    pub const TITLE: ColorToken = ColorToken {
        ansi: Ansi::Yellow,
        rgb: (0xF5, 0xA5, 0x24),
    };
    /// Primary text that must read as text, not as a state: the site's `--fg`.
    pub const TEXT: ColorToken = ColorToken {
        ansi: Ansi::White,
        rgb: (0xF4, 0xF1, 0xEA),
    };
    /// Text drawn on `ACCENT` (`--on-accent`: dark brown, not black).
    pub const ON_ACCENT: ColorToken = ColorToken {
        ansi: Ansi::Black,
        rgb: (0x1A, 0x12, 0x03),
    };
    /// Selected-row background — the site's `--border`, a raised slate that keeps
    /// the accent free for the row that has focus. Deliberately NOT saffron.
    pub const SELECTION_BG: ColorToken = ColorToken {
        ansi: Ansi::Blue,
        rgb: (0x2A, 0x2F, 0x42),
    };
    /// Selected-row foreground (readable on `SELECTION_BG`).
    pub const SELECTION_FG: ColorToken = ColorToken {
        ansi: Ansi::White,
        rgb: (0xF4, 0xF1, 0xEA),
    };
    /// Activity: a session actively doing work — the site's `--run` green.
    pub const WORKING: ColorToken = ColorToken {
        ansi: Ansi::Green,
        rgb: (0x34, 0xD3, 0x99),
    };
    /// Activity: a live session with no recent output.
    pub const IDLE: ColorToken = ColorToken {
        ansi: Ansi::Yellow,
        rgb: (0xFF, 0xD4, 0x8A),
    };
    /// Activity: a process that is up (distinct from `WORKING`). The scene's
    /// cool grey-blue, which is also how the model dots read.
    pub const RUNNING: ColorToken = ColorToken {
        ansi: Ansi::Cyan,
        rgb: (0x9E, 0xAD, 0xDB),
    };
    /// Activity: a marker whose process is gone. `Gray`, never `DarkGray`.
    pub const STALE: ColorToken = ColorToken {
        ansi: Ansi::Gray,
        rgb: (0x7C, 0x82, 0x96),
    };
    /// De-emphasised text that must still be readable — the site's `--fg-dim`.
    /// Floors at `Gray`; `DarkGray` on a dark terminal is near-invisible.
    pub const MUTED: ColorToken = ColorToken {
        ansi: Ansi::Gray,
        rgb: (0xA6, 0xAD, 0xC0),
    };
    /// Positive outcome / healthy.
    pub const SUCCESS: ColorToken = ColorToken {
        ansi: Ansi::Green,
        rgb: (0x34, 0xD3, 0x99),
    };
    /// Needs attention soon (non-fatal) — the trust shell's warm pale tint.
    pub const WARNING: ColorToken = ColorToken {
        ansi: Ansi::Yellow,
        rgb: (0xFF, 0xD4, 0x8A),
    };
    /// Errors / refusals / destructive — the red an unsigned envelope bounces in.
    pub const DANGER: ColorToken = ColorToken {
        ansi: Ansi::Red,
        rgb: (0xFF, 0x40, 0x38),
    };
    /// A second voice that is neither success nor failure: submitted and
    /// waiting, an agent the operator has not opened. The site's lotus.
    pub const SECONDARY: ColorToken = ColorToken {
        ansi: Ansi::Magenta,
        rgb: (0xE8, 0x79, 0xA8),
    };
    /// The human's own messages in chat transcripts.
    pub const USER: ColorToken = ColorToken {
        ansi: Ansi::Blue,
        rgb: (0x9E, 0xAD, 0xDB),
    };
    /// System/meta lines in chat transcripts.
    pub const SYSTEM: ColorToken = MUTED;
}

/// Status glyphs. The activity set is **pairwise distinct** so state reads
/// without relying on colour (a11y) — guarded by a test below.
pub mod glyph {
    /// Session actively working.
    pub const ACTIVITY_WORKING: &str = "◉";
    /// Live session, no recent output.
    pub const ACTIVITY_IDLE: &str = "◑";
    /// Process up.
    pub const ACTIVITY_RUNNING: &str = "●";
    /// Marker present, process gone.
    pub const ACTIVITY_STALE: &str = "○";
    /// Live session waiting on the operator (herdr `blocked`).
    pub const ACTIVITY_BLOCKED: &str = "◆";
    /// Live session finished, not yet looked at (herdr `done`).
    pub const ACTIVITY_DONE: &str = "✓";
    /// No session at all.
    pub const ACTIVITY_NONE: &str = "—";

    /// Daemon liveness, detail views: alive / not running.
    pub const RUNTIME_ALIVE: &str = "●";
    pub const RUNTIME_DEAD: &str = "○";
}

/// Spacing and typography. Values are egui points; terminal UIs take the
/// concepts (not the pixel values).
pub mod space {
    /// Vertical gap between transcript messages.
    pub const MESSAGE_GAP: f32 = 8.0;
    /// Line height as a multiple of font size for body text. ~1.4 leaves room
    /// for stacked Thai vowel/tone marks that default font metrics clip.
    pub const LINE_HEIGHT_FACTOR: f32 = 1.4;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_glyphs_are_pairwise_distinct() {
        // Redundant coding: state must read from the glyph alone.
        let set = [
            glyph::ACTIVITY_WORKING,
            glyph::ACTIVITY_IDLE,
            glyph::ACTIVITY_RUNNING,
            glyph::ACTIVITY_STALE,
            glyph::ACTIVITY_BLOCKED,
            glyph::ACTIVITY_DONE,
            glyph::ACTIVITY_NONE,
        ];
        for (i, a) in set.iter().enumerate() {
            for b in set.iter().skip(i + 1) {
                assert_ne!(a, b, "activity glyphs must be pairwise distinct");
            }
        }
    }

    #[test]
    fn selection_does_not_reuse_idle_or_title_hue() {
        // One meaning per colour per screen: the selected row must not share
        // an ANSI hue with idle/title yellow.
        assert_ne!(color::SELECTION_BG.ansi, color::IDLE.ansi);
        assert_ne!(color::SELECTION_BG.ansi, color::TITLE.ansi);
    }

    #[test]
    fn selection_fg_differs_from_bg() {
        assert_ne!(color::SELECTION_FG.ansi, color::SELECTION_BG.ansi);
        assert_ne!(color::SELECTION_FG.rgb, color::SELECTION_BG.rgb);
    }

    /// Every token's pixel value is one the site actually uses. A token that
    /// drifts from `bwoc-site` is a brand bug, not a taste question.
    #[test]
    fn every_colour_comes_from_the_site_palette() {
        const SITE: [(u8, u8, u8); 11] = [
            (0xF5, 0xA5, 0x24), // --saffron
            (0xE8, 0x79, 0xA8), // --lotus
            (0x34, 0xD3, 0x99), // --run
            (0xF4, 0xF1, 0xEA), // --fg
            (0xA6, 0xAD, 0xC0), // --fg-dim
            (0x2A, 0x2F, 0x42), // --border
            (0x1A, 0x12, 0x03), // --on-accent
            (0xFF, 0xD4, 0x8A), // the trust shell
            (0xFF, 0x40, 0x38), // an unsigned envelope
            (0x9E, 0xAD, 0xDB), // the model dots
            (0x7C, 0x82, 0x96), // a marker whose process is gone
        ];
        for t in [
            color::ACCENT,
            color::TITLE,
            color::TEXT,
            color::ON_ACCENT,
            color::SELECTION_BG,
            color::SELECTION_FG,
            color::WORKING,
            color::IDLE,
            color::RUNNING,
            color::STALE,
            color::MUTED,
            color::SUCCESS,
            color::WARNING,
            color::DANGER,
            color::SECONDARY,
            color::USER,
        ] {
            assert!(SITE.contains(&t.rgb), "{t:?} is not a site colour");
        }
    }

    #[test]
    fn only_a_24_bit_terminal_gets_rgb() {
        assert!(truecolor_from(Some("truecolor"), None));
        assert!(truecolor_from(Some("24bit"), None));
        assert!(truecolor_from(None, Some("xterm-direct")));
        assert!(!truecolor_from(Some("yes"), Some("xterm-256color")));
        assert!(!truecolor_from(None, None));
        // The named fallback keeps the hue family: saffron reads as yellow, a
        // refusal as red, the lotus as magenta.
        assert_eq!(color::ACCENT.ansi_fg(), 33);
        assert_eq!(color::DANGER.ansi_fg(), 31);
        assert_eq!(color::SECONDARY.ansi_fg(), 35);
    }

    #[test]
    fn muted_is_not_darkgray() {
        // Contrast floor: muted text stays readable on dark terminals.
        assert_ne!(color::MUTED.ansi, Ansi::DarkGray);
        assert_ne!(color::STALE.ansi, Ansi::DarkGray);
    }
}
