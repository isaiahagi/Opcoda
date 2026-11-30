//! Whole-loop tests against a tiny fake model server, plus an optional test with a real model.

use crate::agent::approval::Decision;
use crate::conversations::{Role, Status};
use crate::core::Core;
use crate::dirs_app::AppDirs;
use crate::events::{AppEvent, EventSink, Outcome};
use crate::settings::{ApprovalMode, ModelRef, ProviderConfig, ProviderKind};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

struct Channel(mpsc::UnboundedSender<AppEvent>);

impl EventSink for Channel {
    fn emit(&self, event: AppEvent) {
        let _ = self.0.send(event);
    }
}

struct Harness {
    _temp: tempfile::TempDir,
    core: Arc<Core>,
    events: mpsc::UnboundedReceiver<AppEvent>,
}

fn harness(base_url: &str, model: &str, approval: ApprovalMode) -> (Harness, String) {
    let temp = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(temp.path()).unwrap();
    let dirs = AppDirs {
        data: base.join("data"),
        default_sandbox: base.join("sandbox"),
    };
    let (tx, events) = mpsc::unbounded_channel();
    let core = Core::new(dirs, Arc::new(Channel(tx))).unwrap();
    let mut settings = core.settings.get();
    settings
        .providers
        .iter_mut()
        .find(|p| p.id == "ollama")
        .unwrap()
        .base_url = base_url.into();
    settings.default_model = Some(ModelRef {
        provider_id: "ollama".into(),
        model: model.into(),
    });
    settings.sandbox.default_approval = approval;
    settings.generation.temperature = 0.0;
    core.settings.replace(settings).unwrap();
    let chat = core.create_conversation().unwrap();
    (
        Harness {
            _temp: temp,
            core,
            events,
        },
        chat.id,
    )
}

/// Answer each chat request with the next scripted reply, in Ollama's streaming format.
async fn fake_ollama(replies: Vec<serde_json::Value>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        for reply in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = socket.read(&mut chunk).await.unwrap();
                request.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&request);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length: usize = text
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let body = format!(
                "{}\n{}\n",
                serde_json::json!({ "message": reply, "done": false }),
                r#"{"done":true}"#
            );
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.shutdown().await.ok();
        }
    });
    address
}

fn tool_call(name: &str, arguments: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "content": "", "tool_calls": [{ "function": { "name": name, "arguments": arguments } }] })
}

