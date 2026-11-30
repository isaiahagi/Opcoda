//! Ollama's native API: https://github.com/ollama/ollama/blob/main/docs/api.md

use super::thinking::ThinkSplitter;
use super::*;
use crate::util;
use futures_util::StreamExt;
use serde_json::{json, Value};

pub async fn list_models(provider: &Provider) -> Result<Vec<ModelInfo>> {
    let response = provider
        .authorize(http().get(provider.url("/api/tags")))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| connection_error(provider, e))?;
    if !response.status().is_success() {
        return Err(error_from_response(response).await);
    }
    let body: Value = response.json().await?;
    let entries = body
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let infos = entries.into_iter().filter_map(|m| {
        let id = m.get("name").or_else(|| m.get("model"))?.as_str()?.to_string();
        let text = |p: &str| {
            m.pointer(p)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        Some(ModelInfo {
            id,
            size_bytes: m.get("size").and_then(Value::as_u64),
            family: text("/details/family"),
            parameters: text("/details/parameter_size"),
            quantization: text("/details/quantization_level"),
            ..ModelInfo::default()
        })
    });

    // /api/show tells us what each model can do.
    let detailed = futures_util::stream::iter(infos.map(|info| with_capabilities(provider, info)))
        .buffered(4)
        .collect::<Vec<_>>()
        .await;
    Ok(detailed.into_iter().flatten().collect())
}

/// `None` hides models that cannot chat, such as embedding models.
async fn with_capabilities(provider: &Provider, mut info: ModelInfo) -> Option<ModelInfo> {
    let request = provider
        .authorize(http().post(provider.url("/api/show")))
        .timeout(Duration::from_secs(8))
        .json(&json!({ "model": info.id }));
    let Ok(response) = request.send().await else {
        return Some(info);
    };
    let Ok(body) = response.json::<Value>().await else {
        return Some(info);
    };
    if let Some(caps) = body.get("capabilities").and_then(Value::as_array) {
        let has = |name: &str| caps.iter().any(|c| c.as_str() == Some(name));
        if !has("completion") {
            return None;
        }
        info.supports_tools = Some(has("tools"));
        info.vision = has("vision");
    }
    if let Some(model_info) = body.get("model_info").and_then(Value::as_object) {
        info.context_length = model_info
            .iter()
            .find(|(k, _)| k.ends_with(".context_length"))
            .and_then(|(_, v)| v.as_u64());
    }
    Some(info)
}

fn wire_message(m: &WireMessage) -> Value {
    let mut v = json!({ "role": m.role.as_str(), "content": m.content });
    if !m.tool_calls.is_empty() {
        v["tool_calls"] = m
            .tool_calls
            .iter()
            .map(|c| {
                // Ollama expects an object here.
                let arguments = if c.arguments.is_object() {
                    c.arguments.clone()
                } else {
                    json!({})
                };
                json!({ "function": { "name": c.name, "arguments": arguments } })
            })
            .collect();
    }
    if let Some(name) = &m.tool_name {
        v["tool_name"] = json!(name);
    }
    v
}

/// Apply one line of the stream. Returns true on the final line.
pub(crate) fn apply_chunk(
    chunk: &Value,
    out: &mut ChatOutput,
    splitter: &mut ThinkSplitter,
    on_delta: &mut (dyn FnMut(Delta) + Send),
) -> Result<bool> {
    if let Some(error) = chunk.get("error") {
        return Err(anyhow!(
            "Ollama: {}",
            error.as_str().map(str::to_string).unwrap_or_else(|| error.to_string())
        ));
    }
    if let Some(thinking) = chunk.pointer("/message/thinking").and_then(Value::as_str) {
        if !thinking.is_empty() {
            out.thinking.push_str(thinking);
            on_delta(Delta::Thinking(thinking.to_string()));
        }
    }
    if let Some(content) = chunk.pointer("/message/content").and_then(Value::as_str) {
        for delta in splitter.push(content) {
            record(out, delta, on_delta);
        }
    }
    if let Some(calls) = chunk.pointer("/message/tool_calls").and_then(Value::as_array) {
        for call in calls {
            let Some(name) = call.pointer("/function/name").and_then(Value::as_str) else {
                continue;
            };
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("call-{}", util::new_id()));
            let arguments = parse_arguments(call.pointer("/function/arguments").unwrap_or(&Value::Null));
            out.tool_calls.push(ToolCall {
                id,
                name: name.to_string(),
                arguments,
            });
        }
    }
    let done = chunk.get("done").and_then(Value::as_bool).unwrap_or(false);
    if done {
        let prompt = chunk.get("prompt_eval_count").and_then(Value::as_u64);
        let output = chunk.get("eval_count").and_then(Value::as_u64);
        let nanos = chunk.get("eval_duration").and_then(Value::as_u64);
        out.stats.prompt_tokens = prompt;
        out.stats.output_tokens = output;
        out.stats.tokens_per_second = match (output, nanos) {
            (Some(n), Some(d)) if d > 0 => Some(n as f64 / (d as f64 / 1e9)),
            _ => None,
        };
        out.truncated = chunk.get("done_reason").and_then(Value::as_str) == Some("length");
    }
    Ok(done)
}

