//! Tier 2 deep-memory integration (HV3-1) — the harness side of the
//! `bwoc-core::deep_memory` contract.
//!
//! When the agent's manifest configures `deepMemoryCmd`, the harness:
//!
//! 1. runs `<cmd> wake-up` at session start and appends the output to the
//!    system prompt (a "Prior context" block) — both the batch loop and
//!    `--chat`;
//! 2. registers a `memory_search` tool (`<cmd> search "<q>"`) so the model
//!    can recall past decisions mid-run — read-only, and like every tool it
//!    flows through the guardrails → permission pipeline;
//! 3. runs `<cmd> mine <artifact> --mode <run|chat>` at session end so the
//!    session's own history becomes tomorrow's memory.
//!
//! All of it is **best-effort and non-fatal**: an absent/placeholder
//! `deepMemoryCmd` means none of this happens (Tier 1 alone keeps working),
//! and a failing tool invocation degrades to a warning. Every subprocess call
//! is bounded by a timeout so a hung memory backend can never stall a run.
//! Async throughout (`tokio::process`) to match the harness runtime — the
//! sync `bwoc-core::deep_memory::ShellDeepMemory` stays the CLI's client.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::error::HarnessError;
use crate::tools::{ToolContext, ToolImpl};

/// Bound on `wake-up` (session start must stay snappy).
const WAKE_UP_TIMEOUT: Duration = Duration::from_secs(10);
/// Bound on `search` (a tool call inside a turn).
const SEARCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Bound on `mine` (session end; embedding a session can take a moment).
const MINE_TIMEOUT: Duration = Duration::from_secs(60);

/// The backend's own settings, passed through the scrub. The embedding key is
/// a credential the memory backend needs; provider keys are not.
const BACKEND_ENV: &[&str] = &[
    "BWOC_HOME",
    "BWOC_DEEP_MEMORY_DB",
    "BWOC_EMBED_URL",
    "BWOC_EMBED_MODEL",
    "BWOC_EMBED_API_KEY",
];

fn child_env() -> std::collections::HashMap<String, String> {
    let mut env = crate::sandbox::scrub_env();
    for key in BACKEND_ENV {
        if let Ok(value) = std::env::var(key) {
            env.insert((*key).to_string(), value);
        }
    }
    env
}

/// A resolved, non-placeholder `deepMemoryCmd` from the agent's manifest.
#[derive(Debug, Clone)]
pub struct DeepMemoryCmd {
    cmd: String,
    /// The directory whose manifest named the command.
    dir: Option<PathBuf>,
    /// That manifest's `agentId`: whose memories this session makes.
    agent: String,
}

/// May the command that `workdir`'s manifest names run? `Err` says why not.
fn check_trust(workdir: &Path) -> Result<(), String> {
    // The manifest names a program to run, so the operator must trust the
    // directory it came from first.
    if !crate::workdir_trust::is_trusted(workdir) {
        let what = "`deepMemoryCmd` was not run";
        return Err(crate::workdir_trust::notice(what, workdir));
    }
    // Trusted then is not trusted now: the command, or a program of the
    // directory that it runs, may have been edited since.
    bwoc_core::trusted_values::check_command(
        workdir,
        bwoc_core::trusted_values::DEEP_MEMORY_CMD,
        bwoc_core::trusted_values::DEEP_MEMORY_FILES,
        crate::workdir_trust::sha256_hex,
    )
    .map_err(|why| format!("[bwoc-harness] warning: {why}"))
}