/// Run until the model finishes, answering approval prompts with `answer`.
async fn finish(h: &mut Harness, answer: impl Fn(&str) -> Decision) -> (Outcome, Vec<String>) {
    let mut asked = Vec::new();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(600), h.events.recv())
            .await
            .expect("run hung")
            .unwrap();
        match event {
            AppEvent::Approval { request, .. } => {
                asked.push(request.tool.clone());
                assert!(h.core.approvals.resolve(&request.id, answer(&request.tool)));
            }
            AppEvent::RunFinished { outcome, error, .. } => {
                assert!(error.is_none(), "{error:?}");
                return (outcome, asked);
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn asks_before_changing_and_records_undoable_changes() {
    let server = fake_ollama(vec![
        tool_call(
            "write_file",
            serde_json::json!({ "path": "hello.txt", "content": "hi\n" }),
        ),
        serde_json::json!({ "content": "Done." }),
    ])
    .await;
    let (mut h, id) = harness(&server, "fake", ApprovalMode::Ask);
    h.core.send_message(&id, "make a file").unwrap();
    let (outcome, asked) = finish(&mut h, |_| Decision::Once).await;
    assert_eq!(outcome, Outcome::Complete);
    assert_eq!(asked, ["write_file"]);
    let chat = h.core.conversations.get(&id).unwrap();
    assert_eq!(
        std::fs::read_to_string(std::path::Path::new(&chat.workspace.folder).join("hello.txt")).unwrap(),
        "hi\n"
    );
    assert_eq!(chat.changes.len(), 1);
    assert_eq!(chat.title, "make a file");
    let roles: Vec<Role> = chat.messages.iter().map(|m| m.role).collect();
    assert_eq!(roles, [Role::User, Role::Assistant, Role::Tool, Role::Assistant]);
}

#[tokio::test]
async fn a_denied_action_never_happens() {
    let server = fake_ollama(vec![
        tool_call("write_file", serde_json::json!({ "path": "no.txt", "content": "x" })),
        serde_json::json!({ "content": "Understood." }),
    ])
    .await;
    let (mut h, id) = harness(&server, "fake", ApprovalMode::Ask);
    h.core.send_message(&id, "write it").unwrap();
    finish(&mut h, |_| Decision::Deny {
        note: "not that".into(),
    })
    .await;
    let chat = h.core.conversations.get(&id).unwrap();
    assert!(!std::path::Path::new(&chat.workspace.folder).join("no.txt").exists());
    let result = chat.messages.iter().find(|m| m.role == Role::Tool).unwrap();
    assert_eq!(result.status, Some(Status::Denied));
    assert!(result.content.contains("not that"));
}

#[tokio::test]
async fn escapes_are_refused_even_with_full_access_to_the_folder() {
    let server = fake_ollama(vec![
        tool_call(
            "write_file",
            serde_json::json!({ "path": "../escaped.txt", "content": "x" }),
        ),
        serde_json::json!({ "content": "I couldn't." }),
    ])
    .await;
    let (mut h, id) = harness(&server, "fake", ApprovalMode::Full);
    h.core.send_message(&id, "go").unwrap();
    let (_, asked) = finish(&mut h, |_| Decision::Once).await;
    assert!(asked.is_empty());
    let chat = h.core.conversations.get(&id).unwrap();
    let result = chat.messages.iter().find(|m| m.role == Role::Tool).unwrap();
    assert_eq!(result.status, Some(Status::Error));
    assert!(result.content.contains("outside the sandbox"), "{}", result.content);
    assert!(!std::path::Path::new(&chat.workspace.folder)
        .parent()
        .unwrap()
        .join("escaped.txt")
        .exists());
}

#[tokio::test]
async fn text_style_tool_calls_work_and_repeats_are_stopped() {
    let call = serde_json::json!({ "content": "<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"missing\"}}</tool_call>" });
    let server = fake_ollama(vec![call.clone(), call.clone(), call.clone(), call]).await;
    let (mut h, id) = harness(&server, "fake", ApprovalMode::Ask);
    h.core.send_message(&id, "read").unwrap();
    let (outcome, _) = finish(&mut h, |_| Decision::Once).await;
    assert_eq!(outcome, Outcome::Error);
    let chat = h.core.conversations.get(&id).unwrap();
    assert_eq!(chat.messages.iter().filter(|m| m.role == Role::Tool).count(), 4);
}

#[tokio::test]
async fn stopping_while_waiting_for_approval_keeps_history_valid() {
    let server = fake_ollama(vec![tool_call(
        "write_file",
        serde_json::json!({ "path": "a", "content": "b" }),
    )])
    .await;
    let (mut h, id) = harness(&server, "fake", ApprovalMode::Ask);
    h.core.send_message(&id, "go").unwrap();
    assert!(
        h.core.send_message(&id, "again").is_err(),
        "a second run must not start"
    );
    loop {
        match h.events.recv().await.unwrap() {
            AppEvent::Approval { .. } => h.core.stop_run(&id),
            AppEvent::RunFinished { outcome, .. } => {
                assert_eq!(outcome, Outcome::Cancelled);
                break;
            }
            _ => {}
        }
    }
    let chat = h.core.conversations.get(&id).unwrap();
    assert_eq!(chat.messages.last().unwrap().status, Some(Status::Cancelled));
    assert!(!h.core.is_running(&id));
}

// End to end with a real model. Start Ollama, then run:
// `OPCODA_TEST_MODEL=qwen3:4b-instruct cargo test real_model -- --ignored --nocapture --test-threads=1`

#[tokio::test]
#[ignore = "needs a running Ollama and a downloaded model"]
async fn real_model_edits_files_in_the_sandbox() {
    edits_files_with(ProviderKind::Ollama).await;
}

/// The same task over Ollama's OpenAI compatible API, the path LM Studio and Unsloth use.
#[tokio::test]
#[ignore = "needs a running Ollama and a downloaded model"]
async fn real_model_works_over_the_openai_compatible_api() {
    edits_files_with(ProviderKind::OpenAi).await;
}

async fn edits_files_with(kind: ProviderKind) {
    let model = std::env::var("OPCODA_TEST_MODEL").unwrap_or_else(|_| "qwen3:4b-instruct".into());
    let (mut h, id) = harness("http://127.0.0.1:11434", &model, ApprovalMode::Full);
    let mut settings = h.core.settings.get();
    settings.providers.iter_mut().find(|p| p.id == "ollama").unwrap().kind = kind;
    // Built-in providers keep their kind, so another API needs its own entry.
    settings.providers.push(ProviderConfig {
        id: "under-test".into(),
        kind,
        name: "Under test".into(),
        base_url: "http://127.0.0.1:11434".into(),
        enabled: true,
    });
    h.core.settings.replace(settings).unwrap();
    let chat = h
        .core
        .conversations
        .update(&id, |c| {
            c.model = Some(ModelRef {
                provider_id: "under-test".into(),
                model: model.clone(),
            });
            c.tools.browser = false;
            c.tools.terminal = false;
        })
        .unwrap();
    let folder = std::path::PathBuf::from(&chat.workspace.folder);
    std::fs::write(folder.join("notes.txt"), "The launch code word is PELICAN.\n").unwrap();
    h.core
        .send_message(
            &id,
            "Read notes.txt, then create a file called answer.txt that contains only the launch code word.",
        )
        .unwrap();
    let (outcome, _) = finish(&mut h, |_| Decision::Once).await;
    let chat = h.core.conversations.get(&id).unwrap();
    for m in &chat.messages {
        println!("--- {:?} {:?}\n{}", m.role, m.status, m.content);
        for c in &m.tool_calls {
            println!("    call {} {}", c.name, c.arguments);
        }
        if let Some(s) = &m.stats {
            println!(
                "    {:?} tok/s {:?} in {} ms",
                s.output_tokens, s.tokens_per_second, s.duration_ms
            );
        }
    }
    assert_eq!(outcome, Outcome::Complete);
    let answer = std::fs::read_to_string(folder.join("answer.txt")).expect("answer.txt was not created");
    assert!(answer.contains("PELICAN"), "{answer}");
}
