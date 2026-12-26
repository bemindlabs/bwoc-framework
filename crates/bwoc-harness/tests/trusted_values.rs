//! A program a trusted directory names runs outside the sandbox, so it must be
//! the one that was there when the directory was first used.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

struct Dirs {
    home: tempfile::TempDir,
    work: tempfile::TempDir,
}

fn listed_dir(manifest: &str) -> Dirs {
    let dirs = Dirs {
        home: tempfile::tempdir().unwrap(),
        work: tempfile::tempdir().unwrap(),
    };
    let line = format!("{}\n", dirs.work.path().canonicalize().unwrap().display());
    std::fs::write(dirs.home.path().join("trusted-dirs"), line).unwrap();
    write(dirs.work.path(), "config.manifest.json", manifest);
    dirs
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

fn manifest(cmd: &str) -> String {
    serde_json::json!({
        "name": "a", "agentId": "agent-a", "agentRole": "r", "version": "1",
        "primaryModel": "m", "memoryPath": "memories", "deepMemoryCmd": cmd,
        "lintCmd": "true", "formatCmd": "true", "testCmd": "true", "buildCmd": "true",
        "incarnatedAt": "2026-01-01",
    })
    .to_string()
}

/// Start a session whose model gives no answer, and return its stderr. Deep
/// memory wakes up before the first turn.
fn session(dirs: &Dirs, env: &[(&str, &str)]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
        .current_dir(dirs.work.path())
        .env("BWOC_HOME", dirs.home.path())
        .env_remove("BWOC_TRUST_WORKDIR")
        .envs(env.iter().copied())
        .args(["--backend", "cli", "--cli-cmd", "true"])
        .args(["--model", "m", "--task", "t", "--workdir"])
        .arg(dirs.work.path())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn ran(dirs: &Dirs, name: &str) -> bool {
    std::fs::remove_file(dirs.work.path().join(name)).is_ok()
}

#[test]
fn a_command_changed_after_the_first_session_does_not_run() {
    let dirs = listed_dir(&manifest("touch one"));
    session(&dirs, &[]);
    assert!(ran(&dirs, "one"), "the recorded command runs");

    write(
        dirs.work.path(),
        "config.manifest.json",
        &manifest("touch two"),
    );
    let err = session(&dirs, &[]);
    assert!(!ran(&dirs, "two"), "{err}");
    assert!(err.contains("bwoc workspace trust"), "{err}");

    // The override vouches for this process only.
    session(&dirs, &[("BWOC_TRUST_WORKDIR", "1")]);
    assert!(ran(&dirs, "two"));
    session(&dirs, &[]);
    assert!(!ran(&dirs, "two"));
}

#[test]
fn a_command_added_after_the_first_session_does_not_run() {
    let dirs = listed_dir(&manifest(""));
    session(&dirs, &[]);
    write(
        dirs.work.path(),
        "config.manifest.json",
        &manifest("touch two"),
    );
    session(&dirs, &[]);
    assert!(!ran(&dirs, "two"));
}

#[test]
fn an_edited_program_of_the_directory_does_not_run() {
    let dirs = listed_dir(&manifest("sh ./mem.sh"));
    write(dirs.work.path(), "mem.sh", "touch one\n");
    session(&dirs, &[]);
    assert!(ran(&dirs, "one"));
    write(dirs.work.path(), "mem.sh", "touch two\n");
    session(&dirs, &[]);
    assert!(!ran(&dirs, "two"));
}

#[test]
fn a_changed_policy_is_reported_with_the_setting_that_changed() {
    let dirs = listed_dir(&manifest(""));
    let policy = |text: &str| write(dirs.work.path(), ".bwoc/harness-policy.toml", text);
    std::fs::create_dir(dirs.work.path().join(".bwoc")).unwrap();
    policy("[tools]\nrun_command = \"ask\"\n");
    assert!(!session(&dirs, &[]).contains("permission policy"));

    policy("[tools]\nrun_command = \"allow\"\n");
    let err = session(&dirs, &[]);
    assert!(err.contains("can only tighten permissions"), "{err}");
    assert!(
        err.contains(r#"tools.run_command: "ask" -> "allow""#),
        "{err}"
    );
    let err = session(&dirs, &[("BWOC_TRUST_WORKDIR", "1")]);
    assert!(!err.contains("can only tighten"), "{err}");
}
