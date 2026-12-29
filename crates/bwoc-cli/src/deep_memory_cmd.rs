//! `bwoc memory wake-up | search <query> | mine <path> [--mode <mode>]`
//!
//! Tier 2 deep-memory CLI surface.  Resolves the agent's `deepMemoryCmd` from
//! its `config.manifest.json` via the workspace registry, then dispatches to
//! [`bwoc_core::deep_memory`].
//!
//! **Non-fatal by design.** When Tier 2 is not configured (no `deepMemoryCmd`
//! or the placeholder `# (Tier 2 not configured)`), every subcommand prints a
//! one-line status message and exits 0.  The agent continues to function
//! normally on Tier 1 alone.
//!
//! **Search reads every store of the agent.** A relative store path is resolved
//! against the directory a session was started from, so one agent can have a
//! store in its own directory and another in the workspace. See [`store_dirs`].
//!
//! **Tier 1 is unchanged.** The existing `bwoc memory list | show | put |
//! search | rm` subcommands live in `memory.rs` and are not touched here.

use std::path::{Path, PathBuf};

use bwoc_core::deep_memory::{
    self, Attribution, DeepMemory, DeepMemoryError, DeepMemoryStatus, MemoryFilter, MemoryScope,
};
use bwoc_core::manifest::Manifest;
use bwoc_core::workspace::AgentsRegistry;

// ---------------------------------------------------------------------------
// Public types consumed by main.rs
// ---------------------------------------------------------------------------

pub struct Tier2Args {
    pub action: Tier2Action,
    /// Agent name (with or without `agent-` prefix).
    pub agent: String,
    /// Workspace root. Resolution: --workspace > BWOC_WORKSPACE env > ancestor walk.
    pub workspace: Option<PathBuf>,
}

pub enum Tier2Action {
    /// `bwoc memory wake-up` — emit prior context at session start.
    WakeUp,
    /// `bwoc memory search --tier 2 <query> <agent>` — find relevant past decisions.
    Search { query: String, filter: MemoryFilter },
    /// `bwoc memory mine <path> [--mode <mode>]` — persist session learnings.
    Mine {
        path: PathBuf,
        mode: String,
        /// `None` = the agent itself.
        speaker: Option<String>,
        /// `None` = `team`.
        scope: Option<MemoryScope>,
    },
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn run(args: Tier2Args) -> i32 {
    // --- resolve workspace --------------------------------------------------
    let Some(workspace) = resolve_workspace(args.workspace) else {
        eprintln!(
            "bwoc memory (Tier 2): no workspace found. \
             Pass --workspace, set BWOC_WORKSPACE, or run `bwoc init`."
        );
        return 2;
    };

    // --- resolve agent manifest --------------------------------------------
    let registry = match AgentsRegistry::load(&workspace) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("bwoc memory (Tier 2): failed to read agents.toml: {e}");
            return 1;
        }
    };
    let lookup_id = if args.agent.starts_with("agent-") {
        args.agent.clone()
    } else {
        format!("agent-{}", args.agent)
    };
    let Some(entry) = registry.agents.iter().find(|a| a.id == lookup_id) else {
        eprintln!(
            "bwoc memory (Tier 2): no agent named '{}' in workspace {}. \
             Try `bwoc list` to see registered agents.",
            args.agent,
            workspace.display()
        );
        return 2;
    };
    let manifest_path = workspace.join(&entry.path).join("config.manifest.json");
    let manifest = match Manifest::load_from_path(&manifest_path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!(
                "bwoc memory (Tier 2): failed to read {}: {e}",
                manifest_path.display()
            );
            return 1;
        }
    };

    // --- build backend from manifest ---------------------------------------
    let backend = deep_memory::from_manifest_cmd(manifest.deep_memory_cmd.as_deref());

    if backend.status() == DeepMemoryStatus::Disabled {
        println!(
            "Tier 2 deep memory is not configured for agent '{}'. \
             Set deepMemoryCmd in {} to enable it.",
            args.agent,
            manifest_path.display()
        );
        return 0; // non-fatal — Tier 2 absence must not break anything
    }

    // The command runs outside the sandbox, so not if it changed since the
    // agent's directory was trusted.
    if let Err(why) = bwoc_core::trusted_values::check_command(
        &workspace.join(&entry.path),
        bwoc_core::trusted_values::DEEP_MEMORY_CMD,
        bwoc_core::trusted_values::DEEP_MEMORY_FILES,
        crate::workspace::sha256_hex,
    ) {
        eprintln!("bwoc memory (Tier 2): {why}");
        return 1;
    }

    // --- dispatch -----------------------------------------------------------
    match args.action {
        Tier2Action::WakeUp => match backend.wake_up() {
            Ok(output) => {
                print!("{output}");
                0
            }
            Err(e) => {
                eprintln!("bwoc memory wake-up: {e}");
                1
            }
        },
        Tier2Action::Search { query, filter } => {
            let cmd = manifest.deep_memory_cmd.as_deref().unwrap_or_default();
            let env = std::env::var_os("BWOC_DEEP_MEMORY_DB").map(PathBuf::from);
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let agent_dir = cwd.join(&workspace).join(&entry.path);
            let dirs = store_dirs(cmd, env, &cwd, &agent_dir, &cwd.join(&workspace));
            search(backend.as_ref(), &query, &filter, &dirs)
        }
        Tier2Action::Mine {
            path,
            mode,
            speaker,
            scope,
        } => match mine(backend.as_ref(), &path, &mode, &lookup_id, speaker, scope) {
            Ok(()) => {
                println!("Tier 2 mine complete: {} (mode={})", path.display(), mode);
                0
            }
            Err(e) => {
                eprintln!("bwoc memory mine: {e}");
                1
            }
        },
    }
}

