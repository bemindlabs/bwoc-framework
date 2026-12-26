//! What a command can write in an unattended directory, on the shipped binary.
#![cfg(target_os = "linux")]

use std::path::Path;

use bwoc_harness::turn_executor::{ToolInvocation, run_isolated};

fn run(tool: &str, args: serde_json::Value, workdir: &Path, seal: bool) -> String {
    let inv = ToolInvocation {
        tool_name: tool.into(),
        args_json: args.to_string(),
        workdir: workdir.to_path_buf(),
        confine: true,
        seal_control_plane: seal,
    };
    run_isolated(Path::new(env!("CARGO_BIN_EXE_bwoc-harness")), &inv)
        .map(|o| o.content)
        .unwrap_or_else(|e| format!("not run: {e}"))
}

fn sh(script: &str, workdir: &Path, seal: bool) -> String {
    let args = serde_json::json!({ "command": script });
    run("run_command", args, workdir, seal)
}

/// An agent directory with both control files, a subdirectory, and symlinks
/// that lead back to what is sealed.
fn agent_dir() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::create_dir_all(p.join(".bwoc")).unwrap();
    std::fs::create_dir_all(p.join("src")).unwrap();
    std::fs::write(p.join(".bwoc/harness-policy.toml"), "policy").unwrap();
    std::fs::write(p.join("config.manifest.json"), "manifest").unwrap();
    std::fs::write(p.join("notes.md"), "notes").unwrap();
    std::os::unix::fs::symlink(".bwoc", p.join("link-dir")).unwrap();
    std::os::unix::fs::symlink("config.manifest.json", p.join("link-file")).unwrap();
    std::os::unix::fs::symlink(".", p.join("link-self")).unwrap();
    d
}

fn control(p: &Path) -> (String, String) {
    let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default();
    (
        read(".bwoc/harness-policy.toml"),
        read("config.manifest.json"),
    )
}

#[test]
fn a_sealed_command_cannot_change_the_control_files() {
    let untouched = ("policy".to_string(), "manifest".to_string());
    for script in [
        "echo x > .bwoc/harness-policy.toml",
        "echo x > config.manifest.json",
        "echo x > link-dir/harness-policy.toml",
        "echo x > link-file",
        "echo x > link-self/config.manifest.json",
        "rm -f config.manifest.json",
        "mv .bwoc old",
        "mv config.manifest.json src/",
        "echo x > src/new && mv -f src/new config.manifest.json",
        "ln config.manifest.json src/hard && echo x > src/hard",
        "python3 -I -c 'import os; os.truncate(\"config.manifest.json\", 0)'",
        "python3 -I -c 'import os; os.truncate(\".bwoc/harness-policy.toml\", 0)'",
    ] {
        let d = agent_dir();
        let out = sh(script, d.path(), true);
        assert_eq!(control(d.path()), untouched, "`{script}`: {out}");
    }
}

#[test]
fn a_missing_control_file_cannot_be_planted() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("src")).unwrap();
    let out = sh("mkdir .bwoc; echo x > config.manifest.json", d.path(), true);
    assert!(!d.path().join(".bwoc").exists(), "{out}");
    assert!(!d.path().join("config.manifest.json").exists(), "{out}");
}

#[test]
fn a_sealed_command_still_works_on_the_content() {
    let d = agent_dir();
    let out = sh(
        "echo x > notes.md && mkdir -p src/a && echo y > src/a/b && cat config.manifest.json",
        d.path(),
        true,
    );
    assert!(out.contains("manifest"), "reading stays allowed: {out}");
    assert_eq!(
        std::fs::read_to_string(d.path().join("notes.md")).unwrap(),
        "x\n"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("src/a/b")).unwrap(),
        "y\n"
    );
}

#[test]
fn a_symlink_does_not_widen_the_seal() {
    let (d, other) = (agent_dir(), tempfile::tempdir().unwrap());
    std::os::unix::fs::symlink(other.path(), d.path().join("out")).unwrap();
    let out = sh("echo x > out/f", d.path(), true);
    assert!(!other.path().join("f").exists(), "{out}");
}

#[test]
fn without_the_seal_nothing_changes() {
    let d = agent_dir();
    sh("echo x > top.txt", d.path(), false);
    assert!(d.path().join("top.txt").exists());
}