impl DeepMemoryCmd {
    /// Load `deepMemoryCmd` from `<workdir>/config.manifest.json`. `None` when
    /// the manifest is absent/unreadable, the field is unset/empty, or it is
    /// the `bwoc new` placeholder — Tier 2 is strictly opt-in.
    pub fn from_workdir(workdir: &Path) -> Option<Self> {
        let m =
            bwoc_core::manifest::Manifest::load_from_path(&workdir.join("config.manifest.json"))
                .ok()?;
        let mut dm = Self::from_cmd(m.deep_memory_cmd.as_deref())?;
        if let Err(why) = check_trust(workdir) {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| eprintln!("{why}"));
            return None;
        }
        dm.dir = Some(workdir.to_path_buf());
        dm.agent = m.agent_id;
        Some(dm)
    }

    /// Same filtering rules as `bwoc-core::deep_memory::from_manifest_cmd`,
    /// plus whitespace-only values also count as unconfigured.
    pub fn from_cmd(cmd: Option<&str>) -> Option<Self> {
        match cmd {
            None => None,
            Some(s)
                if s.trim().is_empty()
                    || s.trim() == bwoc_core::deep_memory::UNCONFIGURED_PLACEHOLDER =>
            {
                None
            }
            Some(s) => Some(Self {
                cmd: s.to_string(),
                dir: None,
                agent: String::new(),
            }),
        }
    }

    /// Split the configured command into `(program, leading-args)` —
    /// `deepMemoryCmd` may be `"bwoc-deep-memory --db x"` as well as a bare
    /// binary name (same convention as the core contract).
    fn argv(&self) -> Option<(String, Vec<String>)> {
        let mut parts = self.cmd.split_whitespace();
        let program = parts.next()?.to_string();
        Some((program, parts.map(str::to_string).collect()))
    }

    /// Run `<cmd> <sub-args…>` with a timeout; `Ok(stdout)` on exit 0.
    ///
    /// This runs outside the sandbox, and the agent may have edited the program
    /// since the session started, so every run checks it again.
    async fn invoke(&self, sub_args: &[&str], timeout: Duration) -> Result<String, String> {
        if let Some(dir) = &self.dir {
            check_trust(dir).map_err(|why| why.replace("[bwoc-harness] warning: ", ""))?;
        }
        let Some((program, mut args)) = self.argv() else {
            return Err("deepMemoryCmd is empty".to_string());
        };
        args.extend(sub_args.iter().map(|s| s.to_string()));

        // `kill_on_drop`: when the timeout fires the `output()` future is
        // dropped; without it the timed-out process would be left running.
        let fut = tokio::process::Command::new(&program)
            .args(&args)
            .env_clear()
            .envs(child_env())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(timeout, fut)
            .await
            .map_err(|_| format!("`{program}` timed out after {}s", timeout.as_secs()))?
            .map_err(|e| format!("failed to spawn `{program}`: {e}"))?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "`{program}` exited {}: {}",
                output.status.code().unwrap_or(-1),
                stderr.trim()
            ))
        }
    }

    /// `wake-up`: prior context for session start. `None` on any failure or
    /// empty output — callers inject nothing rather than noise.
    pub async fn wake_up(&self) -> Option<String> {
        match self.invoke(&["wake-up"], WAKE_UP_TIMEOUT).await {
            Ok(out) if !out.trim().is_empty() => Some(out.trim().to_string()),
            Ok(_) => None,
            Err(e) => {
                eprintln!("[bwoc-harness] warning: deep-memory wake-up: {e}");
                None
            }
        }
    }

    /// `search "<query>"`: semantic recall mid-run (powers `memory_search`),
    /// without `personal` memories (Phase 9, 3.29). A backend that rejects
    /// `--exclude-scope` is asked again without it: the contract in
    /// `bwoc-core::deep_memory` already has it leave `personal` out of a plain
    /// search, so memory recall keeps working and the rule still holds.
    pub async fn search(&self, query: &str) -> Result<String, String> {
        let args = ["search", query, "--exclude-scope", "personal"];
        match self.invoke(&args, SEARCH_TIMEOUT).await {
            Ok(out) => Ok(out),
            Err(e) => {
                eprintln!(
                    "[bwoc-harness] warning: deep-memory search: {e}; \
                     trying again without --exclude-scope"
                );
                self.invoke(&["search", query], SEARCH_TIMEOUT).await
            }
        }
    }

    /// `owner`'s own `personal` memories. Never asked again without the flags:
    /// the answer would not be theirs.
    async fn search_personal(&self, query: &str, owner: &str) -> Result<String, String> {
        let args = ["search", query, "--by", owner, "--scope", "personal"];
        self.invoke(&args, SEARCH_TIMEOUT).await
    }

    /// `mine <artifact> --mode <mode>`: persist this session's history. The
    /// agent in the manifest is the speaker, with `team` scope (Phase 9, 3.27).
    /// A backend that rejects those flags is asked again without them, so its
    /// memories are still saved. Best-effort — a warning, never an error, so
    /// memory failures can't fail an otherwise-successful run.
    pub async fn mine(&self, artifact: &Path, mode: &str) {
        if !artifact.exists() {
            return;
        }
        let artifact_str = artifact.to_string_lossy().into_owned();
        let result = self
            .invoke(
                &[
                    "mine",
                    &artifact_str,
                    "--mode",
                    mode,
                    "--speaker",
                    &self.agent,
                    "--scope",
                    "team",
                ],
                MINE_TIMEOUT,
            )
            .await;
        match result {
            Ok(report) => log_report(&report),
            Err(e) => {
                eprintln!(
                    "[bwoc-harness] warning: deep-memory mine: {e}; \
                     trying again without --speaker/--scope"
                );
                self.mine_unattributed(&artifact_str, mode).await;
            }
        }
    }

    async fn mine_unattributed(&self, artifact: &str, mode: &str) {
        match self
            .invoke(&["mine", artifact, "--mode", mode], MINE_TIMEOUT)
            .await
        {
            Ok(report) => log_report(&report),
            Err(e) => eprintln!("[bwoc-harness] warning: deep-memory mine: {e}"),
        }
    }
}

