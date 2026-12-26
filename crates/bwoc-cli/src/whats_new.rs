//! "What's New" surface — shown two ways:
//!   1. A full section in the no-subcommand banner (always visible there).
//!   2. A one-line upgrade notice on any subcommand, printed once per
//!      MAJOR.MINOR change (npm-style) so it never spams across patch
//!      bumps and never pollutes piped/`--json` stdout.
//!
//! Highlights live here as the single source — the banner imports them.
//! The `HEADLINE` version is derived from Cargo at compile time; update only
//! its prose tagline + `HIGHLIGHTS` on each release that's worth shouting.

use bwoc_core::design;
use std::io::IsTerminal;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One-line headline for the current release. The `MAJOR.MINOR` is built from
/// Cargo's version at compile time (`concat!` + `env!`) so the auto-version
/// hook can never desync the headline from the binary it ships in (BWOC-32).
pub const HEADLINE: &str = concat!(
    "BWOC ",
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    " — a memory keeps its speaker, and a decision names the words it rests on"
);

/// Short highlight bullets for the current MAJOR.MINOR. Keep ≤6, each a
/// single line — they render in the banner and inform the upgrade notice.
///
/// RELEASE GATE: at least one bullet must cite the current `MAJOR.MINOR`
/// (see `highlights_cite_current_version` below). This fails CI the moment
/// the auto-version hook bumps the minor without anyone refreshing this
/// prose — i.e. "update What's New every release" is enforced, not trusted.
pub const HIGHLIGHTS: &[&str] = &[
    "**A shell line in the session, and one palette (4.2).** A chat line that starts with `!` runs in your own shell — the terminal is handed to the command, so `gcloud auth login`, `ssh` or an editor works — and the transcript keeps its exit status; it is the operator's line, outside the model, the permission policy and the sandbox. The CLI, `bwoc chat --tui`, `bwoc fleet` and `bwoc loop` now draw from the site's palette (`bwoc-core::design`): the exact RGB on a 24-bit terminal, the named ANSI colour everywhere else so your theme decides the shade.",
    "**A memory knows who spoke, and a decision knows its grounds (4.1).** `bwoc memory mine` records the speaker and the scope (`team` | `participant` | `personal`) through the configured backend and the bundled store, and `bwoc memory search <query> <agent> --tier 2 --by … --scope …` filters on them. `council propose --ground <path[:line]>` records what a decision rests on as checkable references, `resolve` refuses a decision with none unless `--no-grounds`, and every vote says whether a person or an agent cast it.",
    "**A skill that claims work must be a program (4.0).** `bwoc check` now fails a skill whose `[contract].exposes` is non-empty and has no `[runtime]` table; `bwoc migrate <workspace> --to 4` gives every such skill a stub program, its schema and the table, keeping the claim and a backup. `bwoc skill run` calls one through the isolated executor without a model, `bwoc skill trust` pins a skill to the exact bytes that will run, `bwoc doctor` says which agents resolve to a runtime, and `facts` is the document kind for what stays text. The entry points deprecated in 3.2/3.4 — `notes`, `retro`, `research`, `tasks`, `memory t2-search` and the dashboard — are gone.",
    "**Drive a session from elsewhere, test a prompt before you keep it (3.18).** `bwoc acp` serves the Agent Client Protocol so an editor can drive a session, asking you there before each tool that needs permission; `bwoc mcp-session` offers one to another agent and denies those tools. `bwoc eval --agent <dir>` scores a fixture with that agent's prompt and policy, and `bwoc improve` drafts a prompt change and drops it if a fixture does worse. `bwoc run` also works on `agy`.",
    "**The trust gate refuses by default (3.17).** The daemon's Kalyāṇamitta quality gate used to deliver a message from a sender missing the recipient's `requiredTrust` qualities with a `trust_warn` log line; it now refuses it and records the refusal in `inbox.refusals.jsonl`. Set `BWOC_TRUST_GATING=warn` to keep the old behavior, or `0` to disable; a manifest `trust.mode` of `off`/`warn` still relaxes it.",
    "**Check the gates, don't just declare them (3.16).** `bwoc gates` maps an agent's four Padhana verification gates to its manifest (`lintCmd`, `formatCmd`, `testCmd`, `buildCmd`) and reports PENDING / PASS / FAIL / UNCONFIGURED — a stub or `{{placeholder}}` is never a pass. The default is a dry run that only prints the commands; `--run` executes them with a scrubbed environment and a 600 s timeout per gate; exit 3 on any FAIL or UNCONFIGURED.",
];