/// The reference backend's default store. That crate is not a dependency; its
/// `DEFAULT_DB` holds the same path.
const DEFAULT_STORE: &str = ".bwoc/deep-memory.db";

/// The directories to run the agent's search in, one per store it has.
///
/// A session runs `deepMemoryCmd` in the directory it was started from: the
/// agent's own for `bwoc run` and a piped chat, the operator's for the chat TUI
/// and `bwoc connect`. A relative store path therefore names a different file in
/// each. Without a store file that we know of, the command runs in `cwd`.
fn store_dirs(
    cmd: &str,
    env: Option<PathBuf>,
    cwd: &Path,
    agent_dir: &Path,
    workspace: &Path,
) -> Vec<PathBuf> {
    let words: Vec<&str> = cmd.split_whitespace().collect();
    let option_value = |i: usize| i > 0 && words[i - 1].starts_with("--");

    // `sh ./mem.sh`: only the agent's own file was checked for changes, so no
    // file of the same name elsewhere may run in its place.
    let own_script = words.iter().enumerate().any(|(i, word)| {
        !option_value(i)
            && !word.starts_with('-')
            && Path::new(word).is_relative()
            && agent_dir.join(word).is_file()
    });
    if own_script {
        return vec![agent_dir.to_path_buf()];
    }

    let flag = words.iter().enumerate().find_map(|(i, word)| {
        word.strip_prefix("--db=")
            .or_else(|| (i > 0 && words[i - 1] == "--db").then_some(*word))
    });
    let store = flag
        .map(PathBuf::from)
        .or(env)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_STORE));

    let mut seen = Vec::new();
    let mut dirs = Vec::new();
    for dir in [agent_dir, workspace, cwd] {
        let file = dir.join(&store);
        if let Ok(file) = file.canonicalize()
            && file.is_file()
            && !seen.contains(&file)
        {
            seen.push(file);
            dirs.push(dir.to_path_buf());
        }
    }
    if dirs.is_empty() {
        dirs.push(cwd.to_path_buf());
    }
    dirs
}

/// Search in each of `dirs` and print what was found, best match first within
/// one store. Which store it came from goes to stderr, so stdout stays the
/// backend's own answer. Changes this process's directory: the command and its
/// store path are both relative to it.
fn search(backend: &dyn DeepMemory, query: &str, filter: &MemoryFilter, dirs: &[PathBuf]) -> i32 {
    let mut code = 0;
    for dir in dirs {
        let found = std::env::set_current_dir(dir)
            .map_err(|e| DeepMemoryError::InvokeError(format!("{}: {e}", dir.display())))
            .and_then(|()| backend.search_with(query, Some(filter)));
        match found {
            Ok(output) => {
                if dirs.len() > 1 && !output.trim().is_empty() {
                    eprintln!("[from the store in {}]", dir.display());
                }
                print!("{output}");
            }
            Err(e) => {
                eprintln!("bwoc memory search --tier 2: {e}");
                code = 1;
            }
        }
    }
    code
}

/// Mine as `agent_id` with `team` scope unless the operator says otherwise.
///
/// A backend written before attribution existed may reject the flags. It is
/// asked again without them, but only when they were our default: dropping a
/// scope the operator typed could show a personal note to the whole team.
fn mine(
    backend: &dyn DeepMemory,
    path: &Path,
    mode: &str,
    agent_id: &str,
    speaker: Option<String>,
    scope: Option<MemoryScope>,
) -> Result<(), DeepMemoryError> {
    let asked_for = speaker.is_some() || scope.is_some();
    let attribution = Attribution::new(
        speaker.unwrap_or_else(|| agent_id.to_string()),
        scope.unwrap_or(MemoryScope::Team),
    );
    match backend.mine_with(path, mode, Some(&attribution)) {
        Err(e @ DeepMemoryError::ExitError { .. }) if !asked_for => {
            eprintln!("bwoc memory mine: {e}; trying again without --speaker/--scope");
            backend.mine(path, mode)
        }
        other => other,
    }
}

