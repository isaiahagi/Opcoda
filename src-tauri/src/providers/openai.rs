//! OpenAI compatible servers: LM Studio, Unsloth Studio, llama.cpp, vLLM, Jan and others.

use super::ollama::record;
use super::thinking::ThinkSplitter;
use super::*;
use crate::util;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub async fn list_models(provider: &Provider) -> Result<Vec<ModelInfo>> {
    let response = provider
        .authorize(http().get(provider.url("/v1/models")))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| connection_error(provider, e))?;
    if !response.status().is_success() {
        return Err(error_from_response(response).await);
    }
    let body: Value = response.json().await?;
    let data = body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut models: Vec<ModelInfo> = data
        .iter()
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?.to_string();
            Some(ModelInfo {
                id,
                loaded: m.get("loaded").and_then(Value::as_bool),
                ..ModelInfo::default()
            })
        })
        .filter(|m| !m.id.to_ascii_lowercase().contains("embed"))
        .collect();
    if provider.config.kind == ProviderKind::LmStudio {
        add_lmstudio_details(provider, &mut models).await;
    }
    Ok(models)
}

/// LM Studio's own listing adds type, size of context and load state. Optional.
async fn add_lmstudio_details(provider: &Provider, models: &mut Vec<ModelInfo>) {
    let request = provider
        .authorize(http().get(provider.url("/api/v0/models")))
        .timeout(Duration::from_secs(5));
    let Ok(response) = request.send().await else { return };
    let Ok(body) = response.json::<Value>().await else {
        return;
    };
    let Some(data) = body.get("data").and_then(Value::as_array) else {
        return;
    };
    for entry in data {
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        let kind = entry.get("type").and_then(Value::as_str).unwrap_or("llm");
        if kind == "embeddings" {
            models.retain(|m| m.id != id);
            continue;
        }
        if let Some(model) = models.iter_mut().find(|m| m.id == id) {
            let text = |k: &str| entry.get(k).and_then(Value::as_str).map(str::to_string);
            model.family = text("arch");
            model.quantization = text("quantization");
            model.context_length = entry.get("max_context_length").and_then(Value::as_u64);
            model.loaded = entry.get("state").and_then(Value::as_str).map(|s| s == "loaded");
            model.vision = kind == "vlm";
            model.supports_tools = entry
                .get("capabilities")
                .and_then(Value::as_array)
                .map(|c| c.iter().any(|v| v.as_str() == Some("tool_use")));
        }
    }
}

fn wire_message(m: &WireMessage) -> Value {
    let mut v = json!({ "role": m.role.as_str(), "content": m.content });
    if !m.tool_calls.is_empty() {
        v["tool_calls"] = m
            .tool_calls
            .iter()
            .map(|c| {
                let arguments = match &c.arguments {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": arguments } })
            })
            .collect();
    }
    if let Some(id) = &m.tool_call_id {
        v["tool_call_id"] = json!(id);
    }
    v
}

/// A tool call that arrives in pieces.
#[derive(Default)]
pub(crate) struct PartialCall {
    id: String,
    name: String,
    arguments: String,
}

pub(crate) struct StreamState {
    splitter: ThinkSplitter,
    calls: BTreeMap<u64, PartialCall>,
    saw_finish: bool,
}

impl StreamState {
    pub(crate) fn new() -> Self {
        Self {
            splitter: ThinkSplitter::default(),
            calls: BTreeMap::new(),
            saw_finish: false,
        }
    }

    /// Apply one server-sent event line. Returns true at `[DONE]`.
    pub(crate) fn apply_line(
        &mut self,
        line: &str,
        out: &mut ChatOutput,
        on_delta: &mut (dyn FnMut(Delta) + Send),
    ) -> Result<bool> {
        let Some(data) = line.strip_prefix("data:") else {
            // Some servers report failures as a bare JSON line.
            if line.starts_with("{\"error\"") {
                return Err(anyhow!("The server reported an error: {line}"));
            }
            return Ok(false);
        };
        let data = data.trim();
        if data == "[DONE]" {
            return Ok(true);
        }
        if data.is_empty() {
            return Ok(false);
        }
        let chunk: Value = serde_json::from_str(data).map_err(|e| anyhow!("Unreadable reply from the server: {e}"))?;
        if let Some(error) = chunk.get("error").filter(|e| !e.is_null()) {
            let message = error.get("message").and_then(Value::as_str).map(str::to_string);
            return Err(anyhow!(
                "The server reported an error: {}",
                message.unwrap_or_else(|| error.to_string())
            ));
        }
        if let Some(usage) = chunk.get("usage").filter(|u| u.is_object()) {
            out.stats.prompt_tokens = usage.get("prompt_tokens").and_then(Value::as_u64);
            out.stats.output_tokens = usage.get("completion_tokens").and_then(Value::as_u64);
        }
        if let Some(tps) = chunk.pointer("/timings/predicted_per_second").and_then(Value::as_f64) {
            out.stats.tokens_per_second = Some(tps);
        }
        let Some(choice) = chunk.pointer("/choices/0") else {
            return Ok(false);
        };
        if let Some(delta) = choice.get("delta") {
            for key in ["reasoning_content", "reasoning"] {
                if let Some(t) = delta.get(key).and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    record(out, Delta::Thinking(t.to_string()), on_delta);
                    break;
                }
            }
            if let Some(content) = delta.get("content").and_then(Value::as_str) {
                for d in self.splitter.push(content) {
                    record(out, d, on_delta);
                }
            }
            if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for (position, call) in calls.iter().enumerate() {
                    let index = call.get("index").and_then(Value::as_u64).unwrap_or(position as u64);
                    let entry = self.calls.entry(index).or_default();
                    if let Some(id) = call.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            entry.id = id.to_string();
                        }
                    }
                    if let Some(name) = call.pointer("/function/name").and_then(Value::as_str) {
                        // Some servers repeat the name in every piece.
                        if entry.name != name {
                            entry.name.push_str(name);
                        }
                    }
                    match call.pointer("/function/arguments") {
                        Some(Value::String(s)) => entry.arguments.push_str(s),
                        Some(Value::Null) | None => {}
                        Some(object) => entry.arguments = object.to_string(),
                    }
                }
            }
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.saw_finish = true;
            out.truncated = reason == "length";
        }
        Ok(false)
    }

    pub(crate) fn finish(mut self, out: &mut ChatOutput, on_delta: &mut (dyn FnMut(Delta) + Send)) -> bool {
        for d in self.splitter.finish() {
            record(out, d, on_delta);
        }
        for call in self.calls.into_values() {
            if call.name.is_empty() {
                continue;
            }
            let id = if call.id.is_empty() {
                format!("call-{}", util::new_id())
            } else {
                call.id
            };
            let arguments = parse_arguments(&Value::String(call.arguments));
            out.tool_calls.push(ToolCall {
                id,
                name: call.name,
                arguments,
            });
        }
        self.saw_finish
    }
}

