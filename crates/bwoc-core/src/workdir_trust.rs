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
    std::env::var(ENV_TRUST_WORKDIR).is_ok_and(|v| v == "1")
        || list_path().is_some_and(|list| is_listed(&list, workdir))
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