// ---------------------------------------------------------------------------
// Workspace resolution (mirrors memory.rs / trust.rs pattern)
// ---------------------------------------------------------------------------

fn resolve_workspace(explicit: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p);
    }
    if let Ok(env_path) = std::env::var("BWOC_WORKSPACE") {
        if !env_path.is_empty() {
            return Some(PathBuf::from(env_path));
        }
    }
    let mut cur = std::env::current_dir().ok()?;
    loop {
        if cur.join(".bwoc/workspace.toml").is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A backend that rejects attribution, like one written before 4.1.
    #[derive(Default)]
    struct Strict {
        plain_calls: RefCell<usize>,
    }
    impl DeepMemory for Strict {
        fn wake_up(&self) -> Result<String, DeepMemoryError> {
            Ok(String::new())
        }
        fn search(&self, _query: &str) -> Result<String, DeepMemoryError> {
            Ok(String::new())
        }
        fn mine(&self, _path: &Path, _mode: &str) -> Result<(), DeepMemoryError> {
            *self.plain_calls.borrow_mut() += 1;
            Ok(())
        }
        fn mine_with(
            &self,
            _path: &Path,
            _mode: &str,
            _attribution: Option<&Attribution>,
        ) -> Result<(), DeepMemoryError> {
            Err(DeepMemoryError::ExitError {
                exit_code: 2,
                stderr: "unexpected argument '--speaker'".into(),
            })
        }
        fn status(&self) -> DeepMemoryStatus {
            DeepMemoryStatus::Disabled
        }
    }

    /// A workspace with one agent, and a file at each of `files`.
    fn workspace(files: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let ws = tempfile::tempdir().unwrap();
        let agent = ws.path().join("agents/agent-a");
        std::fs::create_dir_all(&agent).unwrap();
        for file in files {
            let file = ws.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        (ws, agent)
    }

    #[test]
    fn a_relative_store_is_looked_for_in_the_agent_and_the_workspace() {
        for (cmd, env, store) in [
            ("mem", None, ".bwoc/deep-memory.db"),
            ("mem", Some("m.db"), "m.db"),
            ("mem --db s/m.db --model x", Some("other.db"), "s/m.db"),
            ("mem --db=s/m.db", None, "s/m.db"),
        ] {
            let in_agent = format!("agents/agent-a/{store}");
            let env = || env.map(PathBuf::from);

            let (ws, agent) = workspace(&[&in_agent]);
            let dirs = store_dirs(cmd, env(), ws.path(), &agent, ws.path());
            assert_eq!(dirs, [agent.as_path()], "{cmd}");

            let (ws, agent) = workspace(&[&in_agent, store]);
            let dirs = store_dirs(cmd, env(), ws.path(), &agent, ws.path());
            assert_eq!(dirs, [agent.as_path(), ws.path()], "{cmd}");
            // Also from the agent's own directory.
            let dirs = store_dirs(cmd, env(), &agent, &agent, ws.path());
            assert_eq!(dirs, [agent.as_path(), ws.path()], "{cmd}");
        }
    }

    #[test]
    fn one_store_is_searched_once_and_an_unknown_one_where_we_are() {
        let (ws, agent) = workspace(&["m.db"]);
        let shared = format!("mem --db {}", ws.path().join("m.db").display());
        let dirs = store_dirs(&shared, None, ws.path(), &agent, ws.path());
        assert_eq!(dirs.len(), 1, "{dirs:?}");
        let dirs = store_dirs("other-backend", None, ws.path(), &agent, ws.path());
        assert_eq!(dirs, [ws.path()]);
    }

    #[test]
    fn a_script_of_the_agent_is_never_replaced_by_one_elsewhere() {
        let (ws, agent) = workspace(&["agents/agent-a/mem.sh", "mem.sh", DEFAULT_STORE]);
        let dirs = store_dirs("sh ./mem.sh", None, ws.path(), &agent, ws.path());
        assert_eq!(dirs, [agent.as_path()]);
    }

    #[test]
    fn an_older_backend_still_gets_the_memories() {
        let b = Strict::default();
        assert!(mine(&b, Path::new("s"), "convos", "agent-a", None, None).is_ok());
        assert_eq!(*b.plain_calls.borrow(), 1);
    }

    #[test]
    fn a_scope_the_operator_typed_is_never_dropped() {
        let b = Strict::default();
        let personal = Some(MemoryScope::Personal);
        assert!(mine(&b, Path::new("s"), "convos", "agent-a", None, personal).is_err());
        let kla = Some("kla".to_string());
        assert!(mine(&b, Path::new("s"), "convos", "agent-a", kla, None).is_err());
        assert_eq!(*b.plain_calls.borrow(), 0);
    }
}
