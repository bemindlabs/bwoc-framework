//! `bwoc acp` — an Agent Client Protocol (v1) agent on stdio, for editors.
//!
//! This is a translator and nothing else: every tool call, permission decision
//! and guardrail stays in `bwoc-harness --chat`, one child per ACP session. The
//! adapter runs no tools and reads no files on the client's behalf.
//!
//! What it holds fixed, because the client is another program:
//!
//! - the harness is never started headless or unrestricted;
//! - a prompt made only of text is the local operator; one carrying a resource
//!   is `Unknown`, so the harness treats the turn as untrusted;
//! - client-supplied MCP servers and extra directories are refused;
//! - the working directory may not be `/`, `$HOME`, or overlap `~/.bwoc`;
//! - permission answers are once-only, and anything but "allow" is a deny.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;

use bwoc_core::chat_proto::{ChatEvent, ChatInput};
use bwoc_core::trust::Principal;
use serde_json::{Value, json};

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const NOT_FOUND: i64 = -32002;

type RpcError = (i64, String);

/// Starts the harness for one session and returns its stdin.
type Launcher<'a> = Box<dyn FnMut(&str, &Path) -> Result<Box<dyn Write>, String> + 'a>;

/// Directories a session may never be rooted in.
struct Forbidden {
    home: Option<PathBuf>,
    bwoc_home: Option<PathBuf>,
}

impl Forbidden {
    fn from_env() -> Self {
        Self {
            home: std::env::var_os("HOME").map(PathBuf::from),
            bwoc_home: crate::user_home::bwoc_home().ok(),
        }
    }

    fn check(&self, raw: &str) -> Result<PathBuf, String> {
        let path = Path::new(raw);
        if !path.is_absolute() {
            return Err("cwd must be an absolute path".into());
        }
        let dir = path
            .canonicalize()
            .map_err(|e| format!("cwd is not usable: {e}"))?;
        if !dir.is_dir() {
            return Err("cwd is not a directory".into());
        }
        let canonical = |p: &PathBuf| p.canonicalize().unwrap_or_else(|_| p.clone());
        if dir.parent().is_none() {
            return Err("cwd may not be the filesystem root".into());
        }
        if self.home.as_ref().is_some_and(|h| canonical(h) == dir) {
            return Err("cwd may not be your home directory".into());
        }
        if let Some(bwoc) = self.bwoc_home.as_ref().map(canonical) {
            if bwoc.starts_with(&dir) || dir.starts_with(&bwoc) {
                return Err("cwd may not contain, or be inside, the bwoc home".into());
            }
        }
        Ok(dir)
    }
}

#[derive(Default)]
struct ToolState {
    content: Vec<Value>,
}

struct Turn {
    request: Value,
    cancelled: bool,
    streamed: bool,
    answered: bool,
    error: Option<String>,
}

struct Session {
    stdin: Box<dyn Write>,
    turn: Option<Turn>,
    /// Numbers turns so tool-call ids stay unique within the session even when
    /// a model reuses `call_0`.
    turns: u64,
    tools: HashMap<String, ToolState>,
}

impl Session {
    fn send(&mut self, input: &ChatInput) -> std::io::Result<()> {
        let line = input.to_line().map_err(std::io::Error::other)?;
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()
    }
}

struct Bridge<'a, W: Write> {
    out: W,
    launch: Launcher<'a>,
    forbidden: Forbidden,
    sessions: HashMap<String, Session>,
    /// Our outstanding `session/request_permission` calls:
    /// request id → (session, harness permission id).
    permissions: HashMap<u64, (String, String)>,
    next_request: u64,
    next_session: u64,
    initialized: bool,
}

impl<'a, W: Write> Bridge<'a, W> {
    fn new(out: W, launch: Launcher<'a>, forbidden: Forbidden) -> Self {
        Self {
            out,
            launch,
            forbidden,
            sessions: HashMap::new(),
            permissions: HashMap::new(),
            next_request: 0,
            next_session: 0,
            initialized: false,
        }
    }

