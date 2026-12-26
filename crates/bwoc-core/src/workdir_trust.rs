//! Which working directories the operator trusts.
//!
//! A working directory may be a repository someone else wrote, so its files
//! must not by themselves run programs, widen permissions or choose where
//! credentials are sent. A directory is trusted when the operator listed it,
//! one absolute path per line, in `$BWOC_HOME/trusted-dirs` (else
//! `~/.bwoc/trusted-dirs`), or set `BWOC_TRUST_WORKDIR=1` for this process.
//! The match is exact: trusting a directory does not trust what is beneath it.

use std::path::{Path, PathBuf};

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
    is_trusted_by_env() || list_path().is_some_and(|list| is_listed(&list, workdir))
}

/// Does `BWOC_TRUST_WORKDIR=1` vouch for this process's directories?
pub fn is_trusted_by_env() -> bool {
    std::env::var(ENV_TRUST_WORKDIR).is_ok_and(|v| v == "1")
}

/// Is `agent_dir`, or the workspace it is an `agents/` entry of, trusted?
pub fn is_trusted_agent(agent_dir: &Path) -> bool {
    is_trusted_by_env() || list_path().is_some_and(|list| is_covered(&list, agent_dir))
}

/// Does the trust list at `list` name `dir`, or the workspace it is an agent of?
pub fn is_covered(list: &Path, dir: &Path) -> bool {
    let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    is_listed(list, dir) || agents_workspace(&real).is_some_and(|ws| is_listed(list, ws))
}

/// Add `dir` as a line of the trust list at `list`.
pub fn add_to_list(list: &Path, dir: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", list.display());
    let mut text = match std::fs::read_to_string(list) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(fail(e)),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let dir = dir.canonicalize().map_err(fail)?;
    text.push_str(&format!("{}\n", dir.display()));
    if let Some(parent) = list.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    std::fs::write(list, text).map_err(fail)
}

