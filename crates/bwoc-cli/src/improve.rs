//! `bwoc improve <agent>` — draft a prompt patch from the agent's recorded
//! sessions and test it (HV3-4).
//!
//! The drafting and the eval gate run in `bwoc-harness --improve`. This front
//! forwards to it and, only with `--open-pr`, turns an accepted draft into a
//! draft pull request. It never edits the agent in place and never merges.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(clap::Args, Debug)]
pub struct ImproveArgs {
    /// The agent directory (with `AGENTS.md` and `session-metrics.jsonl`).
    agent: PathBuf,
    /// An eval fixture the change must not make worse. Repeat for more.
    #[arg(long, required = true)]
    fixture: Vec<PathBuf>,
    /// Provider backend forwarded to the harness.
    #[arg(long)]
    backend: Option<String>,
    /// Model that drafts the change and runs the fixtures.
    #[arg(long)]
    model: Option<String>,
    /// OpenAI-compatible endpoint base URL forwarded to the harness.
    #[arg(long)]
    endpoint: Option<String>,
    /// Commit an accepted draft to a new branch, push it and open a draft PR.
    #[arg(long)]
    open_pr: bool,
}

fn drafts(agent: &Path) -> BTreeSet<PathBuf> {
    std::fs::read_dir(agent.join(".bwoc").join("improve"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

pub fn run(args: ImproveArgs) -> i32 {
    let Some(harness) = bwoc_core::exec::sibling_binary("bwoc-harness") else {
        eprintln!("bwoc improve: `bwoc-harness` binary not found");
        return crate::exit::USAGE;
    };
    let agent = match args.agent.canonicalize() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("bwoc improve: {}: {e}", args.agent.display());
            return crate::exit::USAGE;
        }
    };
    let before = drafts(&agent);
    let mut cmd = Command::new(harness);
    cmd.arg("--improve")
        .arg(&agent)
        .arg("--workdir")
        .arg(&agent);
    for fixture in &args.fixture {
        cmd.arg("--fixture").arg(fixture);
    }
    for (flag, value) in [
        ("--backend", &args.backend),
        ("--model", &args.model),
        ("--endpoint", &args.endpoint),
    ] {
        if let Some(v) = value {
            cmd.arg(flag).arg(v);
        }
    }
    match cmd.status() {
        Ok(s) if s.success() => {}
        Ok(s) => return s.code().unwrap_or(crate::exit::ERROR),
        Err(e) => {
            eprintln!("bwoc improve: cannot run the harness: {e}");
            return crate::exit::ERROR;
        }
    }
    let Some(draft) = drafts(&agent).difference(&before).next().cloned() else {
        return crate::exit::OK;
    };
    if !args.open_pr {
        println!(
            "Review {0}/evidence.md, then apply {0}/draft.patch from the agent directory.",
            draft.display()
        );
        return crate::exit::OK;
    }
    match open_pr(&agent, &draft) {
        Ok(()) => crate::exit::OK,
        Err(e) => {
            eprintln!(
                "bwoc improve: no PR opened: {e}\nThe draft is in {}",
                draft.display()
            );
            crate::exit::ERROR
        }
    }
}

fn output(dir: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{program} {}: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Apply the draft on a new branch in a throwaway worktree, so the operator's
/// checkout is left exactly as it was.
fn open_pr(agent: &Path, draft: &Path) -> Result<(), String> {
    let root = PathBuf::from(output(agent, "git", &["rev-parse", "--show-toplevel"])?);
    let inside = agent
        .strip_prefix(root.canonicalize().map_err(|e| e.to_string())?)
        .map_err(|_| "the agent is outside its repository".to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    let name = agent
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "agent".into());
    let stamp = draft
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let branch = format!("improve/{name}-{stamp}");
    // The remote's default branch when known, so unrelated local commits do not
    // travel with the change.
    let base = output(&root, "git", &["rev-parse", "--abbrev-ref", "origin/HEAD"])
        .unwrap_or_else(|_| "HEAD".into());
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let tree = scratch.path().join("tree");
    let tree_arg = tree.to_string_lossy().into_owned();
    output(
        &root,
        "git",
        &["worktree", "add", "-q", "-b", &branch, &tree_arg, &base],
    )?;
    let patch = draft.join("draft.patch").to_string_lossy().into_owned();
    let body = draft.join("evidence.md").to_string_lossy().into_owned();
    let title = format!("docs({name}): lessons from recent sessions");
    let result = (|| {
        let directory = format!("--directory={inside}");
        let mut apply = vec!["apply", "--index"];
        if !inside.is_empty() {
            apply.push(&directory);
        }
        apply.push(&patch);
        output(&tree, "git", &apply)?;
        output(&tree, "git", &["commit", "-q", "-m", &title])?;
        output(&tree, "git", &["push", "-q", "-u", "origin", &branch])?;
        let url = output(
            &tree,
            "gh",
            &[
                "pr",
                "create",
                "--draft",
                "--head",
                &branch,
                "--title",
                &title,
                "--body-file",
                &body,
            ],
        )?;
        println!("Draft PR: {url}");
        Ok(())
    })();
    let _ = output(&root, "git", &["worktree", "remove", "--force", &tree_arg]);
    result
}
