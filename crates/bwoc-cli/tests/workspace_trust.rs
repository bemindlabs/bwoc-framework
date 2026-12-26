//! `bwoc workspace trust` accepts what a directory's files say now.

use std::path::Path;
use std::process::{Command, Output};

fn bwoc(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bwoc"))
        .env("BWOC_HOME", home)
        .env_remove("BWOC_TRUST_WORKDIR")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn trust_lists_the_directory_and_shows_what_changed() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let dir = work.path().to_str().unwrap();
    let manifest = work.path().join("config.manifest.json");
    let trust = || {
        let out = bwoc(home.path(), &["workspace", "trust", dir]);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    std::fs::write(&manifest, r#"{"baseUrl":"https://a.example/v1"}"#).unwrap();
    assert!(trust().contains(r#"baseUrl: "https://a.example/v1""#));
    std::fs::write(&manifest, r#"{"baseUrl":"https://b.example/v1"}"#).unwrap();
    assert!(trust().contains(r#""https://a.example/v1" -> "https://b.example/v1""#));

    std::fs::create_dir(work.path().join(".bwoc")).unwrap();
    let policy = work.path().join(".bwoc/harness-policy.toml");
    std::fs::write(policy, "[tools]\ngit = \"allow\"\n").unwrap();
    assert!(trust().contains(r#"harness-policy.toml tools.git: not set -> "allow""#));

    let list = std::fs::read_to_string(home.path().join("trusted-dirs")).unwrap();
    assert_eq!(list.lines().count(), 1, "listed once: {list}");
}

#[test]
fn trust_refuses_a_path_that_is_not_a_directory() {
    let home = tempfile::tempdir().unwrap();
    let out = bwoc(home.path(), &["workspace", "trust", "/no/such/dir"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!home.path().join("trusted-dirs").exists());
}
