//! What a runtime skill can and cannot reach, on the shipped binary.
#![cfg(target_os = "linux")]

use std::path::Path;

use bwoc_harness::skill::{FileAccess, SkillExec};
use bwoc_harness::turn_executor::{ToolInvocation, run_skill_isolated};

fn run(script: &str, files: FileAccess, timeout_secs: u64, workdir: &Path) -> String {
    let skill = SkillExec {
        run: vec!["sh".into()],
        script: script.into(),
        files,
        timeout_secs,
    };
    let inv = ToolInvocation {
        tool_name: "skill__t".into(),
        args_json: r#"{"q":"$(id); `id`"}"#.into(),
        workdir: workdir.to_path_buf(),
        confine: true,
    };
    run_skill_isolated(Path::new(env!("CARGO_BIN_EXE_bwoc-harness")), &inv, &skill)
        .map(|o| o.content)
        .unwrap_or_else(|e| format!("not run: {e}"))
}

#[test]
fn arguments_arrive_on_stdin_unexpanded() {
    let wd = tempfile::tempdir().unwrap();
    let out = run("cat", FileAccess::None, 10, wd.path());
    assert_eq!(out, r#"{"q":"$(id); `id`"}"#);
}

#[test]
fn the_worktree_is_hidden_unless_the_skill_asks() {
    let wd = tempfile::tempdir().unwrap();
    std::fs::write(wd.path().join("f"), "inside").unwrap();
    let script = format!("cat {}", wd.path().join("f").display());
    let hidden = run(&script, FileAccess::None, 10, wd.path());
    assert!(hidden.contains("Permission denied"), "{hidden}");
    assert_eq!(run(&script, FileAccess::Worktree, 10, wd.path()), "inside");
}

#[test]
fn other_directories_stay_hidden_even_with_the_worktree() {
    let (wd, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(other.path().join("f"), "secret").unwrap();
    let script = format!("cat {}", other.path().join("f").display());
    let out = run(&script, FileAccess::Worktree, 10, wd.path());
    assert!(out.contains("Permission denied"), "{out}");
}

#[test]
fn there_is_no_network() {
    let wd = tempfile::tempdir().unwrap();
    let script = "python3 -I -c 'import socket; socket.socket(); print(\"open\")'; echo rc=$?";
    let out = run(script, FileAccess::None, 10, wd.path());
    assert!(!out.contains("open") && !out.contains("rc=0"), "{out}");
}

#[test]
fn a_hung_skill_is_killed() {
    let wd = tempfile::tempdir().unwrap();
    let t = std::time::Instant::now();
    let out = run("sleep 30", FileAccess::None, 1, wd.path());
    assert!(out.contains("timed out after 1s"), "{out}");
    assert!(t.elapsed().as_secs() < 10);
}
