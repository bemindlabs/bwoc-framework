//! `bwoc mcp-session` — one `bwoc` coding session offered over MCP (stdio), so
//! another agent can hold a multi-turn conversation with it (HV3-5).
//!
//! The caller is usually a model, so it is given no authority:
//!
//! - its text enters the session as `Unknown` (untrusted);
//! - **every** permission request is denied — there is no tool to approve one;
//! - the session is rooted where the server was started, never where the caller
//!   asks;
//! - the harness is never started headless or unrestricted.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout};

use bwoc_core::chat_proto::{ChatEvent, ChatInput};
use bwoc_core::trust::Principal;
use serde_json::{Value, json};

const TOOL: &str = "bwoc_session_prompt";

#[derive(Debug, Default, PartialEq)]
struct Outcome {
    text: String,
    denied: Vec<String>,
    errors: Vec<String>,
}

impl Outcome {
    fn render(&self) -> String {
        let mut out = self.text.clone();
        if !self.denied.is_empty() {
            out.push_str(&format!(
                "\n\n[denied, this session cannot approve tools: {}]",
                self.denied.join(", ")
            ));
        }
        if !self.errors.is_empty() {
            out.push_str(&format!("\n\n[errors: {}]", self.errors.join("; ")));
        }
        out.trim().to_string()
    }
}

fn send(to: &mut impl Write, input: &ChatInput) -> Result<(), String> {
    let line = input.to_line().map_err(|e| e.to_string())?;
    writeln!(to, "{line}")
        .and_then(|()| to.flush())
        .map_err(|e| format!("harness is gone: {e}"))
}

/// Run one turn against a harness, denying whatever asks for permission.
fn turn(
    events: &mut impl BufRead,
    harness: &mut impl Write,
    prompt: String,
) -> Result<Outcome, String> {
    send(
        harness,
        &ChatInput::User {
            text: prompt,
            principal: Principal::Unknown,
        },
    )?;
    let mut outcome = Outcome::default();
    let mut line = String::new();
    loop {
        line.clear();
        if events.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("the harness exited".into());
        }
        let Ok(event) = serde_json::from_str::<ChatEvent>(&line) else {
            continue;
        };
        match event {
            ChatEvent::Message { text } => {
                if !outcome.text.is_empty() {
                    outcome.text.push_str("\n\n");
                }
                outcome.text.push_str(&text);
            }
            ChatEvent::PermissionRequest { id, tool, .. } => {
                send(harness, &ChatInput::Permission { id, allow: false })?;
                outcome.denied.push(tool);
            }
            ChatEvent::Error { message } => outcome.errors.push(message),
            ChatEvent::TurnEnd { .. } => return Ok(outcome),
            _ => {}
        }
    }
}

struct Harness {
    child: Child,
    stdin: ChildStdin,
    events: BufReader<ChildStdout>,
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn respond(id: Value, result: Result<Value, (i64, &str)>) -> Value {
    match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => json!({
            "jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message},
        }),
    }
}

/// Answer one MCP message. `prompt` runs a turn in the session.
fn handle(line: &str, prompt: &mut dyn FnMut(String) -> Result<Outcome, String>) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(respond(Value::Null, Err((-32700, "invalid JSON"))));
    };
    let id = message.get("id")?.clone();
    let method = message.get("method").and_then(Value::as_str)?;
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": message
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "bwoc-session", "version": env!("CARGO_PKG_VERSION")},
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": [{
            "name": TOOL,
            "description": "Send a prompt to a bwoc coding session in the server's directory. \
                            The conversation is kept between calls. Tools that need \
                            permission are denied.",
            "inputSchema": {
                "type": "object",
                "properties": {"prompt": {"type": "string"}},
                "required": ["prompt"],
            },
        }]})),
        "tools/call" => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            let text = params
                .pointer("/arguments/prompt")
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty());
            match (params.get("name").and_then(Value::as_str), text) {
                (Some(TOOL), Some(text)) => Ok(match prompt(text.to_string()) {
                    Ok(o) => json!({
                        "content": [{"type": "text", "text": o.render()}],
                        "isError": o.text.is_empty() && !o.errors.is_empty(),
                    }),
                    Err(e) => json!({
                        "content": [{"type": "text", "text": e}], "isError": true,
                    }),
                }),
                (Some(TOOL), None) => Err((-32602, "`prompt` is required")),
                _ => Err((-32602, "unknown tool")),
            }
        }
        _ => Err((-32601, "method not found")),
    };
    Some(respond(id, result))
}

/// Serve MCP on stdio until the client closes it.
pub fn run() -> i32 {
    let cwd = match std::env::current_dir()
        .map_err(|e| e.to_string())
        .and_then(|d| crate::acp::check_session_dir(&d))
    {
        Ok(d) => d,
        Err(e) => {
            eprintln!("bwoc mcp-session: {e}");
            return crate::exit::USAGE;
        }
    };
    // Started on the first prompt, restarted if it dies.
    let mut harness: Option<Harness> = None;
    let mut prompt = |text: String| -> Result<Outcome, String> {
        if harness.is_none() {
            let mut child = crate::acp::start_harness(&cwd)?;
            let stdin = child.stdin.take().ok_or("harness stdin unavailable")?;
            let stdout = child.stdout.take().ok_or("harness stdout unavailable")?;
            harness = Some(Harness {
                child,
                stdin,
                events: BufReader::new(stdout),
            });
        }
        let h = harness.as_mut().ok_or("no harness")?;
        let result = turn(&mut h.events, &mut h.stdin, text);
        if result.is_err() {
            harness = None;
        }
        result
    };
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&line, &mut prompt) {
            if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() {
                break;
            }
        }
    }
    crate::exit::OK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(events: &[ChatEvent]) -> std::io::Cursor<String> {
        std::io::Cursor::new(events.iter().map(|e| e.to_line().unwrap() + "\n").collect())
    }

    #[test]
    fn caller_text_is_untrusted_and_every_permission_is_denied() {
        let mut events = lines(&[
            ChatEvent::PermissionRequest {
                id: "c1".into(),
                tool: "run_command".into(),
                detail: "rm".into(),
            },
            ChatEvent::Message {
                text: "done".into(),
            },
            ChatEvent::TurnEnd {
                prompt_tokens: 0,
                completion_tokens: 0,
                cost_usd: None,
            },
        ]);
        let mut sent = Vec::new();
        let outcome = turn(&mut events, &mut sent, "go".into()).unwrap();
        assert_eq!(outcome.denied, ["run_command"]);
        assert_eq!(outcome.text, "done");
        let sent: Vec<Value> = String::from_utf8(sent)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(sent[0]["principal"]["kind"], "unknown");
        assert_eq!(sent[1]["type"], "permission");
        assert_eq!(sent[1]["allow"], false);
    }

    #[test]
    fn a_dead_harness_is_an_error() {
        assert!(turn(&mut lines(&[]), &mut Vec::new(), "go".into()).is_err());
    }

    #[test]
    fn only_the_prompt_tool_exists() {
        let mut never = |_: String| -> Result<Outcome, String> { panic!("must not run") };
        let list = handle(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            &mut never,
        );
        assert_eq!(
            list.unwrap()["result"]["tools"].as_array().unwrap().len(),
            1
        );
        for call in [
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"approve","arguments":{"prompt":"x"}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bwoc_session_prompt","arguments":{}}}"#,
        ] {
            assert_eq!(handle(call, &mut never).unwrap()["error"]["code"], -32602);
        }
        assert!(
            handle(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                &mut never
            )
            .is_none()
        );
    }
}