pub(crate) fn record(out: &mut ChatOutput, delta: Delta, on_delta: &mut (dyn FnMut(Delta) + Send)) {
    match &delta {
        Delta::Content(t) => out.content.push_str(t),
        Delta::Thinking(t) => out.thinking.push_str(t),
    }
    on_delta(delta);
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
        "options": { "temperature": request.temperature, "num_ctx": request.context_length },
    });
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(ToolSpec::to_function).collect();
    }
    let send = provider
        .authorize(http().post(provider.url("/api/chat")))
        .json(&body)
        .send();
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(ChatError::Cancelled),
        r = send => r.map_err(|e| connection_error(provider, e))?,
    };
    if !response.status().is_success() {
        let error = error_from_response(response).await;
        if !request.tools.is_empty() && error.to_string().contains("does not support tools") {
            return Err(ChatError::ToolsUnsupported);
        }
        return Err(error.into());
    }

    let mut stream = response.bytes_stream();
    let mut lines = LineBuffer::default();
    let mut splitter = ThinkSplitter::default();
    let mut finished = false;
    while !finished {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ChatError::Cancelled),
            n = stream.next() => n,
        };
        let Some(bytes) = next else { break };
        let bytes = bytes.map_err(|e| anyhow!("The reply from {} was interrupted: {e}", provider.config.name))?;
        for line in lines.push(&bytes) {
            if line.trim().is_empty() {
                continue;
            }
            let chunk: Value = serde_json::from_str(&line).map_err(|e| anyhow!("Unreadable reply from Ollama: {e}"))?;
            finished |= apply_chunk(&chunk, out, &mut splitter, on_delta)?;
        }
    }
    if !finished {
        if let Some(chunk) = lines.finish().and_then(|l| serde_json::from_str::<Value>(&l).ok()) {
            finished = apply_chunk(&chunk, out, &mut splitter, on_delta)?;
        }
    }
    for delta in splitter.finish() {
        record(out, delta, on_delta);
    }
    if !finished {
        return Err(anyhow!("Ollama closed the connection before the reply finished").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stream_chunks() {
        let mut out = ChatOutput::default();
        let mut splitter = ThinkSplitter::default();
        let mut seen = Vec::new();
        let mut sink = |d: Delta| seen.push(d);
        let chunks = [
            json!({"message":{"thinking":"hmm","content":""},"done":false}),
            json!({"message":{"content":"Hi"},"done":false}),
            json!({"message":{"content":"","tool_calls":[{"function":{"name":"read_file","arguments":{"path":"a"}}}]},"done":false}),
            json!({"done":true,"eval_count":10,"eval_duration":2_000_000_000u64}),
        ];
        let mut done = false;
        for c in &chunks {
            done = apply_chunk(c, &mut out, &mut splitter, &mut sink).unwrap();
        }
        assert!(done);
        assert_eq!(out.content, "Hi");
        assert_eq!(out.thinking, "hmm");
        assert_eq!(out.tool_calls[0].name, "read_file");
        assert_eq!(out.stats.tokens_per_second, Some(5.0));
    }

    #[test]
    fn surfaces_errors() {
        let mut out = ChatOutput::default();
        let r = apply_chunk(
            &json!({"error":"boom"}),
            &mut out,
            &mut ThinkSplitter::default(),
            &mut |_| {},
        );
        assert!(r.unwrap_err().to_string().contains("boom"));
    }
}
