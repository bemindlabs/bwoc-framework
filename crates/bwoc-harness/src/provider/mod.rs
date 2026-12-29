//! Model provider clients behind the injectable [`ProviderClient`] trait.
//!
//! - [`client`] — OpenAI-compatible HTTP (`POST /v1/chat/completions` with
//!   `tools` + `tool_calls`, `stream=false`/`true`). Backs `ollama` and
//!   `openai-compatible` agents.
//! - [`anthropic`] — Anthropic Messages API (`POST /v1/messages`), translated
//!   into the same OpenAI-shaped [`types`] so the chat/agent loops are unchanged.
//!   Backs `claude` agents.
//! - [`cli`] — local subscription-authenticated vendor CLI (`claude -p`, …),
//!   one subprocess per turn, **no API key**. Chat-only (the CLI runs its own
//!   tools internally). Backs `cli` agents (#277).
//!
//! The trait makes the HTTP transport injectable so unit tests do NOT require a
//! live endpoint.  Any test that hits a real endpoint must be `#[ignore]`d.

pub mod anthropic;
pub mod cli;
pub mod client;
pub mod types;

/// Joins network chunks into whole lines. A chunk can end anywhere, inside a
/// line or inside a UTF-8 character, so nothing is decoded before its newline
/// has arrived.
#[derive(Default)]
struct LineBuffer(Vec<u8>);

impl LineBuffer {
    /// Add a chunk; returns the lines it completed.
    fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.0.extend_from_slice(chunk);
        let Some(end) = self.0.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        let rest = self.0.split_off(end + 1);
        Self::lines(&std::mem::replace(&mut self.0, rest))
    }

    /// The stream ended: whatever came after the last newline.
    fn finish(&mut self) -> Vec<String> {
        Self::lines(&std::mem::take(&mut self.0))
    }

    fn lines(bytes: &[u8]) -> Vec<String> {
        let text = String::from_utf8_lossy(bytes);
        text.lines().map(str::to_string).collect()
    }
}

/// Cross-implementation conformance tests (hermetic; test-only).
#[cfg(test)]
mod conformance;

pub use anthropic::AnthropicClient;
pub use cli::CliClient;
pub use client::{OllamaClient, ProviderClient};
pub use types::{
    ChatCompletion, ChatMessage, Choice, Delta, FinishReason, Function, FunctionCall, Role,
    StreamChunk, StreamDelta, Tool, ToolCall, ToolCallResult, Usage,
};
