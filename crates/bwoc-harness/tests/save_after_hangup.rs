//! The save at the end of a chat goes on when the terminal closes: the chat TUI
//! leaves a slow one to the background, and may be all its terminal was for.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn a_hangup_does_not_stop_the_save_at_the_end_of_a_chat() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("config.manifest.json"),
        r#"{"name":"a","agentId":"agent-a","agentRole":"r","version":"1","primaryModel":"m",
        "memoryPath":"memories","deepMemoryCmd":"sh ./mem.sh","lintCmd":"true",
        "formatCmd":"true","testCmd":"true","buildCmd":"true","incarnatedAt":"2026-01-01"}"#,
    )
    .unwrap();
    std::fs::write(
        work.path().join("mem.sh"),
        "[ \"$1\" = mine ] || exit 0\ntouch saving\nsleep 1\ntouch saved\n",
    )
    .unwrap();
    // A conversation from before, so there is something to save.
    std::fs::write(work.path().join("chat.json"), "[]").unwrap();
    let mut session = Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
        .current_dir(work.path())
        .env("BWOC_HOME", home.path())
        .env("BWOC_TRUST_WORKDIR", "1")
        .args(["--chat", "--backend", "cli", "--model", "m"])
        .args(["--cli-cmd", "true", "--workdir", "."])
        .args(["--session-file", "chat.json"])
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut pipe = session.stdin.take().unwrap();
    pipe.write_all(b"{\"type\":\"quit\"}\n").unwrap();
    let start = Instant::now();
    while !work.path().join("saving").exists() {
        assert!(start.elapsed() < Duration::from_secs(30), "no save started");
        std::thread::sleep(Duration::from_millis(20));
    }

    // To the whole group, as a closing terminal does.
    let group = format!("-{}", session.id());
    let sent = Command::new("kill")
        .args(["-HUP", "--", &group])
        .status()
        .unwrap();
    assert!(sent.success());

    assert!(session.wait().unwrap().success());
    assert!(work.path().join("saved").exists());
}
