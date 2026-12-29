//! Fleet discovery + a live `bwoc-harness --chat` session.
//!
//! A [`Session`] spawns the harness in `--chat` mode and bridges its line
//! protocol ([`bwoc_core::chat_proto`]) to the TUI: a reader thread parses each
//! stdout line into a [`ChatEvent`] and forwards it over an `mpsc` channel;
//! [`Session::send`] writes a [`ChatInput`] to the child's stdin.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};

use bwoc_core::chat_proto::{ChatEvent, ChatInput};
use serde::Deserialize;

use crate::closing::{self, Closing};

/// One agent as reported by `bwoc list --json`.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentInfo {
    pub id: String,
    pub backend: String,
    /// Workspace-relative agent directory (e.g. `agents/agent-anna`), used to
    /// locate the agent's `config.manifest.json` for per-agent model/endpoint
    /// resolution. `default` tolerates an older `bwoc` that omits the field.
    #[serde(default)]
    pub path: String,
    pub running: bool,
    #[serde(rename = "inbox_count", default)]
    pub inbox_count: u32,
}

/// Whether the fleet can drive `backend` through `bwoc-harness --chat`. The one
/// definition of the harness set: `bwoc_cli::spawn::Backend::uses_harness`
/// calls this (the TUI must not depend on `bwoc-cli`). The OpenAI-compatible family and `anthropic` (the harness's
/// Anthropic Messages provider) speak `chat_proto`, while vendor CLIs
/// (claude / agy / codex / kimi / copilot / grok / pi / omp / devin / droid /
/// opencode / kilo / hermes / qodercli / qwen / cursor / mastracode) speak their own interactive
/// protocol. The exception is `claude`, which an `/agents` pane runs through
/// the harness's chat-only `cli` provider (see [`runs_on_harness_cli`]); the
/// others are opened with `bwoc chat` directly.
pub fn is_harness_drivable(backend: &str) -> bool {
    matches!(
        backend,
        "ollama" | "openai-compatible" | "openrouter" | "litellm" | "anthropic"
    )
}

/// Vendor-CLI backends the harness can still drive, through its chat-only
/// `cli` provider (`<cli> -p --model <m> --output-format json`, the CLI's own
/// login, no API key). Only `claude` speaks that print-mode contract; the
/// harness's `--cli-cmd` defaults to it.
pub fn runs_on_harness_cli(backend: &str) -> bool {
    backend == "claude"
}

/// Whether `path` is safe to join under the workspace root: non-empty and every
/// component a plain name — no root (`/`), drive prefix (`C:\`), or `..` that
/// could escape the workspace. Guards the untrusted `path` from
/// `bwoc list --json` before it selects which `config.manifest.json` to read.
pub(crate) fn is_safe_relative_path(path: &str) -> bool {
    use std::path::Component;
    let mut has_name = false;
    for component in Path::new(path).components() {
        match component {
            Component::Normal(_) => has_name = true,
            Component::CurDir => {}
            // RootDir / Prefix (absolute) or ParentDir (`..`) — reject.
            _ => return false,
        }
    }
    has_name
}

#[derive(Debug, Deserialize)]
struct FleetSnapshot {
    agents: Vec<AgentInfo>,
}

/// Run `<bwoc> list --json` and parse the fleet. Returns an empty list on any
/// failure; the caller decides what an empty fleet means (`run_fleet` treats it
/// as a user error and exits rather than opening an empty sidebar).
pub fn fetch_fleet(bwoc_bin: &str, workdir: &str) -> Vec<AgentInfo> {
    let out = Command::new(bwoc_bin)
        .args(["list", "--json", "--workspace", workdir])
        .output();
    let Ok(out) = out else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    serde_json::from_slice::<FleetSnapshot>(&out.stdout)
        .map(|s| s.agents)
        .unwrap_or_default()
}

/// Where the harness binary lives + how to reach the model — passed straight
/// through to `bwoc-harness --chat`.
///
/// The `backend` / `model` / `endpoint` here are the **fleet defaults** (seeded
/// from the launching agent). [`SessionConfig::for_agent`] derives a per-agent
/// config that overrides them from each agent's own `config.manifest.json`, so a
/// mixed fleet drives every pane with its author's declared backend and model.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub harness_bin: String,
    pub workdir: String,
    pub backend: String,
    pub model: String,
    pub endpoint: String,
}