/// Let the save at the end of a chat outlive its terminal. The chat TUI waits
/// only a moment for it, and a terminal opened just for the chat then closes,
/// which sends SIGHUP. `deepMemoryCmd` inherits the setting. The timeouts of
/// [`DeepMemoryCmd::mine`] still end both.
pub fn ignore_hangup() {
    #[cfg(unix)]
    // SAFETY: SIG_IGN installs no handler, so no code of ours runs in signal
    // context.
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
}

fn log_report(report: &str) {
    let line = report.trim();
    if !line.is_empty() {
        eprintln!("[bwoc-harness] deep-memory: {line}");
    }
}

/// Format wake-up output as the system-prompt block both paths append.
pub fn wake_up_block(text: &str) -> String {
    format!("\n\n## Prior context (Tier 2 memory)\n\n{text}\n")
}

// ---------------------------------------------------------------------------
// memory_search — Tier 2 semantic recall as a tool
// ---------------------------------------------------------------------------

/// Tool name of [`MemorySearch`]. It runs in the parent process: see
/// [`crate::turn_executor::execute_proceeded`].
pub const MEMORY_SEARCH_TOOL: &str = "memory_search";

/// Search the agent's Tier 2 deep-memory store. Registered only when the
/// manifest configures `deepMemoryCmd`; read-only (the backend's `search`
/// verb), so chat's default policy allows it alongside `memory_read`. It never
/// returns a `personal` memory; [`PersonalMemory`] asks their owner.
pub struct MemorySearch {
    dm: DeepMemoryCmd,
}

impl MemorySearch {
    pub fn new(dm: DeepMemoryCmd) -> Self {
        Self { dm }
    }
}

