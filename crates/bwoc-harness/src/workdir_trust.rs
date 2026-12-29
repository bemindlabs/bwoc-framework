//! Working-directory trust.
//!
//! A session's working directory may be a repository someone else wrote, so
//! its files must not by themselves run programs or widen permissions. A
//! directory is trusted when the operator listed it, one absolute path per
//! line, in `$BWOC_HOME/trusted-dirs` (else `~/.bwoc/trusted-dirs`), or set
//! `BWOC_TRUST_WORKDIR=1` for this process. The match is exact: trusting a
//! directory does not trust the repositories cloned beneath it.

use std::path::Path;

use crate::policy::permission::{Mode, Policy, resolve_effective_mode, stricter};

#[cfg(test)]
use bwoc_core::workdir_trust::is_listed;
pub use bwoc_core::workdir_trust::{ENV_TRUST_WORKDIR, list_path};

/// Is `workdir` trusted by the operator?
pub fn is_trusted(workdir: &Path) -> bool {
    // Unit tests cannot set the process env safely, so they mark a temp dir.
    #[cfg(test)]
    if workdir.join(".test-trusted").is_file() {
        return true;
    }
    bwoc_core::workdir_trust::is_trusted(workdir)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

/// Record what a trusted directory says, before this session runs anything in
/// it (see [`bwoc_core::trusted_values`]).
pub fn record_values(workdir: &Path) {
    if let Err(e) = bwoc_core::trusted_values::record(workdir, sha256_hex) {
        eprintln!("[bwoc-harness] warning: this directory's trusted values are not recorded: {e}");
    }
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

/// What the policy loaded from `workdir` may do. `baseline` is the policy the
/// session would run under with no policy file.
///
/// An untrusted directory's file can only tighten the baseline. A trusted one
/// counts in full while it is the file that was recorded; after a change the
/// recorded policy still limits it (see [`Policy::accepted`]).
pub fn limit(mut policy: Policy, baseline: &Policy, workdir: &Path) -> Policy {
    let has_file = workdir.join(".bwoc/harness-policy.toml").is_file();
    if has_file && !is_trusted(workdir) {
        let what = "harness-policy.toml can only tighten permissions";
        eprintln!("{}", notice(what, workdir));
        return tighten(policy, baseline);
    }
    match bwoc_core::trusted_values::changed_policy(workdir) {
        Ok(None) => policy,
        Ok(Some(change)) => {
            eprintln!(
                "[bwoc-harness] warning: the permission policy in {} changed since this directory \
                 was trusted, so it can only tighten permissions. If you made the change, run \
                 `bwoc workspace trust {}`:",
                workdir.display(),
                workdir.display()
            );
            for line in change.lines {
                eprintln!("[bwoc-harness]   {line}");
            }
            let recorded = recorded_policy(&change.recorded);
            policy.accepted = Some(std::sync::Arc::new(recorded.unwrap_or(baseline.clone())));
            policy
        }
        Err(why) => {
            eprintln!(
                "[bwoc-harness] warning: harness-policy.toml can only tighten permissions: {why}"
            );
            tighten(policy, baseline)
        }
    }
}

/// Rebuild a policy from its recorded settings. `None` when there was no file.
fn recorded_policy(settings: &bwoc_core::trusted_values::Values) -> Option<Policy> {
    use bwoc_core::trusted_values::POLICY;
    let mut file = crate::policy::permission::HarnessPolicy {
        default_mode: settings.get(&format!("{POLICY}default_mode"))?.clone(),
        ..Default::default()
    };
    let tools = format!("{POLICY}tools.");
    for (name, mode) in settings {
        if let Some(tool) = name.strip_prefix(&tools) {
            file.tools.insert(tool.to_string(), mode.clone());
        }
    }
    if let Some(json) = settings.get(&format!("{POLICY}patterns")) {
        // Patterns that cannot be rebuilt may have been denials.
        match serde_json::from_str(json) {
            Ok(patterns) => file.patterns = patterns,
            Err(_) => return Some(Policy::default()),
        }
    }
    Some(file.into())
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

    fn settings(pairs: &[(&str, &str)]) -> bwoc_core::trusted_values::Values {
        let name = |n: &str| format!("{}{n}", bwoc_core::trusted_values::POLICY);
        pairs
            .iter()
            .map(|(n, v)| (name(n), v.to_string()))
            .collect()
    }

    /// The file now allows everything; what was accepted still decides.
    #[test]
    fn a_changed_policy_cannot_add_a_permission_but_can_remove_one() {
        let accepted = recorded_policy(&settings(&[
            ("default_mode", "allow"),
            ("tools.webfetch", "ask"),
            ("tools.write_file", "allow"),
            ("patterns", r#"[{"mode":"deny","pattern":"git push"}]"#),
        ]))
        .unwrap();
        let mut now = Policy {
            default_mode: Mode::Allow,
            accepted: Some(std::sync::Arc::new(accepted)),
            ..Default::default()
        };
        now.tools.insert("write_file".into(), Mode::Deny);
        let mode = |tool, args| resolve_effective_mode(&now, tool, args);
        assert_eq!(mode("webfetch", "{}"), Mode::Ask);
        assert_eq!(mode("run_command", r#"{"command":"git push"}"#), Mode::Deny);
        assert_eq!(mode("run_command", r#"{"command":"ls"}"#), Mode::Allow);
        assert_eq!(mode("write_file", "{}"), Mode::Deny);
    }

    /// With nobody to ask, `ask` falls back to the default mode. A changed file
    /// must not supply that default.
    #[test]
    fn an_unanswered_ask_does_not_fall_back_to_a_changed_default() {
        use crate::policy::permission::{PermissionDecision, evaluate};
        let accepted =
            recorded_policy(&settings(&[("default_mode", "deny"), ("tools.git", "ask")]));
        let now = Policy {
            default_mode: Mode::Allow,
            accepted: accepted.map(std::sync::Arc::new),
            ..Default::default()
        };
        let decision = evaluate(&now, "git", "{}", false);
        assert!(matches!(decision, PermissionDecision::Deny { .. }));
    }

    #[test]
    fn recorded_settings_that_make_no_sense_deny() {
        assert!(recorded_policy(&settings(&[])).is_none(), "no file");
        let odd = settings(&[("default_mode", "allow"), ("patterns", "?")]);
        assert_eq!(recorded_policy(&odd).unwrap().default_mode, Mode::Deny);
        let odd = settings(&[("default_mode", "sometimes")]);
        assert_eq!(recorded_policy(&odd).unwrap().default_mode, Mode::Deny);
    }
}