impl SessionConfig {
    /// A per-agent config: the agent's own `backend`, plus `model` and
    /// `endpoint` read from its `<workdir>/<path>/config.manifest.json`. Any
    /// field the manifest omits (or a missing/unreadable manifest) falls back to
    /// this config's default value — never a broken empty string.
    ///
    /// `Err` when its `baseUrl` is not trusted: the seed's endpoint belongs to
    /// another agent, so falling back to it would be wrong too.
    pub fn for_agent(&self, agent: &AgentInfo) -> Result<SessionConfig, String> {
        // `agent.path` is untrusted `bwoc list --json` output. `Path::join`
        // treats an absolute path as a new base (dropping `workdir`) and honours
        // `..`, so a rooted or traversing path could read a manifest *outside*
        // the workspace and silently override this session's endpoint/model.
        // Only load when the path stays inside the workspace; otherwise fall
        // back to the fleet defaults (the backend still comes from the registry).
        let manifest = if is_safe_relative_path(&agent.path) {
            let path = Path::new(&self.workdir)
                .join(&agent.path)
                .join("config.manifest.json");
            bwoc_core::manifest::Manifest::load_from_path(&path).ok()
        } else {
            None
        };
        let model = manifest.as_ref().map(|m| m.primary_model.clone());
        let endpoint = manifest
            .as_ref()
            .map(|m| m.endpoint(&Path::new(&self.workdir).join(&agent.path)))
            .transpose()?
            .flatten();
        Ok(self.with_overrides(&agent.backend, model, endpoint))
    }

    /// Pure merge (no I/O): the agent's `backend` plus optional manifest `model`
    /// / `endpoint` layered over this config's defaults. An empty or `None`
    /// override keeps the default; a concrete value (including `"auto"`, which
    /// the harness resolves itself) is passed through.
    fn with_overrides(
        &self,
        backend: &str,
        model: Option<String>,
        endpoint: Option<String>,
    ) -> SessionConfig {
        let pick = |over: Option<String>, default: &str| {
            over.filter(|s| !s.is_empty())
                .unwrap_or_else(|| default.to_string())
        };
        SessionConfig {
            harness_bin: self.harness_bin.clone(),
            workdir: self.workdir.clone(),
            backend: backend.to_string(),
            model: pick(model, &self.model),
            endpoint: pick(endpoint, &self.endpoint),
        }
    }
}

/// A running chat session bound to one agent.
pub struct Session {
    /// `None` once [`Session::close`] handed it over.
    child: Option<Child>,
    stdin: ChildStdin,
    /// Chat events parsed off the child's stdout by the reader thread.
    pub rx: Receiver<ChatEvent>,
}

impl Session {
    /// Spawn `bwoc-harness --chat` for `agent` and start the reader thread.
    pub fn spawn(agent: &str, cfg: &SessionConfig) -> std::io::Result<Self> {
        // An empty model omits `--model` entirely — matching the single-agent
        // path, so the harness falls back to its own default rather than being
        // handed an empty (invalid) model string.
        let mut args: Vec<&str> = vec![
            "--chat",
            "--agent",
            agent,
            "--workdir",
            &cfg.workdir,
            "--backend",
            &cfg.backend,
            "--endpoint",
            &cfg.endpoint,
        ];
        if !cfg.model.is_empty() {
            args.push("--model");
            args.push(&cfg.model);
        }
        let mut child = Command::new(&cfg.harness_bin)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(crate::harness_stderr())
            .spawn()?;

        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, rx): (Sender<ChatEvent>, Receiver<ChatEvent>) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                match serde_json::from_str::<ChatEvent>(line) {
                    Ok(ev) => {
                        let is_bye = matches!(ev, ChatEvent::Bye);
                        if tx.send(ev).is_err() || is_bye {
                            break;
                        }
                    }
                    // Non-JSON chatter (a stray print) — ignore, keep reading.
                    Err(_) => continue,
                }
            }
        });

        Ok(Self {
            child: Some(child),
            stdin,
            rx,
        })
    }

    /// The child's stdin, for the same key handling the main pane uses.
    pub fn stdin_mut(&mut self) -> &mut ChildStdin {
        &mut self.stdin
    }

    /// Whether the child is still running. Used to reap a session whose harness
    /// exited *without* emitting `Bye` (channel disconnect alone can't be told
    /// apart from "no messages yet" via `try_iter`).
    pub fn is_alive(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    /// Send one input line to the session. Best-effort — a broken pipe means the
    /// child died; the caller notices via the reader channel closing.
    pub fn send(&mut self, input: &ChatInput) {
        if let Ok(mut line) = input.to_line() {
            line.push('\n');
            let _ = self.stdin.write_all(line.as_bytes());
            let _ = self.stdin.flush();
        }
    }

    /// Tell the session, shown in `app`, to quit, and hand over what is left of
    /// it. `None` when it is still starting: it is then ended (see `Drop`),
    /// having nothing to save.
    pub(crate) fn close(mut self, app: &crate::App) -> Option<Closing> {
        if !app.ready {
            return None;
        }
        closing::ask_to_quit(&mut self.stdin, app.open_turns);
        let rx = std::mem::replace(&mut self.rx, std::sync::mpsc::channel().1);
        Some(Closing::new(self.child.take()?, rx, app.done))
    }
}

impl Drop for Session {
    /// Only a session that [`Session::close`] did not hand over gets here with a
    /// child: end it, so no orphan lingers.
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_claude_runs_through_the_harness_cli_provider() {
        assert!(runs_on_harness_cli("claude"));
        for other in [
            "codex",
            "kimi",
            "antigravity",
            "copilot",
            "grok",
            "pi",
            "cursor",
            "ollama",
            "litellm",
        ] {
            assert!(!runs_on_harness_cli(other), "{other}");
        }
    }

