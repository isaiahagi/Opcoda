//! Many small models write tool calls as text instead of using the tool calling API.
//! This recognizes the common forms, while staying strict enough that quoted text from a
//! file or web page is not mistaken for a call.

use crate::providers::{parse_arguments, ToolCall};
use crate::util;
use serde_json::Value;

const OPEN: &str = "<tool_call>";
const CLOSE: &str = "</tool_call>";

fn as_call(value: &Value, known: &[&str]) -> Option<ToolCall> {
    let value = value.get("function").filter(|f| f.is_object()).unwrap_or(value);
    let name = value.get("name").or_else(|| value.get("tool"))?.as_str()?;
    if !known.contains(&name) {
        return None;
    }
    let raw = value
        .get("arguments")
        .or_else(|| value.get("parameters"))
        .or_else(|| value.get("args"))?;
    let arguments = parse_arguments(raw);
    arguments.is_object().then(|| ToolCall {
        id: format!("call-{}", util::new_id()),
        name: name.to_string(),
        arguments,
    })
}

fn strip_fence(text: &str) -> &str {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else { return t };
    let Some(rest) = rest.strip_suffix("```") else { return t };
    // Skip the language tag on the first line.
    rest.split_once('\n').map(|(_, body)| body).unwrap_or(rest).trim()
}

/// Every JSON value in `text` must be a call, otherwise none of them are.
fn calls_in(text: &str, known: &[&str]) -> Option<Vec<ToolCall>> {
    let body = strip_fence(text);
    if !body.starts_with(['{', '[']) {
        return None;
    }
    let mut calls = Vec::new();
    for value in serde_json::Deserializer::from_str(body).into_iter::<Value>() {
        match value.ok()? {
            Value::Array(items) => {
                for item in items {
                    calls.push(as_call(&item, known)?);
                }
            }
            other => calls.push(as_call(&other, known)?),
        }
    }
    (!calls.is_empty()).then_some(calls)
}

/// Tagged blocks that make up the end of the reply: nothing but blank space may follow or
/// separate them. Returns the text before the first block.
fn trailing_blocks<'a>(content: &'a str, known: &[&str]) -> Option<(&'a str, Vec<ToolCall>)> {
    let start = content.find(OPEN)?;
    let before = &content[..start];
    // Inside an unclosed code block it is an example, not a request.
    if before.matches("```").count() % 2 == 1 {
        return None;
    }
    let mut calls = Vec::new();
    let mut rest = &content[start..];
    while !rest.is_empty() {
        let after = rest.strip_prefix(OPEN)?;
        let (body, next) = match after.find(CLOSE) {
            Some(end) => (&after[..end], &after[end + CLOSE.len()..]),
            None => (after, ""),
        };
        calls.extend(calls_in(body, known)?);
        rest = next.trim_start();
    }
    Some((before, calls))
}

/// Returns the reply without the call markup, plus the calls found. With `strict`, the reply
/// must consist of nothing but calls.
pub fn extract(content: &str, known: &[&str], strict: bool) -> (String, Vec<ToolCall>) {
    if let Some((before, calls)) = trailing_blocks(content, known) {
        if !strict || before.trim().is_empty() {
            return (before.trim().to_string(), calls);
        }
    }
    // Bare JSON only counts when it is the entire reply, so examples in prose never run.
    match calls_in(content, known) {
        Some(found) => (String::new(), found),
        None => (content.to_string(), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: &[&str] = &["read_file", "list_directory"];
    const TAGGED: &str = "<tool_call>\n{\"name\":\"read_file\",\"arguments\":{\"path\":\"a\"}}\n</tool_call>";

    #[test]
    fn finds_tagged_calls_at_the_end() {
        let (text, calls) = extract(&format!("Let me look.\n{TAGGED}"), KNOWN, false);
        assert_eq!(text, "Let me look.");
        assert_eq!(calls[0].arguments["path"], "a");
        let (_, two) = extract(&format!("{TAGGED}\n{TAGGED}"), KNOWN, true);
        assert_eq!(two.len(), 2);
    }

    #[test]
    fn quoted_calls_never_run() {
        let followed = format!("The file says:\n{TAGGED}\nI would not run that.");
        assert!(extract(&followed, KNOWN, false).1.is_empty());
        let fenced = format!("The file contains:\n```\n{TAGGED}");
        assert!(extract(&fenced, KNOWN, false).1.is_empty());
        // A model with real tool calling is only believed when the call is the whole reply.
        let quoted = format!("The page says:\n{TAGGED}");
        assert!(extract(&quoted, KNOWN, true).1.is_empty());
        assert_eq!(extract(TAGGED, KNOWN, true).1.len(), 1);
    }

    #[test]
    fn finds_whole_reply_json() {
        let (text, calls) = extract(
            "```json\n{\"name\":\"list_directory\",\"parameters\":{}}\n```",
            KNOWN,
            true,
        );
        assert!(text.is_empty());
        assert_eq!(calls[0].name, "list_directory");
        let (_, two) = extract("{\"name\":\"list_directory\",\"arguments\":{}}\n{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"b\\\"}\"}", KNOWN, true);
        assert_eq!(two.len(), 2);
    }

    #[test]
    fn leaves_examples_and_unknown_tools_alone() {
        let prose = "Here is an example:\n```json\n{\"name\":\"read_file\",\"arguments\":{}}\n```\nThat's all.";
        assert_eq!(extract(prose, KNOWN, false), (prose.to_string(), vec![]));
        let unknown = "{\"name\":\"format_disk\",\"arguments\":{}}";
        assert!(extract(unknown, KNOWN, false).1.is_empty());
        let data = "{\"name\":\"read_file\"}";
        assert!(extract(data, KNOWN, false).1.is_empty());
    }

    #[test]
    fn handles_unclosed_tag() {
        let (_, calls) = extract("<tool_call>{\"name\":\"list_directory\",\"arguments\":{}}", KNOWN, true);
        assert_eq!(calls.len(), 1);
    }
}