pub async fn chat(
    provider: &Provider,
    request: ChatRequest<'_>,
    out: &mut ChatOutput,
    on_delta: &mut (dyn FnMut(Delta) + Send),
    cancel: &CancellationToken,
) -> Result<(), ChatError> {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages.iter().map(wire_message).collect::<Vec<_>>(),
        "stream": true,
        "temperature": request.temperature,
        "stream_options": { "include_usage": true },
    });
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(ToolSpec::to_function).collect();
    }
    if provider.config.kind == ProviderKind::Unsloth {
        // Keep Unsloth's own server-side tools off: every action must go through Opcoda's approvals.
        body["enable_tools"] = json!(false);
    }
    let send = provider
        .authorize(http().post(provider.url("/v1/chat/completions")))
        .json(&body)
        .send();
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(ChatError::Cancelled),
        r = send => r.map_err(|e| connection_error(provider, e))?,
    };
    if !response.status().is_success() {
        let status = response.status();
        let error = error_from_response(response).await;
        let text = error.to_string().to_ascii_lowercase();
        let about_tools = text.contains("tool") || text.contains("function") || text.contains("jinja");
        if !request.tools.is_empty() && status.as_u16() != 401 && about_tools {
            return Err(ChatError::ToolsUnsupported);
        }
        return Err(error.into());
    }

    let mut stream = response.bytes_stream();
    let mut lines = LineBuffer::default();
    let mut state = StreamState::new();
    let mut done = false;
    while !done {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ChatError::Cancelled),
            n = stream.next() => n,
        };
        let Some(bytes) = next else { break };
        let bytes = bytes.map_err(|e| anyhow!("The reply from {} was interrupted: {e}", provider.config.name))?;
        for line in lines.push(&bytes) {
            if state.apply_line(&line, out, on_delta)? {
                done = true;
                break;
            }
        }
    }
    if !done {
        if let Some(line) = lines.finish() {
            done = state.apply_line(&line, out, on_delta)?;
        }
    }
    let saw_finish = state.finish(out, on_delta);
    if !done && !saw_finish {
        return Err(anyhow!(
            "{} closed the connection before the reply finished",
            provider.config.name
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assembles_streamed_tool_calls() {
        let mut state = StreamState::new();
        let mut out = ChatOutput::default();
        let mut sink = |_: Delta| {};
        let lines = [
            r#"data: {"choices":[{"delta":{"content":"On it."}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"write_file","arguments":"{\"path\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a.txt\"}"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            r#"data: {"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":7}}"#,
        ];
        for line in lines {
            assert!(!state.apply_line(line, &mut out, &mut sink).unwrap());
        }
        assert!(state.apply_line("data: [DONE]", &mut out, &mut sink).unwrap());
        assert!(state.finish(&mut out, &mut sink));
        assert_eq!(out.content, "On it.");
        assert_eq!(
            out.tool_calls,
            vec![ToolCall {
                id: "c1".into(),
                name: "write_file".into(),
                arguments: json!({"path":"a.txt"})
            }]
        );
        assert_eq!(out.stats.output_tokens, Some(7));
    }

    #[test]
    fn reads_reasoning_field() {
        let mut state = StreamState::new();
        let mut out = ChatOutput::default();
        state
            .apply_line(
                r#"data: {"choices":[{"delta":{"reasoning_content":"why"}}]}"#,
                &mut out,
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(out.thinking, "why");
    }
}