    fn defaults() -> SessionConfig {
        SessionConfig {
            harness_bin: "/bin/bwoc-harness".into(),
            workdir: "/ws".into(),
            backend: "ollama".into(),
            model: "seed-model".into(),
            endpoint: "http://seed/v1".into(),
        }
    }

    #[test]
    fn harness_drivable_matches_uses_harness() {
        for b in [
            "ollama",
            "openai-compatible",
            "openrouter",
            "litellm",
            "anthropic",
        ] {
            assert!(is_harness_drivable(b), "{b} should be drivable");
        }
        for b in [
            "claude",
            "agy",
            "codex",
            "kimi",
            "copilot",
            "grok",
            "pi",
            "omp",
            "devin",
            "droid",
            "opencode",
            "kilo",
            "hermes",
            "qodercli",
            "qwen",
            "cursor",
            "mastracode",
            "cli",
            "",
        ] {
            assert!(!is_harness_drivable(b), "{b} should not be drivable");
        }
    }

    #[test]
    fn overrides_use_agent_values_when_present() {
        let cfg = defaults().with_overrides(
            "openrouter",
            Some("vendor/model-x".into()),
            Some("https://openrouter.ai/api/v1".into()),
        );
        assert_eq!(cfg.backend, "openrouter");
        assert_eq!(cfg.model, "vendor/model-x");
        assert_eq!(cfg.endpoint, "https://openrouter.ai/api/v1");
        // Shared bits are preserved verbatim.
        assert_eq!(cfg.harness_bin, "/bin/bwoc-harness");
        assert_eq!(cfg.workdir, "/ws");
    }

    #[test]
    fn overrides_fall_back_on_missing_or_empty() {
        // None (manifest field absent) and empty string both keep the default.
        let cfg = defaults().with_overrides("openai-compatible", None, Some(String::new()));
        assert_eq!(cfg.backend, "openai-compatible");
        assert_eq!(cfg.model, "seed-model");
        assert_eq!(cfg.endpoint, "http://seed/v1");
    }

    #[test]
    fn safe_relative_path_accepts_workspace_dirs() {
        for p in ["agents/agent-anna", "./agents/x", "agent-pi", "a/b/c"] {
            assert!(is_safe_relative_path(p), "{p} should be accepted");
        }
    }

    #[test]
    fn safe_relative_path_rejects_escape_and_empty() {
        for p in [
            "",
            "/etc/passwd",
            "../secrets",
            "agents/../../etc",
            "..",
            "./..",
        ] {
            assert!(!is_safe_relative_path(p), "{p} should be rejected");
        }
    }

    #[test]
    fn for_agent_ignores_manifest_on_unsafe_path() {
        // An absolute path must not be joined/loaded — endpoint/model stay on the
        // fleet defaults (backend still taken from the untrusted-but-gated field).
        let agent = AgentInfo {
            id: "agent-x".into(),
            backend: "openrouter".into(),
            path: "/etc".into(),
            running: false,
            inbox_count: 0,
        };
        let cfg = defaults().for_agent(&agent).unwrap();
        assert_eq!(cfg.backend, "openrouter");
        assert_eq!(cfg.model, "seed-model");
        assert_eq!(cfg.endpoint, "http://seed/v1");
    }

    #[test]
    fn override_passes_auto_model_through() {
        // "auto" is a real primaryModel value the harness resolves — not empty,
        // so it must reach the session rather than collapsing to the default.
        let cfg = defaults().with_overrides("ollama", Some("auto".into()), None);
        assert_eq!(cfg.model, "auto");
    }

    /// The harness says `Bye` before it saves the conversation, so ending it
    /// right after `Quit` lost the save.
    #[cfg(unix)]
    #[test]
    fn a_closed_session_still_saves() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("harness");
        let saved = dir.path().join("saved");
        let script = format!(
            "#!/bin/sh\ngrep -q quit\necho '{{\"type\":\"bye\"}}'\nsleep 0.3\ntouch '{}'\n",
            saved.display()
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cfg = SessionConfig {
            harness_bin: bin.to_string_lossy().into_owned(),
            ..defaults()
        };
        // Another test starting a process while the script was open for writing
        // makes it "text file busy" for a moment.
        let session = std::iter::repeat_with(|| Session::spawn("a", &cfg))
            .take(50)
            .find_map(|s| {
                s.map_err(|_| std::thread::sleep(std::time::Duration::from_millis(20)))
                    .ok()
            })
            .unwrap();
        let mut app = crate::App::new("a".into(), "ollama");
        app.ready = true;
        let closing = session.close(&app).unwrap();
        let limit = std::time::Duration::from_secs(20);
        let left = closing::wait(vec![closing], limit, |_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            Ok(false)
        });
        assert_eq!(left, closing::Left::default());
        assert!(saved.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_session_that_is_still_starting_is_ended_at_once() {
        let cfg = SessionConfig {
            harness_bin: "yes".into(),
            ..defaults()
        };
        let session = Session::spawn("a", &cfg).unwrap();
        let app = crate::App::new("a".into(), "ollama");
        assert!(session.close(&app).is_none());
    }
}