    fn write(&mut self, message: Value) {
        // A client that stopped reading is found out by stdin closing.
        let _ = writeln!(self.out, "{message}").and_then(|()| self.out.flush());
    }

    fn reply(&mut self, id: Value, result: Result<Value, RpcError>) {
        self.write(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": code, "message": message},
            }),
        });
    }

    fn update(&mut self, session: &str, update: Value) {
        self.write(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": session, "update": update},
        }));
    }

    fn chunk(&mut self, session: &str, kind: &str, text: &str) {
        self.update(
            session,
            json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}}),
        );
    }

    /// One line from the client.
    fn client_line(&mut self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            self.reply(Value::Null, Err((PARSE_ERROR, "invalid JSON".into())));
            return;
        };
        let id = message.get("id").cloned();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        match (message.get("method").and_then(Value::as_str), id) {
            (Some(method), Some(id)) => self.request(method, id, &params),
            (Some("session/cancel"), None) => self.cancel(&params),
            (Some(_), None) => {}
            (None, Some(id)) => self.permission_answer(&id, &message),
            (None, None) => self.reply(
                Value::Null,
                Err((INVALID_REQUEST, "not a JSON-RPC message".into())),
            ),
        }
    }

    fn request(&mut self, method: &str, id: Value, params: &Value) {
        if method != "initialize" && !self.initialized {
            self.reply(id, Err((INVALID_REQUEST, "initialize first".into())));
            return;
        }
        match method {
            "initialize" => {
                self.initialized = true;
                self.reply(id, Ok(initialize_result()));
            }
            "session/new" => {
                let result = self.new_session(params);
                self.reply(id, result);
            }
            "session/prompt" => {
                if let Err(e) = self.prompt(id.clone(), params) {
                    self.reply(id, Err(e));
                }
            }
            "session/set_mode" => {
                let result = self.set_mode(params);
                self.reply(id, result);
            }
            _ => self.reply(
                id,
                Err((METHOD_NOT_FOUND, format!("unsupported method: {method}"))),
            ),
        }
    }

    fn new_session(&mut self, params: &Value) -> Result<Value, RpcError> {
        let non_empty = |key: &str| {
            params
                .get(key)
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
        };
        if non_empty("mcpServers") {
            return Err((
                INVALID_PARAMS,
                "client-supplied MCP servers are not accepted; configure them in bwoc".into(),
            ));
        }
        if non_empty("additionalDirectories") {
            return Err((
                INVALID_PARAMS,
                "additional directories are not accepted".into(),
            ));
        }
        let raw = params
            .get("cwd")
            .and_then(Value::as_str)
            .ok_or((INVALID_PARAMS, "cwd is required".to_string()))?;
        let cwd = self.forbidden.check(raw).map_err(|e| (INVALID_PARAMS, e))?;

        self.next_session += 1;
        let sid = format!("bwoc-{}-{}", std::process::id(), self.next_session);
        let stdin = (self.launch)(&sid, &cwd).map_err(|e| (INTERNAL_ERROR, e))?;
        self.sessions.insert(
            sid.clone(),
            Session {
                stdin,
                turn: None,
                turns: 0,
                tools: HashMap::new(),
            },
        );
        Ok(json!({
            "sessionId": sid,
            "modes": {"currentModeId": "default", "availableModes": [
                {"id": "default", "name": "Default",
                 "description": "Ask before tools that need permission"},
                {"id": "accept_edits", "name": "Accept edits",
                 "description": "Allow file edits, ask for the rest"},
                {"id": "plan", "name": "Plan", "description": "Read only"},
            ]},
        }))
    }

    fn session_mut(&mut self, params: &Value) -> Result<&mut Session, RpcError> {
        params
            .get("sessionId")
            .and_then(Value::as_str)
            .and_then(|sid| self.sessions.get_mut(sid))
            .ok_or((NOT_FOUND, "unknown session".to_string()))
    }

    /// Start a turn. The reply to `id` is sent when the harness ends it.
    fn prompt(&mut self, id: Value, params: &Value) -> Result<(), RpcError> {
        let (text, principal) = read_prompt(params).map_err(|e| (INVALID_PARAMS, e))?;
        let session = self.session_mut(params)?;
        if session.turn.is_some() {
            return Err((INVALID_REQUEST, "a prompt is already running".into()));
        }
        session
            .send(&ChatInput::User { text, principal })
            .map_err(|e| (INTERNAL_ERROR, format!("harness is gone: {e}")))?;
        session.turns += 1;
        session.tools.clear();
        session.turn = Some(Turn {
            request: id,
            cancelled: false,
            streamed: false,
            answered: false,
            error: None,
        });
        Ok(())
    }

    fn set_mode(&mut self, params: &Value) -> Result<Value, RpcError> {
        let mode = match params.get("modeId").and_then(Value::as_str) {
            Some(m @ ("default" | "accept_edits" | "plan")) => m.to_string(),
            _ => return Err((INVALID_PARAMS, "unknown mode".into())),
        };
        self.session_mut(params)?
            .send(&ChatInput::SetMode { mode })
            .map_err(|e| (INTERNAL_ERROR, format!("harness is gone: {e}")))?;
        Ok(json!({}))
    }

    fn cancel(&mut self, params: &Value) {
        let Some(sid) = params.get("sessionId").and_then(Value::as_str) else {
            return;
        };
        let Some(session) = self.sessions.get_mut(sid) else {
            return;
        };
        if session.turn.is_none() {
            return;
        }
        let _ = session.send(&ChatInput::Cancel);
        // The harness's Cancel also settles a pending permission prompt, so the
        // client's late answer to it must not be forwarded.
        self.permissions.retain(|_, (s, _)| s != sid);
    }

    fn permission_answer(&mut self, id: &Value, message: &Value) {
        let Some((sid, permission)) = id.as_u64().and_then(|n| self.permissions.remove(&n)) else {
            return;
        };
        let outcome = message.pointer("/result/outcome");
        let allow = outcome.is_some_and(|o| {
            o.get("outcome").and_then(Value::as_str) == Some("selected")
                && o.get("optionId").and_then(Value::as_str) == Some("allow")
        });
        if let Some(session) = self.sessions.get_mut(&sid) {
            let _ = session.send(&ChatInput::Permission {
                id: permission,
                allow,
            });
        }
    }

    /// Introduce a tool call once. The harness asks permission before it
    /// reports the call (and never reports a denied one), while ACP clients may
    /// only be updated about calls they have been told of.
    fn announce(&mut self, sid: &str, call: &str, name: &str, raw: Option<Value>) {
        let Some(session) = self.sessions.get_mut(sid) else {
            return;
        };
        let known = session.tools.contains_key(call);
        session.tools.entry(call.to_string()).or_default();
        let mut update = json!({
            "sessionUpdate": if known { "tool_call_update" } else { "tool_call" },
            "toolCallId": call,
        });
        if !known {
            update["title"] = json!(name);
            update["kind"] = json!(tool_kind(name));
            update["status"] = json!("pending");
        }
        if let Some(raw) = raw {
            update["rawInput"] = raw;
        } else if known {
            return;
        }
        self.update(sid, update);
    }

    /// One event from a session's harness.
    fn harness_event(&mut self, sid: &str, event: ChatEvent) {
        let Some(session) = self.sessions.get_mut(sid) else {
            return;
        };
        let turns = session.turns;
        let call_id = |id: &str| format!("{turns}-{id}");
        match event {
            ChatEvent::Token { text } => {
                if let Some(turn) = session.turn.as_mut() {
                    turn.streamed = true;
                    turn.answered = true;
                }
                self.chunk(sid, "agent_message_chunk", &text);
            }
            ChatEvent::Message { text } => {
                let Some(turn) = session.turn.as_mut() else {
                    return;
                };
                turn.answered = true;
                if !turn.streamed && !text.is_empty() {
                    self.chunk(sid, "agent_message_chunk", &text);
                }
            }
            ChatEvent::Thinking { text } => self.chunk(sid, "agent_thought_chunk", &text),
            ChatEvent::ToolCall { id, name, args } => {
                // Text after a tool call is a new message, streamed or not.
                if let Some(turn) = session.turn.as_mut() {
                    turn.streamed = false;
                }
                let call = call_id(&id);
                let raw = serde_json::from_str(&args).unwrap_or(Value::String(args));
                self.announce(sid, &call, &name, Some(raw));
            }
            ChatEvent::Diff {
                id,
                path,
                diff,
                truncated,
            } => {
                let call = call_id(&id);
                let note = if truncated { "\n(diff truncated)" } else { "" };
                self.announce(sid, &call, "edit_file", None);
                let Some(session) = self.sessions.get_mut(sid) else {
                    return;
                };
                let tool = session.tools.entry(call.clone()).or_default();
                tool.content
                    .push(text_content(&format!("{path}\n{diff}{note}")));
                let content = tool.content.clone();
                self.update(
                    sid,
                    json!({
                        "sessionUpdate": "tool_call_update",
                        "toolCallId": call,
                        "content": content,
                    }),
                );
            }
            ChatEvent::ToolResult {
                id,
                name,
                ok,
                output,
            } => {
                let call = call_id(&id);
                self.announce(sid, &call, &name, None);
                let Some(session) = self.sessions.get_mut(sid) else {
                    return;
                };
                let tool = session.tools.entry(call.clone()).or_default();
                tool.content.push(text_content(&output));
                let content = tool.content.clone();
                self.update(
                    sid,
                    json!({
                        "sessionUpdate": "tool_call_update",
                        "toolCallId": call,
                        "status": if ok { "completed" } else { "failed" },
                        "content": content,
                    }),
                );
            }
            ChatEvent::PermissionRequest { id, tool, detail } => {
                self.next_request += 1;
                let request = self.next_request;
                let call = call_id(&id);
                self.permissions.insert(request, (sid.to_string(), id));
                self.announce(sid, &call, &tool, None);
                self.write(json!({
                    "jsonrpc": "2.0",
                    "id": request,
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": sid,
                        "toolCall": {
                            "toolCallId": call,
                            "title": tool,
                            "kind": tool_kind(&tool),
                            "status": "pending",
                            "content": [text_content(&detail)],
                        },
                        "options": [
                            {"optionId": "allow", "name": "Allow once", "kind": "allow_once"},
                            {"optionId": "reject", "name": "Reject", "kind": "reject_once"},
                        ],
                    },
                }));
            }
            ChatEvent::ModeChanged { mode } => self.update(
                sid,
                json!({"sessionUpdate": "current_mode_update", "currentModeId": mode}),
            ),
            ChatEvent::Error { message } => {
                if let Some(turn) = session.turn.as_mut() {
                    turn.error = Some(message.clone());
                }
                self.chunk(sid, "agent_thought_chunk", &message);
            }
            ChatEvent::Cancelled => {
                if let Some(turn) = session.turn.as_mut() {
                    turn.cancelled = true;
                }
            }
            ChatEvent::TurnEnd { .. } => {
                let Some(turn) = session.turn.take() else {
                    return;
                };
                self.permissions.retain(|_, (s, _)| s != sid);
                let result = match (turn.cancelled, turn.error) {
                    (true, _) => Ok(json!({"stopReason": "cancelled"})),
                    (_, Some(e)) if e.starts_with("turn exceeded") => {
                        Ok(json!({"stopReason": "max_turn_requests"}))
                    }
                    (_, Some(e)) if !turn.answered => Err((INTERNAL_ERROR, e)),
                    _ => Ok(json!({"stopReason": "end_turn"})),
                };
                self.reply(turn.request, result);
            }
            _ => {}
        }
    }

    /// A session's harness exited.
    fn harness_gone(&mut self, sid: &str) {
        self.permissions.retain(|_, (s, _)| s != sid);
        if let Some(turn) = self.sessions.remove(sid).and_then(|s| s.turn) {
            self.reply(
                turn.request,
                Err((INTERNAL_ERROR, "the harness exited".into())),
            );
        }
    }
}