/// `MAJOR.MINOR` of the current build (the patch component churns on every
/// edit via the auto-version hook, so the upgrade notice keys on the
/// release-significant prefix only).
fn major_minor() -> String {
    let mut it = VERSION.split('.');
    let major = it.next().unwrap_or("0");
    let minor = it.next().unwrap_or("0");
    format!("{major}.{minor}")
}

/// Print a one-line "you upgraded" notice to **stderr** if the stored
/// last-seen MAJOR.MINOR differs from this build, then record the current
/// one. No-op when:
///   - stdout is not a TTY (pipes / CI / `--json` consumers)
///   - `BWOC_NO_WHATSNEW=1` is set
///   - `~/.bwoc/` is unavailable (best-effort — never blocks a command)
///
/// Call this for subcommands only; the bare-`bwoc` banner already shows
/// the full What's New block.
pub fn notify_if_updated() {
    if std::env::var_os("BWOC_NO_WHATSNEW").is_some() {
        return;
    }
    // Gate on stdout TTY so piped/scripted output stays clean even though
    // we print to stderr (a consumer tailing both shouldn't get surprised).
    if !std::io::stdout().is_terminal() {
        return;
    }
    let Ok(home) = crate::user_home::bwoc_home() else {
        return;
    };
    let marker = home.join("last-seen-version");
    let current = major_minor();
    let seen = std::fs::read_to_string(&marker)
        .ok()
        .map(|s| s.trim().to_string());
    if seen.as_deref() == Some(current.as_str()) {
        return; // already greeted on this MAJOR.MINOR
    }
    // Record first so a write failure doesn't loop the notice forever.
    let _ = std::fs::write(&marker, &current);

    let tty = std::io::stderr().is_terminal();
    let (cyan, dim, reset) = if tty {
        (
            design::color::ACCENT.fg_escape(true),
            "\x1b[2m".to_string(),
            "\x1b[0m".to_string(),
        )
    } else {
        (String::new(), String::new(), String::new())
    };
    eprintln!(
        "{cyan}✨ {HEADLINE}{reset}  {dim}(run `bwoc` for what's new · `BWOC_NO_WHATSNEW=1` to hush){reset}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn major_minor_strips_patch() {
        // VERSION is the live Cargo version (e.g. 2.0.48) — assert the
        // prefix shape, not a literal that the auto-version hook churns.
        let mm = major_minor();
        let parts: Vec<&str> = mm.split('.').collect();
        assert_eq!(parts.len(), 2, "major.minor has exactly two parts");
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }

    #[test]
    fn highlights_are_lean() {
        assert!(!HIGHLIGHTS.is_empty());
        assert!(HIGHLIGHTS.len() <= 6, "keep the What's New list short");
        assert!(HIGHLIGHTS.iter().all(|h| !h.contains('\n')));
    }

    #[test]
    fn highlights_cite_current_version() {
        // RELEASE GATE — the stale-prose guard. The HEADLINE *number* is
        // compile-derived so it can never lag the build, but the tagline and
        // these bullets are hand-written and silently rotted for many releases
        // (e.g. stuck on a `gcloud IAM` headline while the binary was several
        // minors ahead). Require at least one bullet to name the current
        // `MAJOR.MINOR`: the auto-version hook bumps the minor on release, this
        // assertion then fails until someone refreshes the prose, so "update
        // What's New every release" is enforced by CI rather than remembered.
        let mm = major_minor();
        let cites = HIGHLIGHTS.iter().any(|h| h.contains(&mm));
        assert!(
            cites,
            "no HIGHLIGHTS bullet cites the current version {mm} — refresh the \
             HIGHLIGHTS list for this release (cite `{mm}.x` in a bullet). The \
             HEADLINE tagline usually wants a pass too, but only HIGHLIGHTS is \
             enforced here."
        );
    }

    #[test]
    fn headline_version_matches_build() {
        // Guard against the stale-HEADLINE class of bug: the headline must
        // name the current MAJOR.MINOR, so a `bwoc` build never greets users
        // with a version it isn't. Bumping Cargo without updating HEADLINE
        // fails here (same lesson as the formula auto-bump, #52).
        let expected = format!("BWOC {}", major_minor());
        assert!(
            HEADLINE.starts_with(&expected),
            "HEADLINE {HEADLINE:?} must start with {expected:?} (CARGO_PKG_VERSION major.minor)"
        );
    }
}
