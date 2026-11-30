//! Turns saved chat history into the messages sent to the model, trimmed to fit.

use crate::conversations::{Message, Role};
use crate::providers::{ToolSpec, WireMessage, WireRole};
use crate::util;

/// A deliberately cautious estimate: real tokenizers vary by model.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count() * 10 / 35 + 4
}

fn message_tokens(m: &Message) -> usize {
    let calls: usize = m
        .tool_calls
        .iter()
        .map(|c| estimate_tokens(&c.arguments.to_string()) + 8)
        .sum();
    estimate_tokens(&m.content) + calls
}

/// Room for history after the system prompt, the tool list and the reply.
pub fn history_budget(context_length: u32, system: &str, tools: &[ToolSpec]) -> usize {
    let total = context_length as usize;
    let reply = (total / 5).clamp(512, 4096);
    let tools: usize = tools
        .iter()
        .map(|t| estimate_tokens(&t.to_function().to_string()))
        .sum();
    total.saturating_sub(reply + tools + estimate_tokens(system)).max(512)
}

fn shorten_results(messages: &mut [Message], range: std::ops::Range<usize>, max_chars: usize) {
    for m in &mut messages[range] {
        if m.role == Role::Tool {
            m.content = util::truncate_middle(&m.content, max_chars);
        }
    }
}

/// Fit history into the budget: shrink old tool output, then drop the oldest exchanges.
/// The latest request is always kept. Returns the messages and whether any were dropped.
pub fn trim(history: &[Message], budget: usize) -> (Vec<Message>, bool) {
    let mut messages = history.to_vec();
    let total = |m: &[Message]| m.iter().map(message_tokens).sum::<usize>();
    if total(&messages) <= budget {
        return (messages, false);
    }
    let latest = messages.iter().rposition(|m| m.role == Role::User).unwrap_or(0);
    shorten_results(&mut messages, 0..latest, 600);

    let mut dropped = false;
    while total(&messages) > budget {
        let latest = messages.iter().rposition(|m| m.role == Role::User).unwrap_or(0);
        if latest == 0 {
            break;
        }
        // Remove the oldest exchange: everything up to the next user message.
        let next = messages
            .iter()
            .skip(1)
            .position(|m| m.role == Role::User)
            .map(|p| p + 1)
            .unwrap_or(latest);
        messages.drain(..next);
        dropped = true;
    }
    if total(&messages) > budget {
        let keep_full = messages.len().saturating_sub(2);
        shorten_results(&mut messages, 0..keep_full, 800);
    }
    // Last resort: even the newest output has to shrink.
    for limit in [8000, 3000, 1200] {
        if total(&messages) <= budget {
            break;
        }
        let len = messages.len();
        shorten_results(&mut messages, 0..len, limit);
    }
    (messages, dropped)
}

/// Build the wire messages. Every tool call gets exactly one result, which servers require.
pub fn to_wire(system: String, history: &[Message], text_mode: bool) -> Vec<WireMessage> {
    let mut wire = vec![WireMessage::text(WireRole::System, system)];
    let mut index = 0;
    while index < history.len() {
        let m = &history[index];
        index += 1;
        match m.role {
            Role::User => wire.push(WireMessage::text(WireRole::User, m.content.clone())),
            // Results without a call (their call was trimmed away) are skipped.
            Role::Tool => {}
            Role::Assistant => {
                if m.content.is_empty() && m.tool_calls.is_empty() {
                    continue;
                }
                let mut results = Vec::new();
                while index < history.len() && history[index].role == Role::Tool {
                    results.push(&history[index]);
                    index += 1;
                }
                let answer = |id: &str| {
                    results
                        .iter()
                        .find(|r| r.tool_call_id.as_deref() == Some(id))
                        .map(|r| r.content.clone())
                        .unwrap_or_else(|| "This action was interrupted and did not run.".to_string())
                };
                if text_mode {
                    let mut content = m.content.clone();
                    for call in &m.tool_calls {
                        let body = serde_json::json!({ "name": call.name, "arguments": call.arguments });
                        content.push_str(&format!("\n<tool_call>\n{body}\n</tool_call>"));
                    }
                    wire.push(WireMessage::text(WireRole::Assistant, content.trim().to_string()));
                    if !m.tool_calls.is_empty() {
                        let replies: Vec<String> = m
                            .tool_calls
                            .iter()
                            .map(|c| {
                                format!(
                                    "<tool_response name=\"{}\">\n{}\n</tool_response>",
                                    c.name,
                                    answer(&c.id)
                                )
                            })
                            .collect();
                        wire.push(WireMessage::text(WireRole::User, replies.join("\n")));
                    }
                } else {
                    let mut reply = WireMessage::text(WireRole::Assistant, m.content.clone());
                    reply.tool_calls = m.tool_calls.clone();
                    wire.push(reply);
                    for call in &m.tool_calls {
                        let mut result = WireMessage::text(WireRole::Tool, answer(&call.id));
                        result.tool_call_id = Some(call.id.clone());
                        result.tool_name = Some(call.name.clone());
                        wire.push(result);
                    }
                }
            }
        }
    }
    wire
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversations::Status;
    use crate::providers::ToolCall;

    fn call(id: &str) -> ToolCall {
        ToolCall {
            id: id.into(),
            name: "read_file".into(),
            arguments: serde_json::json!({"path":"a"}),
        }
    }

    fn exchange(n: usize, size: usize) -> Vec<Message> {
        let c = call(&format!("c{n}"));
        let mut a = Message::new(Role::Assistant, "");
        a.tool_calls = vec![c.clone()];
        vec![
            Message::new(Role::User, format!("question {n}")),
            a,
            Message::tool_result(&c, Status::Ok, "x".repeat(size)),
            Message::new(Role::Assistant, format!("answer {n}")),
        ]
    }

    #[test]
    fn fills_in_missing_results_and_drops_orphans() {
        let mut a = Message::new(Role::Assistant, "");
        a.tool_calls = vec![call("1"), call("2")];
        let history = vec![
            Message::tool_result(&call("gone"), Status::Ok, "orphan"),
            Message::new(Role::User, "hi"),
            a,
            Message::tool_result(&call("1"), Status::Ok, "one"),
        ];
        let wire = to_wire("sys".into(), &history, false);
        let roles: Vec<&str> = wire.iter().map(|w| w.role.as_str()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool", "tool"]);
        assert!(wire[4].content.contains("interrupted"));
    }

    #[test]
    fn text_mode_uses_plain_messages() {
        let wire = to_wire("sys".into(), &exchange(1, 3), true);
        assert!(wire.iter().all(|w| w.tool_calls.is_empty() && w.role != WireRole::Tool));
        assert!(wire[2].content.contains("<tool_call>"));
        assert!(wire[3].content.contains("<tool_response"));
    }

    #[test]
    fn trims_oldest_first_and_keeps_the_latest() {
        let history: Vec<Message> = (0..6).flat_map(|n| exchange(n, 4000)).collect();
        let (kept, dropped) = trim(&history, 1800);
        assert!(dropped);
        assert!(kept.iter().any(|m| m.content == "question 5"));
        assert!(!kept.iter().any(|m| m.content == "question 0"));
        assert_eq!(kept[0].role, Role::User);
        assert!(kept.iter().map(message_tokens).sum::<usize>() <= 1800);
        let (all, dropped) = trim(&history, 1_000_000);
        assert!(!dropped && all.len() == history.len());
    }
}
