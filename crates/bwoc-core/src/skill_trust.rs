//! Which runtime skills the operator trusts, by content.
//!
//! A skill directory may be a repository someone else wrote, and its
//! `[runtime]` table turns it into a program the harness runs. Naming it with
//! `--skill` is not the same as approving what is in it *now*: a path-only list
//! would let an edited script keep an approval it was never given.
//!
//! So an entry pins both the directory and the bytes that will run:
//!
//! ```text
//! <sha256-hex>  <absolute-skill-dir>
//! ```
//!
//! in `$BWOC_HOME/trusted-skills`, else `~/.bwoc/trusted-skills`, or
//! `BWOC_TRUST_SKILL=1` for this process (CI, eval fixtures). Hashing lives in
//! the callers — this crate stays lean — but *what is hashed* is defined here,
//! once, so the harness and the CLI cannot disagree.

use std::path::{Path, PathBuf};

/// Per-process override, for CI and supervised daemons.
pub const ENV_TRUST_SKILL: &str = "BWOC_TRUST_SKILL";

/// The operator's trusted-skill list. `None` when no home can be resolved,
/// which reads as "nothing is trusted".
pub fn list_path() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("BWOC_HOME") {
        return Some(PathBuf::from(home).join("trusted-skills"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".bwoc").join("trusted-skills"))
}

/// The exact bytes a trust entry is a fingerprint of.
///
/// Length-prefixed and tagged, so two different skills cannot collide by
/// concatenation. Included: the program, its argument schema, and the
/// `[runtime]` values that change behaviour. Excluded on purpose: `SPEC.md`,
/// `description`, `maturity`, `[contract]` — prose and metadata cannot run, and
/// requiring re-approval for a typo would train operators to approve blind.
pub fn canonical_bytes(
    script: &[u8],
    input_schema: &[u8],
    run: &[String],
    files: &str,
    timeout_secs: u64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + script.len() + input_schema.len());
    let mut field = |tag: &str, body: &[u8]| {
        out.extend_from_slice(tag.as_bytes());
        out.push(b' ');
        out.extend_from_slice(body.len().to_string().as_bytes());
        out.push(b'\n');
        out.extend_from_slice(body);
        out.push(b'\n');
    };
    field("bwoc-skill-v1", b"");
    field("run", run.join("\u{1f}").as_bytes());
    field("files", files.as_bytes());
    field("timeout_secs", timeout_secs.to_string().as_bytes());
    field("script", script);
    field("input", input_schema);
    out
}

/// One entry of the list, as it is written to disk.
pub fn entry(hash: &str, dir: &Path) -> String {
    format!("{hash}  {}", dir.display())
}

/// Is `hash` of the skill at `dir` approved by the operator?
pub fn is_trusted(dir: &Path, hash: &str) -> bool {
    std::env::var(ENV_TRUST_SKILL).is_ok_and(|v| v == "1")
        || list_path().is_some_and(|list| is_listed(&list, dir, hash))
}

/// Is there an entry for `dir` carrying exactly `hash`?
pub fn is_listed(list: &Path, dir: &Path, hash: &str) -> bool {
    let (Ok(text), Ok(dir)) = (std::fs::read_to_string(list), dir.canonicalize()) else {
        return false;
    };
    text.lines().any(|line| {
        let Some((entry_hash, entry_path)) = split_entry(line) else {
            return false;
        };
        entry_hash.eq_ignore_ascii_case(hash)
            && Path::new(entry_path).canonicalize().is_ok_and(|p| p == dir)
    })
}

/// Does an entry exist for `dir` at all, whatever its hash? Used by the error
/// message to say "approved for a different content" instead of "not trusted".
pub fn listed_hash_for(list: &Path, dir: &Path) -> Option<String> {
    let (Ok(text), Ok(dir)) = (std::fs::read_to_string(list), dir.canonicalize()) else {
        return None;
    };
    text.lines().find_map(|line| {
        let (hash, path) = split_entry(line)?;
        Path::new(path)
            .canonicalize()
            .ok()
            .filter(|p| *p == dir)
            .map(|_| hash.to_string())
    })
}