/// Is `workdir` a line of the trust list at `list`?
pub fn is_listed(list: &Path, workdir: &Path) -> bool {
    let (Ok(text), Ok(dir)) = (std::fs::read_to_string(list), workdir.canonicalize()) else {
        return false;
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#') && Path::new(line).is_absolute())
        .any(|line| Path::new(line).canonicalize().is_ok_and(|p| p == dir))
}

/// The operator's list of directories where nobody is there to answer an
/// approval prompt: `unattended.toml` next to the trust list. It lives outside
/// every working directory, where a sandboxed command can neither read nor
/// write it, so a session cannot put itself on it.
pub fn unattended_path() -> Option<PathBuf> {
    list_path().map(|p| p.with_file_name("unattended.toml"))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct UnattendedFile {
    /// Absolute directory → the gated tools it may use without a person.
    #[serde(default)]
    dirs: std::collections::BTreeMap<PathBuf, Vec<String>>,
}

/// `Some(tools)` when the operator listed `workdir` as unattended. The match is
/// exact, as for [`is_trusted`]. A file that cannot be read or parsed is an
/// error for the caller to report; it never makes a directory unattended.
pub fn unattended_tools(workdir: &Path) -> Result<Option<Vec<String>>, String> {
    unattended_path().map_or(Ok(None), |list| unattended_in(&list, workdir))
}

/// [`unattended_tools`] against the list at `list`.
pub fn unattended_in(list: &Path, workdir: &Path) -> Result<Option<Vec<String>>, String> {
    let text = match std::fs::read_to_string(list) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", list.display())),
    };
    let file: UnattendedFile =
        toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", list.display()))?;
    let Ok(dir) = workdir.canonicalize() else {
        return Ok(None);
    };
    Ok(file
        .dirs
        .into_iter()
        .find(|(p, _)| p.is_absolute() && p.canonicalize().is_ok_and(|p| p == dir))
        .map(|(_, tools)| tools))
}

/// May the agent at `agent_dir` send requests, and the provider key with them,
/// to the `baseUrl` in its manifest? Yes for this machine, or when the operator
/// trusts the agent directory or the workspace it is an `agents/` entry of and
/// the address is still the one recorded for it. The error says how to allow it.
pub fn check_agent_endpoint(agent_dir: &Path, url: &str) -> Result<(), String> {
    if is_loopback_url(url) {
        return Ok(());
    }
    if is_trusted_agent(agent_dir) {
        let name = crate::trusted_values::BASE_URL;
        return crate::trusted_values::check(agent_dir, name, Some(url));
    }
    let dir = agent_dir
        .canonicalize()
        .unwrap_or_else(|_| agent_dir.to_path_buf());
    let workspace = agents_workspace(&dir);
    let list = list_path().map_or_else(
        || "~/.bwoc/trusted-dirs".to_string(),
        |p| p.display().to_string(),
    );
    Err(format!(
        "`baseUrl` in {} points to {url}, and this directory is not trusted. If you trust \
         it, add the line `{}` to {list}",
        dir.join("config.manifest.json").display(),
        workspace.unwrap_or(&dir).display()
    ))
}

/// The workspace of an agent at `<workspace>/agents/<name>`.
fn agents_workspace(agent_dir: &Path) -> Option<&Path> {
    let agents = agent_dir.parent()?;
    (agents.file_name()? == "agents").then(|| agents.parent())?
}

/// Exact host match on purpose: anything unusual is treated as remote.
pub fn is_loopback_url(url: &str) -> bool {
    let url = url.trim();
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        authority.strip_prefix(host).is_some_and(|port| {
            port.is_empty()
                || port
                    .strip_prefix(':')
                    .is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_loopback_host_is_local() {
        for url in [
            "http://127.0.0.1:11435/v1",
            "http://localhost:11434/v1",
            "https://localhost",
            "http://[::1]:8000/v1",
        ] {
            assert!(is_loopback_url(url), "{url}");
        }
        for url in [
            "https://api.example/v1",
            "http://localhost.evil.example/v1",
            "http://127.0.0.1.evil.example",
            "http://127.0.0.1@evil.example/v1",
            "http://127.0.0.1:80@evil.example/v1",
            "http://127.0.0.1\\@evil.example",
            "http://evil.example/#127.0.0.1",
            "//localhost",
            "",
        ] {
            assert!(!is_loopback_url(url), "{url}");
        }
    }

    #[test]
    fn only_the_exact_listed_directory_is_unattended() {
        let root = tempfile::tempdir().unwrap();
        let (mine, nested) = (root.path().join("mine"), root.path().join("mine/nested"));
        std::fs::create_dir_all(&nested).unwrap();
        let list = root.path().join("unattended.toml");
        assert_eq!(unattended_in(&list, &mine), Ok(None), "no file");

        let text = format!("[dirs]\n'{}' = ['run_command']\n", mine.display());
        std::fs::write(&list, text).unwrap();
        assert_eq!(
            unattended_in(&list, &mine),
            Ok(Some(vec!["run_command".to_string()]))
        );
        assert_eq!(unattended_in(&list, &nested), Ok(None));
        assert_eq!(unattended_in(&list, root.path()), Ok(None));
    }

    #[test]
    fn a_broken_unattended_list_is_an_error_not_a_grant() {
        let root = tempfile::tempdir().unwrap();
        let list = root.path().join("unattended.toml");
        for text in ["[dirs", "[dir]\n'/x' = []\n", "[dirs]\n'/x' = true\n"] {
            std::fs::write(&list, text).unwrap();
            assert!(unattended_in(&list, root.path()).is_err(), "{text}");
        }
    }

    #[test]
    fn a_workspace_covers_only_its_own_agents() {
        let ws = |p: &'static str| agents_workspace(Path::new(p));
        assert_eq!(ws("/w/agents/agent-x"), Some(Path::new("/w")));
        assert_eq!(ws("/w/projects/clone"), None);
        assert_eq!(ws("/w/agents/agent-x/nested"), None);
    }
}