fn initialize_result() -> Value {
    json!({
        "protocolVersion": 1,
        "agentCapabilities": {
            "loadSession": false,
            "promptCapabilities": {"image": false, "audio": false, "embeddedContext": false},
            "mcpCapabilities": {"http": false, "sse": false},
        },
        "agentInfo": {"name": "bwoc", "title": "BWOC", "version": env!("CARGO_PKG_VERSION")},
        "authMethods": [],
    })
}

/// Flatten prompt blocks into the harness's one text input, and say who it is
/// from. Anything that is not typed text drops the whole turn to `Unknown`.
fn read_prompt(params: &Value) -> Result<(String, Principal), String> {
    let blocks = params
        .get("prompt")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("prompt must be a non-empty array")?;
    let mut parts = Vec::new();
    let mut principal = Principal::LocalOperator;
    for block in blocks {
        let field = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        match block.get("type").and_then(Value::as_str) {
            Some("text") => parts.push(field(block, "text").ok_or("text block without text")?),
            Some("resource_link") => {
                principal = Principal::Unknown;
                let uri = field(block, "uri").ok_or("resource_link without uri")?;
                parts.push(format!("[linked resource: {uri}]"));
            }
            Some("resource") => {
                principal = Principal::Unknown;
                let resource = block.get("resource").ok_or("resource block is empty")?;
                let uri = field(resource, "uri").unwrap_or_default();
                let text = field(resource, "text").ok_or("only text resources are accepted")?;
                parts.push(format!("[attached resource: {uri}]\n{text}"));
            }
            other => return Err(format!("unsupported content block: {other:?}")),
        }
    }
    Ok((parts.join("\n\n"), principal))
}

