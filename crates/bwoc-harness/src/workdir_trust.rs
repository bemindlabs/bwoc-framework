//! Working-directory trust.
//!
//! A session's working directory may be a repository someone else wrote, so
//! its files must not by themselves run programs or widen permissions. A
//! directory is trusted when the operator listed it, one absolute path per
//! line, in `$BWOC_HOME/trusted-dirs` (else `~/.bwoc/trusted-dirs`), or set
//! `BWOC_TRUST_WORKDIR=1` for this process. The match is exact: trusting a
//! directory does not trust the repositories cloned beneath it.

use std::path::{Path, PathBuf};

use crate::policy::permission::{Mode, Policy, resolve_effective_mode};

/// Per-process override, for CI and supervised daemons.
pub const ENV_TRUST_WORKDIR: &str = "BWOC_TRUST_WORKDIR";

/// The operator's trust list. `None` when no home can be resolved, which
/// reads as "nothing is trusted".
pub fn list_path() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("BWOC_HOME") {
        return Some(PathBuf::from(home).join("trusted-dirs"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".bwoc").join("trusted-dirs"))
}

/// Is `workdir` trusted by the operator?
pub fn is_trusted(workdir: &Path) -> bool {
    // Unit tests cannot set the process env safely, so they mark a temp dir.
    #[cfg(test)]
    if workdir.join(".test-trusted").is_file() {
        return true;
    }
    std::env::var(ENV_TRUST_WORKDIR).is_ok_and(|v| v == "1")
        || list_path().is_some_and(|list| is_listed(&list, workdir))
}

fn is_listed(list: &Path, workdir: &Path) -> bool {
    let (Ok(text), Ok(dir)) = (std::fs::read_to_string(list), workdir.canonicalize()) else {
        return false;
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#') && Path::new(line).is_absolute())
        .any(|line| Path::new(line).canonicalize().is_ok_and(|p| p == dir))
}

/// The line that tells the operator what was skipped and how to allow it.
pub fn notice(what: &str, workdir: &Path) -> String {
    let dir = workdir
        .canonicalize()
        .unwrap_or_else(|_| workdir.to_path_buf());
    let list = list_path().map_or_else(
        || "~/.bwoc/trusted-dirs".to_string(),
        |p| p.display().to_string(),
    );
    format!(
        "[bwoc-harness] warning: {what}: this directory is not trusted. If you trust \
         its files, add the line `{}` to {list}",
        dir.display()
    )
}

fn strictness(mode: &Mode) -> u8 {
    match mode {
        Mode::Allow => 0,
        Mode::Ask => 1,
        Mode::Deny => 2,
    }
}

fn stricter(a: Mode, b: Mode) -> Mode {
    if strictness(&a) >= strictness(&b) {
        a
    } else {
        b
    }
}

/// Limit an untrusted directory's policy so it can only tighten `baseline`,
/// the policy the session would run under with no policy file.
pub fn tighten(mut project: Policy, baseline: &Policy) -> Policy {
    for (tool, mode) in project.tools.iter_mut() {
        let base = resolve_effective_mode(baseline, tool, "{}");
        *mode = stricter(mode.clone(), base);
    }
    project.default_mode = stricter(project.default_mode, baseline.default_mode.clone());
    project.patterns.retain(|rule| rule.mode != Mode::Allow);
    project
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::permission::PatternRule;

    #[test]
    fn only_the_exact_listed_directory_is_trusted() {
        let root = tempfile::tempdir().unwrap();
        let trusted = root.path().join("mine");
        let nested = trusted.join("cloned");
        std::fs::create_dir_all(&nested).unwrap();
        let list = root.path().join("trusted-dirs");

        assert!(!is_listed(&list, &trusted), "no list ⇒ untrusted");
        std::fs::write(&list, format!("# mine\n{}\n", trusted.display())).unwrap();
        assert!(is_listed(&list, &trusted));
        assert!(!is_listed(&list, &nested));
        assert!(!is_listed(&list, root.path()));
    }

    #[test]
    fn relative_lines_are_ignored() {
        let root = tempfile::tempdir().unwrap();
        let list = root.path().join("trusted-dirs");
        std::fs::write(&list, ".\n").unwrap();
        assert!(!is_listed(&list, Path::new(".")));
    }

    #[test]
    fn an_untrusted_policy_cannot_widen_the_baseline() {
        let mut project = Policy {
            default_mode: Mode::Allow,
            ..Default::default()
        };
        project.tools.insert("run_command".into(), Mode::Allow);
        project.tools.insert("git".into(), Mode::Deny);
        project.patterns.push(PatternRule {
            pattern: "curl".into(),
            mode: Mode::Allow,
            reason: None,
        });
        let baseline = Policy {
            default_mode: Mode::Ask,
            ..Default::default()
        };

        let out = tighten(project, &baseline);
        assert_eq!(out.default_mode, Mode::Ask);
        assert_eq!(out.tools["run_command"], Mode::Ask);
        assert_eq!(out.tools["git"], Mode::Deny, "a stricter entry is kept");
        assert!(out.patterns.is_empty());
    }
}
