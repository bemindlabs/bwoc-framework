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
        seal_control_plane: false,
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

// ---------------------------------------------------------------------------
// `--skill-run DIR`: one call, no model turn — what `bwoc skill run` drives.
// ---------------------------------------------------------------------------

fn write_skill_dir(with_runtime: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("echo-skill");
    std::fs::create_dir_all(&skill).unwrap();
    let runtime = if with_runtime {
        "\n[runtime]\nrun = [\"sh\"]\nscript = \"run.sh\"\ninput = \"in.json\"\nfiles = \"none\"\n"
    } else {
        ""
    };
    std::fs::write(
        skill.join("manifest.toml"),
        format!("[skill]\nname = 'echo-skill'\ndescription = 'echoes its arguments'\n{runtime}"),
    )
    .unwrap();
    // `cat` as the program: the child's stdin is the arguments JSON.
    std::fs::write(skill.join("run.sh"), "cat\n").unwrap();
    std::fs::write(skill.join("in.json"), "{\"type\":\"object\"}").unwrap();
    dir
}

#[test]
fn skill_run_runs_one_call_and_prints_its_output() {
    let dir = write_skill_dir(true);
    let skill = dir.path().join("echo-skill");
    let args = r#"{"findings":[{"id":"F1","vector":"AV:N"}]}"#;
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
        // These fixtures are not in the operator's trust list; the override is
        // the same one CI uses (BWOC_TRUST_SKILL=1).
        .env("BWOC_TRUST_SKILL", "1")
        .args(["--skill-run", skill.to_str().unwrap()])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(args.as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), args);
}

#[test]
fn skill_run_takes_arguments_from_the_flag_too() {
    let dir = write_skill_dir(true);
    let skill = dir.path().join("echo-skill");
    let args = r#"{"a":1}"#;
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
        .env("BWOC_TRUST_SKILL", "1")
        .args(["--skill-run", skill.to_str().unwrap(), "--skill-args", args])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), args);
}

#[test]
fn skill_run_fails_when_the_skill_fails() {
    let dir = write_skill_dir(true);
    let skill = dir.path().join("echo-skill");
    let run = |script: &str| {
        std::fs::write(skill.join("run.sh"), script).unwrap();
        std::process::Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
            .env("BWOC_TRUST_SKILL", "1")
            .args(["--skill-run", skill.to_str().unwrap(), "--skill-args", "{}"])
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    };
    let out = run("echo 'not implemented' >&2; exit 2\n");
    assert!(!out.status.success(), "a failed skill must not exit 0");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("not implemented"), "stderr: {err}");

    // A skill that worked and only talks about errors is still a success.
    let out = run("echo 'error: 3 found in the log'\n");
    assert!(out.status.success());
}

#[test]
fn skill_run_refuses_a_document() {
    let dir = write_skill_dir(false);
    let skill = dir.path().join("echo-skill");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_bwoc-harness"))
        .args(["--skill-run", skill.to_str().unwrap()])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "a skill without [runtime] must not run"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no [runtime] table"), "stderr: {err}");
}