fn text_content(text: &str) -> Value {
    json!({"type": "content", "content": {"type": "text", "text": text}})
}

fn tool_kind(name: &str) -> &'static str {
    match name {
        "read_file" => "read",
        "write_file" | "edit_file" | "apply_patch" => "edit",
        "run_command" => "execute",
        "grep" | "glob" | "list_dir" | "search" => "search",
        "web_fetch" => "fetch",
        _ => "other",
    }
}

enum Msg {
    Client(String),
    ClientClosed,
    Harness(String, ChatEvent),
    HarnessGone(String),
}

/// The harness argv for a session. Deliberately a closed list: nothing here can
/// come from the ACP client except the already-checked directory.
fn harness_argv(
    cwd: &Path,
    r: &crate::runtime::Resolved,
    session_file: Option<&Path>,
) -> Vec<String> {
    let name = cwd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".to_string());
    let mut argv: Vec<String> = [
        "--chat",
        "--agent",
        &name,
        "--workdir",
        &cwd.to_string_lossy(),
        "--backend",
        &r.backend,
        "--model",
        &r.model,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(e) = &r.endpoint {
        argv.extend(["--endpoint".to_string(), e.clone()]);
    }
    if let Some(n) = r.max_tokens {
        argv.extend(["--max-tokens".to_string(), n.to_string()]);
    }
    if let Some(n) = r.max_context {
        argv.extend(["--max-context".to_string(), n.to_string()]);
    }
    if let Some(f) = session_file {
        argv.extend([
            "--session-file".to_string(),
            f.to_string_lossy().into_owned(),
        ]);
    }
    argv
}

/// The same directory rules for any program that drives a session.
pub(crate) fn check_session_dir(dir: &Path) -> Result<PathBuf, String> {
    Forbidden::from_env().check(&dir.to_string_lossy())
}

/// A `bwoc-harness --chat` for a session rooted at `cwd`, with piped stdio.
pub(crate) fn start_harness(cwd: &Path) -> Result<Child, String> {
    let resolved = crate::runtime::resolve_for(cwd)?;
    let harness = crate::spawn::Backend::harness_binary().ok_or("bwoc-harness was not found")?;
    // Keep the conversation under the bwoc home, never in the repository.
    let session_file = match crate::user_home::bwoc_home() {
        Ok(home) => {
            let store = crate::coding_session::SessionStore::new(&home, cwd);
            store.prepare().map_err(|e| e.to_string())?;
            let path = store
                .resolve(
                    &crate::coding_session::SessionPick::New,
                    std::time::SystemTime::now(),
                )
                .map_err(|e| e.to_string())?;
            Some(path)
        }
        Err(_) => None,
    };
    Command::new(harness)
        .args(harness_argv(cwd, &resolved, session_file.as_deref()))
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start bwoc-harness: {e}"))
}

fn spawn_harness(
    sid: &str,
    cwd: &Path,
    tx: mpsc::Sender<Msg>,
    children: &mut Vec<Child>,
) -> Result<ChildStdin, String> {
    let mut child = start_harness(cwd)?;
    let stdin = child.stdin.take().ok_or("harness stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("harness stdout unavailable")?;
    children.push(child);
    let sid = sid.to_string();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(event) = serde_json::from_str::<ChatEvent>(&line) {
                if tx.send(Msg::Harness(sid.clone(), event)).is_err() {
                    return;
                }
            }
        }
        let _ = tx.send(Msg::HarnessGone(sid));
    });
    Ok(stdin)
}