/// Split one line into `(hash, path)`. `None` for blanks, comments and lines
/// that do not start with 64 hex characters followed by two spaces.
fn split_entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.trim().is_empty() || line.trim_start().starts_with('#') {
        return None;
    }
    let (hash, rest) = line.split_once("  ")?;
    let hash = hash.trim();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let path = rest.trim();
    (!path.is_empty() && Path::new(path).is_absolute()).then_some((hash, path))
}

/// Remove every entry for `dir`. Returns how many lines were removed.
pub fn forget(list: &Path, dir: &Path) -> std::io::Result<usize> {
    let Ok(text) = std::fs::read_to_string(list) else {
        return Ok(0);
    };
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut kept = String::with_capacity(text.len());
    let mut removed = 0;
    for line in text.lines() {
        let is_dir = split_entry(line)
            .and_then(|(_, path)| Path::new(path).canonicalize().ok())
            .is_some_and(|p| p == dir);
        if is_dir {
            removed += 1;
        } else {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    std::fs::write(list, kept)?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("bwoc-skill-trust-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const HASH_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const HASH_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn canonical_bytes_change_when_the_script_changes() {
        let base = canonical_bytes(b"print(1)", b"{}", &["python3".into()], "none", 10);
        assert_ne!(
            base,
            canonical_bytes(b"print(2)", b"{}", &["python3".into()], "none", 10)
        );
        assert_ne!(
            base,
            canonical_bytes(b"print(1)", b"{}", &["python3".into()], "worktree", 10)
        );
        assert_ne!(
            base,
            canonical_bytes(b"print(1)", b"{}", &["python3".into()], "none", 11)
        );
        // Same inputs, same bytes: the fingerprint is stable.
        assert_eq!(
            base,
            canonical_bytes(b"print(1)", b"{}", &["python3".into()], "none", 10)
        );
    }

    #[test]
    fn concatenation_cannot_forge_a_match() {
        // "ab" + "c" must not equal "a" + "bc".
        assert_ne!(
            canonical_bytes(b"ab", b"c", &[], "none", 1),
            canonical_bytes(b"a", b"bc", &[], "none", 1)
        );
    }

    #[test]
    fn a_listed_hash_matches_only_its_own_directory() {
        let home = temp_home("match");
        let skill = home.join("scorer");
        std::fs::create_dir_all(&skill).unwrap();
        let list = home.join("trusted-skills");
        std::fs::write(
            &list,
            format!(
                "# operator list\n\n{}\n{}  /somewhere/else\n",
                entry(HASH_A, &skill),
                HASH_B
            ),
        )
        .unwrap();

        assert!(is_listed(&list, &skill, HASH_A));
        assert!(!is_listed(&list, &skill, HASH_B), "wrong hash for this dir");
        assert_eq!(listed_hash_for(&list, &skill).as_deref(), Some(HASH_A));
        assert_eq!(listed_hash_for(&list, &home.join("other")).as_deref(), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn forget_removes_only_that_directory() {
        let home = temp_home("forget");
        let a = home.join("a");
        let b = home.join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let list = home.join("trusted-skills");
        std::fs::write(
            &list,
            format!("{}\n{}\n", entry(HASH_A, &a), entry(HASH_B, &b)),
        )
        .unwrap();

        assert_eq!(forget(&list, &a).unwrap(), 1);
        let left = std::fs::read_to_string(&list).unwrap();
        assert!(!left.contains(a.to_str().unwrap()));
        assert!(left.contains(b.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn malformed_lines_are_ignored_not_trusted() {
        let home = temp_home("malformed");
        let skill = home.join("s");
        std::fs::create_dir_all(&skill).unwrap();
        let list = home.join("trusted-skills");
        std::fs::write(
            &list,
            format!(
                "not-a-hash  {}\n{} {}\n{}  relative/path\n",
                skill.display(),
                HASH_A,
                skill.display(),
                HASH_B
            ),
        )
        .unwrap();
        assert!(
            !is_listed(&list, &skill, HASH_A),
            "one space is not an entry"
        );
        assert!(
            !is_listed(&list, &skill, HASH_B),
            "relative paths are not entries"
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
