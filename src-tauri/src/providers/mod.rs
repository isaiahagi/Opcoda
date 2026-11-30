//! One chat interface over Ollama and OpenAI compatible servers (LM Studio, Unsloth, others).

pub mod ollama;
pub mod openai;
pub mod thinking;

use crate::settings::{ProviderConfig, ProviderKind};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: Value,
}

impl ToolSpec {
    pub fn to_function(&self) -> Value {
        serde_json::json!({
            "type": "function",
            "function": { "name": self.name, "description": self.description, "parameters": self.parameters }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireRole {
    System,
    User,
    Assistant,
    Tool,
}

impl WireRole {
    pub fn as_str(self) -> &'static str {
        match self {
            WireRole::System => "system",
            WireRole::User => "user",
            WireRole::Assistant => "assistant",
            WireRole::Tool => "tool",
        }
    }
}

/// A message in the form sent to a model.
#[derive(Debug, Clone)]
pub struct WireMessage {
    pub role: WireRole,
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
}

impl WireMessage {
    pub fn text(role: WireRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
        }
    }
}

pub struct ChatRequest<'a> {
    pub model: &'a str,
    pub messages: &'a [WireMessage],
    pub tools: &'a [ToolSpec],
    pub temperature: f32,
    pub context_length: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub prompt_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub tokens_per_second: Option<f64>,
    pub duration_ms: u64,
}

/// Filled in as the reply streams, so a cancelled reply keeps what already arrived.
#[derive(Debug, Default)]
pub struct ChatOutput {
    pub content: String,
    pub thinking: String,
    pub tool_calls: Vec<ToolCall>,
    pub stats: Stats,
    /// True when the server stopped because it ran out of output room.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Delta {
    Content(String),
    Thinking(String),
}

#[derive(Debug)]
pub enum ChatError {
    /// The model has no native tool calling; the caller can fall back to a text protocol.
    ToolsUnsupported,
    Cancelled,
    Other(anyhow::Error),
}

impl From<anyhow::Error> for ChatError {
    fn from(e: anyhow::Error) -> Self {
        ChatError::Other(e)
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub size_bytes: Option<u64>,
    pub family: Option<String>,
    pub parameters: Option<String>,
    pub quantization: Option<String>,
    pub context_length: Option<u64>,
    pub supports_tools: Option<bool>,
    pub vision: bool,
    pub loaded: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Provider {
    pub config: ProviderConfig,
    pub api_key: Option<String>,
}

/// Client for model servers. Local servers must never be routed through a system proxy.
pub fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_default()
    })
}

impl Provider {
    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.base_url.trim_end_matches('/'), path)
    }

    pub fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        match self.config.kind {
            ProviderKind::Ollama => ollama::list_models(self).await,
            _ => openai::list_models(self).await,
        }
    }

    pub async fn chat(
        &self,
        request: ChatRequest<'_>,
        out: &mut ChatOutput,
        on_delta: &mut (dyn FnMut(Delta) + Send),
        cancel: &CancellationToken,
    ) -> Result<(), ChatError> {
        let started = std::time::Instant::now();
        let result = match self.config.kind {
            ProviderKind::Ollama => ollama::chat(self, request, out, on_delta, cancel).await,
            _ => openai::chat(self, request, out, on_delta, cancel).await,
        };
        out.stats.duration_ms = started.elapsed().as_millis() as u64;
        result
    }
}

/// Turn a failed HTTP response into a readable message.
pub async fn error_from_response(response: reqwest::Response) -> anyhow::Error {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.get("error"))
                .or_else(|| v.get("detail"))
                .or_else(|| v.get("message"))
                .map(|e| e.as_str().map(str::to_string).unwrap_or_else(|| e.to_string()))
        })
        .unwrap_or_else(|| crate::util::truncate_end(body.trim(), 400));
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return anyhow!(
            "The server refused the request ({status}). Check the API key in Models → Connections. {detail}"
        );
    }
    anyhow!("The server returned {status}. {detail}")
}

pub fn connection_error(provider: &Provider, error: reqwest::Error) -> anyhow::Error {
    if error.is_connect() {
        anyhow!(
            "Could not reach {} at {}. Is it running?",
            provider.config.name,
            provider.config.base_url
        )
    } else {
        anyhow!("{} request failed: {error}", provider.config.name)
    }
}

/// Split a byte stream into complete lines without breaking multi-byte characters.
#[derive(Default)]
pub struct LineBuffer {
    buf: Vec<u8>,
}

impl LineBuffer {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(pos) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            lines.push(
                String::from_utf8_lossy(&line[..line.len() - 1])
                    .trim_end_matches('\r')
                    .to_string(),
            );
        }
        lines
    }

    /// Whatever is left when the stream ends.
    pub fn finish(&mut self) -> Option<String> {
        if self.buf.is_empty() {
            return None;
        }
        let rest = String::from_utf8_lossy(&self.buf).trim().to_string();
        self.buf.clear();
        (!rest.is_empty()).then_some(rest)
    }
}

/// Models sometimes send arguments as a JSON string instead of an object.
pub fn parse_arguments(raw: &Value) -> Value {
    match raw {
        Value::String(s) if s.trim().is_empty() => serde_json::json!({}),
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.clone())),
        Value::Null => serde_json::json!({}),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_across_chunks() {
        let mut b = LineBuffer::default();
        let text = "héllo\r\nwor".as_bytes();
        let (a, c) = text.split_at(2); // cuts the é in half
        assert!(b.push(a).is_empty());
        assert_eq!(b.push(c), vec!["héllo".to_string()]);
        assert_eq!(b.push(b"ld\n"), vec!["world".to_string()]);
        assert_eq!(b.finish(), None);
    }

    #[test]
    fn parses_string_arguments() {
        assert_eq!(parse_arguments(&Value::String("{\"a\":1}".into()))["a"], 1);
        assert_eq!(parse_arguments(&Value::Null), serde_json::json!({}));
    }
}