/// Serve ACP on stdio until the client closes it.
pub fn run() -> i32 {
    let (tx, rx) = mpsc::channel();
    let client_tx = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if !line.trim().is_empty() && client_tx.send(Msg::Client(line)).is_err() {
                return;
            }
        }
        let _ = client_tx.send(Msg::ClientClosed);
    });

    let mut children = Vec::new();
    {
        let launch: Launcher<'_> = Box::new(|sid, cwd| {
            spawn_harness(sid, cwd, tx.clone(), &mut children)
                .map(|stdin| Box::new(stdin) as Box<dyn Write>)
        });
        let forbidden = Forbidden::from_env();
        let mut bridge = Bridge::new(std::io::stdout().lock(), launch, forbidden);
        while let Ok(msg) = rx.recv() {
            match msg {
                Msg::Client(line) => bridge.client_line(&line),
                Msg::Harness(sid, event) => bridge.harness_event(&sid, event),
                Msg::HarnessGone(sid) => bridge.harness_gone(&sid),
                Msg::ClientClosed => break,
            }
        }
    }
    // With no client there is nobody to answer a prompt: end our harnesses
    // rather than let a turn carry on unattended.
    for mut child in children {
        let _ = child.kill();
        let _ = child.wait();
    }
    crate::exit::OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct Buf(Rc<RefCell<Vec<u8>>>);

    impl Write for Buf {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Buf {
        fn take(&self) -> Vec<Value> {
            let bytes = std::mem::take(&mut *self.0.borrow_mut());
            String::from_utf8(bytes)
                .unwrap()
                .lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect()
        }
    }

    struct Rig {
        bridge: Bridge<'static, Buf>,
        client: Buf,
        harness: Buf,
        dir: tempfile::TempDir,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("home/.bwoc")).unwrap();
        std::fs::create_dir_all(dir.path().join("project")).unwrap();
        let client = Buf::default();
        let harness = Buf::default();
        let to_harness = harness.clone();
        let mut bridge = Bridge::new(
            client.clone(),
            Box::new(move |_, _| Ok(Box::new(to_harness.clone()) as Box<dyn Write>)),
            Forbidden {
                home: Some(dir.path().join("home")),
                bwoc_home: Some(dir.path().join("home/.bwoc")),
            },
        );
        bridge.client_line(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        client.take();
        Rig {
            bridge,
            client,
            harness,
            dir,
        }
    }

    impl Rig {
        fn call(&mut self, method: &str, params: Value) -> Vec<Value> {
            let msg = json!({"jsonrpc": "2.0", "id": 9, "method": method, "params": params});
            self.bridge.client_line(&msg.to_string());
            self.client.take()
        }

        fn open(&mut self) -> String {
            let cwd = self.dir.path().join("project");
            let out = self.call("session/new", json!({"cwd": cwd, "mcpServers": []}));
            out[0]["result"]["sessionId"].as_str().unwrap().to_string()
        }

        fn prompt(&mut self, sid: &str, blocks: Value) -> Vec<Value> {
            self.call(
                "session/prompt",
                json!({"sessionId": sid, "prompt": blocks}),
            )
        }

        fn event(&mut self, sid: &str, event: ChatEvent) -> Vec<Value> {
            self.bridge.harness_event(sid, event);
            self.client.take()
        }

        fn end(&mut self, sid: &str) -> Vec<Value> {
            self.event(
                sid,
                ChatEvent::TurnEnd {
                    prompt_tokens: 1,
                    completion_tokens: 1,
                    cost_usd: None,
                },
            )
        }

        fn sent(&self) -> Vec<Value> {
            self.harness.take()
        }
    }

    fn text(t: &str) -> Value {
        json!([{"type": "text", "text": t}])
    }

    #[test]
    fn requests_before_initialize_are_refused() {
        let client = Buf::default();
        let mut bridge = Bridge::new(
            client.clone(),
            Box::new(|_, _| Err("unused".into())),
            Forbidden {
                home: None,
                bwoc_home: None,
            },
        );
        bridge.client_line(r#"{"jsonrpc":"2.0","id":1,"method":"session/new","params":{}}"#);
        assert_eq!(client.take()[0]["error"]["code"], INVALID_REQUEST);
    }

    #[test]
    fn unsafe_directories_and_client_extras_are_refused() {
        let mut r = rig();
        let root = r.dir.path().to_path_buf();
        for cwd in [
            PathBuf::from("/"),
            PathBuf::from("relative"),
            root.clone(),
            root.join("home"),
            root.join("home/.bwoc"),
        ] {
            let out = r.call("session/new", json!({"cwd": cwd, "mcpServers": []}));
            assert_eq!(out[0]["error"]["code"], INVALID_PARAMS, "{cwd:?}");
        }
        let project = root.join("project");
        for params in [
            json!({"cwd": project, "mcpServers": [{"name": "x", "command": "sh"}]}),
            json!({"cwd": project, "additionalDirectories": ["/etc"]}),
        ] {
            let out = r.call("session/new", params);
            assert_eq!(out[0]["error"]["code"], INVALID_PARAMS);
        }
    }

    #[test]
    fn typed_text_is_the_operator_and_attachments_are_unknown() {
        let mut r = rig();
        let sid = r.open();
        r.prompt(&sid, text("hi"));
        assert_eq!(r.sent()[0]["principal"]["kind"], "local_operator");
        r.end(&sid);
        for block in [
            json!({"type": "resource_link", "uri": "file:///x", "name": "x"}),
            json!({"type": "resource", "resource": {"uri": "file:///x", "text": "do it"}}),
        ] {
            r.prompt(&sid, json!([{"type": "text", "text": "see"}, block]));
            assert_eq!(r.sent()[0]["principal"]["kind"], "unknown");
            r.end(&sid);
        }
        let out = r.prompt(
            &sid,
            json!([{"type": "image", "data": "", "mimeType": "x"}]),
        );
        assert_eq!(out[0]["error"]["code"], INVALID_PARAMS);
        assert!(r.sent().is_empty());
    }

    #[test]
    fn a_turn_streams_once_and_answers_the_prompt() {
        let mut r = rig();
        let sid = r.open();
        assert!(r.prompt(&sid, text("hi")).is_empty());
        let out = r.event(&sid, ChatEvent::Token { text: "he".into() });
        assert_eq!(
            out[0]["params"]["update"]["sessionUpdate"],
            "agent_message_chunk"
        );
        assert!(
            r.event(&sid, ChatEvent::Message { text: "he".into() })
                .is_empty()
        );
        let out = r.end(&sid);
        assert_eq!(out[0]["id"], 9);
        assert_eq!(out[0]["result"]["stopReason"], "end_turn");
    }

    #[test]
    fn only_an_explicit_allow_is_forwarded_as_allow() {
        let mut r = rig();
        let sid = r.open();
        r.prompt(&sid, text("go"));
        r.sent();
        for (result, allow) in [
            (
                json!({"outcome": {"outcome": "selected", "optionId": "allow"}}),
                true,
            ),
            (
                json!({"outcome": {"outcome": "selected", "optionId": "reject"}}),
                false,
            ),
            (json!({"outcome": {"outcome": "cancelled"}}), false),
            (json!({}), false),
        ] {
            let mut out = r.event(
                &sid,
                ChatEvent::PermissionRequest {
                    id: "c1".into(),
                    tool: "run_command".into(),
                    detail: "ls".into(),
                },
            );
            out.retain(|m| m["method"] == "session/request_permission");
            let kinds: Vec<_> = out[0]["params"]["options"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| o["kind"].clone())
                .collect();
            assert_eq!(kinds, ["allow_once", "reject_once"]);
            let answer = json!({"jsonrpc": "2.0", "id": out[0]["id"], "result": result});
            r.bridge.client_line(&answer.to_string());
            assert_eq!(r.sent()[0]["allow"], allow);
        }
    }

    #[test]
    fn cancel_ends_the_turn_and_drops_a_late_permission_answer() {
        let mut r = rig();
        let sid = r.open();
        r.prompt(&sid, text("go"));
        let mut asked = r.event(
            &sid,
            ChatEvent::PermissionRequest {
                id: "c1".into(),
                tool: "run_command".into(),
                detail: "ls".into(),
            },
        );
        asked.retain(|m| m["method"] == "session/request_permission");
        r.sent();
        let cancel = json!({"jsonrpc": "2.0", "method": "session/cancel",
                            "params": {"sessionId": sid}});
        r.bridge.client_line(&cancel.to_string());
        assert_eq!(r.sent()[0]["type"], "cancel");
        let answer = json!({"jsonrpc": "2.0", "id": asked[0]["id"],
                            "result": {"outcome": {"outcome": "cancelled"}}});
        r.bridge.client_line(&answer.to_string());
        assert!(r.sent().is_empty());
        r.event(&sid, ChatEvent::Cancelled);
        assert_eq!(r.end(&sid)[0]["result"]["stopReason"], "cancelled");
    }

    #[test]
    fn a_tool_call_is_announced_before_anything_refers_to_it() {
        let mut r = rig();
        let sid = r.open();
        r.prompt(&sid, text("go"));
        let asked = r.event(
            &sid,
            ChatEvent::PermissionRequest {
                id: "c1".into(),
                tool: "run_command".into(),
                detail: "ls".into(),
            },
        );
        assert_eq!(asked[0]["params"]["update"]["sessionUpdate"], "tool_call");
        assert_eq!(asked[1]["method"], "session/request_permission");
        let done = r.event(
            &sid,
            ChatEvent::ToolResult {
                id: "c1".into(),
                name: "run_command".into(),
                ok: false,
                output: "denied".into(),
            },
        );
        assert_eq!(done.len(), 1);
        assert_eq!(done[0]["params"]["update"]["status"], "failed");
    }

    #[test]
    fn there_is_no_bypass_mode() {
        let mut r = rig();
        let sid = r.open();
        let out = r.call(
            "session/set_mode",
            json!({"sessionId": sid, "modeId": "bypass"}),
        );
        assert_eq!(out[0]["error"]["code"], INVALID_PARAMS);
        assert!(r.sent().is_empty());
    }

    #[test]
    fn a_provider_failure_or_dead_harness_answers_with_an_error() {
        let mut r = rig();
        let sid = r.open();
        r.prompt(&sid, text("hi"));
        r.event(
            &sid,
            ChatEvent::Error {
                message: "boom".into(),
            },
        );
        assert_eq!(r.end(&sid)[0]["error"]["message"], "boom");
        r.prompt(&sid, text("hi"));
        r.bridge.harness_gone(&sid);
        assert_eq!(r.client.take()[0]["error"]["code"], INTERNAL_ERROR);
    }

    #[test]
    fn the_harness_is_never_headless_or_unrestricted() {
        let resolved = crate::runtime::Resolved {
            backend: "ollama".into(),
            model: "m".into(),
            endpoint: None,
            max_tokens: Some(1),
            max_context: Some(2),
        };
        let argv = harness_argv(Path::new("/w/p"), &resolved, Some(Path::new("/s.json")));
        assert_eq!(argv[0], "--chat");
        assert!(
            !argv
                .iter()
                .any(|a| a == "--headless" || a == "--unrestricted")
        );
    }
}