#[async_trait]
impl ToolImpl for MemorySearch {
    fn name(&self) -> &'static str {
        MEMORY_SEARCH_TOOL
    }

    fn description(&self) -> &'static str {
        "Semantic search over the agent's Tier 2 deep-memory store (past \
         decisions, prior sessions). Use when the task references earlier \
         work or you need context that predates this session. Read-only."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "What to recall — phrased as the decision/topic you are looking for."
                }
            },
            "required": ["query"]
        })
    }

    async fn execute(&self, args: Value, _ctx: &ToolContext) -> Result<String, HarnessError> {
        // The model writes the query; the backend must not read it as an option.
        let query = args["query"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches(|c: char| c == '-' || c.is_whitespace());
        if query.is_empty() {
            return Err(HarnessError::ToolExecution {
                tool: self.name().to_string(),
                reason: "`query` is required".to_string(),
            });
        }
        match self.dm.search(query).await {
            Ok(out) if out.trim().is_empty() => Ok("(no matching memories)".to_string()),
            Ok(out) => Ok(out),
            Err(e) => Err(HarnessError::ToolExecution {
                tool: self.name().to_string(),
                reason: e,
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// memory_personal — one person's `personal` memories, with their consent
// ---------------------------------------------------------------------------

/// Tool name of [`PersonalMemory`]. The chat session gives it a path of its own:
/// see [`crate::chat_session`].
pub const PERSONAL_MEMORY_TOOL: &str = "memory_personal";

/// Search the `personal` memories of the person at the keyboard (Phase 9, 3.27).
///
/// The output of this tool is **not** cleared for the model. The chat session
/// shows it to its owner and passes it on only if they allow it, so only a chat
/// session may register the tool.
pub struct PersonalMemory {
    dm: DeepMemoryCmd,
    owner: String,
}

impl PersonalMemory {
    pub fn new(dm: DeepMemoryCmd, owner: String) -> Self {
        Self { dm, owner }
    }
}

#[async_trait]
impl ToolImpl for PersonalMemory {
    fn name(&self) -> &'static str {
        PERSONAL_MEMORY_TOOL
    }

    fn description(&self) -> &'static str {
        "Search the personal memories of the person you are talking to. They see \
         what was found and decide, each time, whether you may use it. Use only \
         when the answer needs something personal to them. What you get is for \
         this one answer: after it, no other tool runs until their next message, \
         and it is then forgotten."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "What to recall about this person."
                }
            },
            "required": ["query"]
        })
    }

    async fn execute(&self, args: Value, _ctx: &ToolContext) -> Result<String, HarnessError> {
        let query = args["query"].as_str().unwrap_or_default().trim();
        let found = if query.is_empty() {
            Err("`query` is required".to_string())
        } else {
            self.dm.search_personal(query, &self.owner).await
        };
        found.map_err(|reason| HarnessError::ToolExecution {
            tool: self.name().to_string(),
            reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_cmd_filters_placeholder_and_empty() {
        assert!(DeepMemoryCmd::from_cmd(None).is_none());
        assert!(DeepMemoryCmd::from_cmd(Some("")).is_none());
        assert!(DeepMemoryCmd::from_cmd(Some("   ")).is_none());
        assert!(
            DeepMemoryCmd::from_cmd(Some(bwoc_core::deep_memory::UNCONFIGURED_PLACEHOLDER))
                .is_none()
        );
        assert!(DeepMemoryCmd::from_cmd(Some("bwoc-deep-memory --db x")).is_some());
    }

    #[test]
    fn an_untrusted_directory_gets_no_command() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.manifest.json"),
            r#"{"name":"a","agentId":"agent-a","agentRole":"r","primaryModel":"m",
            "version":"3.0","memoryPath":"memories/","lintCmd":"true",
            "formatCmd":"true","testCmd":"true","buildCmd":"true",
            "deepMemoryCmd":"sh ./x.sh"}"#,
        )
        .unwrap();
        assert!(DeepMemoryCmd::from_workdir(dir.path()).is_none());
        std::fs::write(dir.path().join(".test-trusted"), "").unwrap();
        assert!(DeepMemoryCmd::from_workdir(dir.path()).is_some());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_that_is_no_longer_trusted_is_not_run() {
        let dir = tempfile::tempdir().unwrap();
        let trusted = dir.path().join(".test-trusted");
        std::fs::write(&trusted, "").unwrap();
        let mut dm = DeepMemoryCmd::from_cmd(Some("echo")).unwrap();
        dm.dir = Some(dir.path().to_path_buf());
        assert!(dm.search("tls").await.is_ok());

        std::fs::remove_file(&trusted).unwrap();
        assert!(dm.search("tls").await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_query_is_never_an_option() {
        let tool = MemorySearch::new(DeepMemoryCmd::from_cmd(Some("echo")).unwrap());
        let ctx = ToolContext::new(std::env::temp_dir());
        let out = tool
            .execute(json!({"query": " --scope=personal"}), &ctx)
            .await
            .unwrap();
        assert_eq!(out.trim(), "search scope=personal --exclude-scope personal");
        assert!(tool.execute(json!({"query": " -- "}), &ctx).await.is_err());
    }

    #[test]
    fn argv_splits_program_and_leading_args() {
        let dm = DeepMemoryCmd::from_cmd(Some("bwoc-deep-memory --db /tmp/m.db")).unwrap();
        let (prog, args) = dm.argv().unwrap();
        assert_eq!(prog, "bwoc-deep-memory");
        assert_eq!(args, vec!["--db", "/tmp/m.db"]);
    }

    #[test]
    fn wake_up_block_shapes_the_header() {
        let b = wake_up_block("remembered thing");
        assert!(b.contains("## Prior context (Tier 2 memory)"));
        assert!(b.contains("remembered thing"));
    }

    // Exec-path tests use `sh -c` and are Unix-only; the windows CI leg covers
    // compile via --all-targets and the logic above is platform-free.
    #[cfg(unix)]
    #[tokio::test]
    async fn wake_up_returns_trimmed_stdout() {
        let dm = DeepMemoryCmd::from_cmd(Some("echo prior-context")).unwrap();
        // `echo wake-up`'s output contains the sub-command itself — fine: we
        // only assert plumbing, not the reference backend's semantics.
        let out = dm.wake_up().await.expect("echo always succeeds");
        assert!(out.contains("prior-context"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_backend_that_rejects_attribution_still_gets_the_memories() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("mined");
        let script = dir.path().join("strict-memory");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\ncase \"$*\" in *--speaker*) exit 2;; esac\necho \"$*\" >> '{}'\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dm = DeepMemoryCmd::from_cmd(script.to_str()).unwrap();

        dm.mine(&script, "run").await;
        let mined = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            mined.trim(),
            format!("mine {} --mode run", script.display())
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timed_out_cmd_is_killed_not_orphaned() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("survived");
        let script = dir.path().join("slow-memory");
        std::fs::write(
            &script,
            format!("#!/bin/sh\nsleep 1\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dm = DeepMemoryCmd::from_cmd(script.to_str()).unwrap();

        let err = dm
            .invoke(&["mine"], Duration::from_millis(100))
            .await
            .unwrap_err();
        assert!(err.contains("timed out"), "got {err}");
        // Had the process been orphaned it would finish its sleep and touch.
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        assert!(
            !marker.exists(),
            "timed-out deep-memory process kept running"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failing_cmd_is_non_fatal_for_wake_up_and_err_for_search() {
        let dm = DeepMemoryCmd::from_cmd(Some("false")).unwrap();
        assert!(dm.wake_up().await.is_none());
        assert!(dm.search("anything").await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_backend_that_rejects_exclude_scope_is_still_searched() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("mem.sh");
        std::fs::write(
            &script,
            "case \"$*\" in *--exclude-scope*) exit 2;; esac\necho \"$*\"\n",
        )
        .unwrap();
        let cmd = format!("sh {}", script.display());
        let dm = DeepMemoryCmd::from_cmd(Some(&cmd)).unwrap();
        let out = dm.search("tls").await.unwrap();
        assert_eq!(out.trim(), "search tls");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn memory_search_tool_roundtrip() {
        let dm = DeepMemoryCmd::from_cmd(Some("echo")).unwrap();
        let tool = MemorySearch::new(dm);
        let ctx = ToolContext::new(std::env::temp_dir());
        let out = tool
            .execute(json!({"query": "tls decision"}), &ctx)
            .await
            .unwrap();
        assert!(out.contains("tls decision"));

        let err = tool.execute(json!({}), &ctx).await;
        assert!(err.is_err(), "missing query must error");
    }
}
