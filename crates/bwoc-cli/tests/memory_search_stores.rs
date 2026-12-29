//! `bwoc memory search --tier 2` finds what the agent's sessions saved, whether
//! they saved it in the agent's directory or in the workspace.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

const MANIFEST: &str = r#"{"name":"a","agentId":"agent-a","agentRole":"r","version":"1",
"primaryModel":"m","memoryPath":"memories","deepMemoryCmd":"CMD","lintCmd":"true",
"formatCmd":"true","testCmd":"true","buildCmd":"true","incarnatedAt":"2026-01-01"}"#;

/// A backend whose store is a text file at the reference backend's default path.
/// It fails if it is started where there is none, and logs its arguments.
const BACKEND: &str = "#!/bin/sh\ncat .bwoc/deep-memory.db || exit 1\necho \"$*\" >> .bwoc/calls\n";

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn workspace(cmd: &str) -> tempfile::TempDir {
    let ws = tempfile::tempdir().unwrap();
    let at = |p: &str| ws.path().join(p);
    write(
        &at(".bwoc/workspace.toml"),
        "[workspace]\nname = \"w\"\nversion = \"1.0\"\n",
    );
    write(
        &at(".bwoc/agents.toml"),
        "[[agent]]\nid = \"agent-a\"\npath = \"agents/agent-a\"\nbackend = \"ollama\"\n\
         status = \"active\"\nincarnated = \"2026-01-01\"\n",
    );
    write(
        &at("agents/agent-a/config.manifest.json"),
        &MANIFEST.replace("CMD", cmd),
    );
    write(&at("agents/agent-a/.bwoc/deep-memory.db"), "from a chat\n");
    ws
}

fn search(ws: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bwoc"))
        .current_dir(cwd)
        .env("BWOC_HOME", ws.join("home"))
        .env("BWOC_TRUST_WORKDIR", "1")
        .env_remove("BWOC_WORKSPACE")
        .env_remove("BWOC_DEEP_MEMORY_DB")
        .args(["memory", "search", "q", "a", "--tier", "2"])
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// One test, not several: a script being written while another thread starts a
/// process cannot be run ("text file busy").
#[test]
fn a_search_from_the_workspace_finds_what_a_chat_saved() {
    let bin = tempfile::tempdir().unwrap();
    let backend = bin.path().join("mem");
    write(&backend, BACKEND);
    std::fs::set_permissions(&backend, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ws = workspace(backend.to_str().unwrap());
    let ws = ws.path();
    let agent = ws.join("agents/agent-a");

    assert_eq!(stdout(&search(ws, ws, &[])), "from a chat\n");

    // A session that was started in the workspace saved there.
    write(&ws.join(".bwoc/deep-memory.db"), "from the workspace\n");
    let both = "from a chat\nfrom the workspace\n";
    let out = search(ws, ws, &["--by", "agent-a"]);
    assert_eq!(stdout(&out), both);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(stderr.matches("[from the store in ").count(), 2, "{stderr}");
    assert_eq!(stdout(&search(ws, &agent, &[])), both);
    let ws_flag = ["--workspace", "agent-a/../.."];
    assert_eq!(stdout(&search(ws, &ws.join("agents"), &ws_flag)), both);

    // Both stores get the operator's filter, and nothing is widened.
    let calls = |dir: &Path| std::fs::read_to_string(dir.join(".bwoc/calls")).unwrap();
    let after = "search q --by agent-a\nsearch q\nsearch q\n";
    assert_eq!(calls(ws), after);
    assert_eq!(calls(&agent), format!("search q\n{after}"));

    // A script in the agent's directory runs there, not its namesake.
    let ws = workspace("sh ./mem.sh");
    let ws = ws.path();
    write(&ws.join("agents/agent-a/mem.sh"), "echo mine\n");
    write(&ws.join("mem.sh"), "echo other\n");
    assert_eq!(stdout(&search(ws, ws, &[])), "mine\n");
}
