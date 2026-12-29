//! What a session leaves in deep memory belongs to the agent in the manifest,
//! not to the default of the lead mode's `--agent`.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

/// Run one session of `agent-a` and return the arguments its memory backend got.
fn backend_calls(args: &[&str], stdin: &str) -> String {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("config.manifest.json"),
        r#"{"name":"a","agentId":"agent-a","agentRole":"r","version":"1","primaryModel":"m",
        "memoryPath":"memories","deepMemoryCmd":"sh ./mem.sh","lintCmd":"true",
        "formatCmd":"true","testCmd":"true","buildCmd":"true","incarnatedAt":"2026-01-01"}"#,
    )
    .unwrap();
    std::fs::write(work.path().join("mem.sh"), "echo \"$*\" >> calls\n").unwrap();
    // The model. It reads its prompt first, so writing it cannot fail.
    let model = work.path().join("model.sh");
    std::fs::write(&model, "#!/bin/sh\ncat > /dev/null\necho hello\n").unwrap();
    std::fs::set_permissions(&model, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut session = Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
        .current_dir(work.path())
        .env("BWOC_HOME", home.path())
        .env("BWOC_TRUST_WORKDIR", "1")
        .args(["--backend", "cli", "--model", "m", "--cli-cmd"])
        .arg(&model)
        .args(["--workdir", "."])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut pipe = session.stdin.take().unwrap();
    pipe.write_all(stdin.as_bytes()).unwrap();
    drop(pipe);
    session.wait().unwrap();
    std::fs::read_to_string(work.path().join("calls")).unwrap()
}

/// One test, not two: a script being written while another thread starts a
/// process cannot be run ("text file busy").
#[test]
fn a_session_is_remembered_as_the_agent_in_the_manifest() {
    let stdin = "{\"type\":\"user\",\"text\":\"hi\"}\n{\"type\":\"quit\"}\n";
    for (mode, args, stdin) in [
        ("chat", &["--chat"][..], stdin),
        ("run", &["--task", "t"], ""),
    ] {
        let calls = backend_calls(args, stdin);
        let mined = format!("--mode {mode} --speaker agent-a --scope team");
        assert!(calls.contains(&mined), "{calls}");
    }
}
