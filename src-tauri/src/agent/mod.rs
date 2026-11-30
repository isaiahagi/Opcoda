//! The loop: ask the model, run the tools it calls (with permission), repeat.

pub mod approval;
mod context;
mod prompt;
mod textcalls;
mod tools;

use crate::conversations::{Message, Role, Status};
use crate::core::Core;
use crate::events::{AppEvent, Outcome};
use crate::providers::{ChatError, ChatOutput, ChatRequest, Delta, ToolCall};
use crate::settings::ApprovalMode;
use crate::util;
use anyhow::{Context, Result};
use approval::{needs_approval, ApprovalRequest, Decision};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Failed attempts at the same call before the run is stopped.
const REPEAT_LIMIT: u32 = 4;

pub async fn drive(core: Arc<Core>, conversation_id: String, cancel: CancellationToken) -> Result<Outcome> {
    let first = core.conversations.get(&conversation_id)?;
    let settings = core.settings.get();
    let model = first
        .model
        .clone()
        .or_else(|| settings.default_model.clone())
        .context("Choose a model first")?;
    let provider = core.provider(&model.provider_id)?;
    let skills = core.skills.enabled();
    let mut text_mode = false;
    let mut steps = 0;
    let mut last_failure: Option<(String, u32)> = None;

    while steps < settings.generation.max_steps {
        if cancel.is_cancelled() {
            return Ok(Outcome::Cancelled);
        }
        // Re-read each step so changes made while working (folder, tools, mode) apply.
        let conversation = core.conversations.get(&conversation_id)?;
        let sandbox = core
            .sandbox_for(&conversation)
            .context("Pick a working folder that exists")?;
        let tool_specs = tools::specs(conversation.tools, !skills.is_empty());
        let invoked = conversation
            .messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User)
            .and_then(|m| prompt::invoked_skill(&m.content, &skills));

        let build = |trimmed: bool| {
            prompt::system_prompt(&prompt::PromptInput {
                settings: &settings,
                conversation: &conversation,
                model: &model,
                folder: sandbox.root(),
                tools: &tool_specs,
                skills: &skills,
                invoked,
                text_mode,
                trimmed,
            })
        };
        let sent_tools = if text_mode { &[][..] } else { &tool_specs[..] };
        let budget = context::history_budget(settings.generation.context_length, &build(false), sent_tools);
        let (history, trimmed) = context::trim(&conversation.messages, budget);
        let messages = context::to_wire(build(trimmed), &history, text_mode);

        let message_id = util::new_id();
        core.sink.emit(AppEvent::AssistantStart {
            conversation_id: conversation_id.clone(),
            message_id: message_id.clone(),
            model: model.model.clone(),
        });
        let mut output = ChatOutput::default();
        let sink = core.sink.clone();
        let (cid, mid) = (conversation_id.clone(), message_id.clone());
        let mut on_delta = move |delta: Delta| {
            let (content, thinking) = match delta {
                Delta::Content(t) => (Some(t), None),
                Delta::Thinking(t) => (None, Some(t)),
            };
            sink.emit(AppEvent::Delta {
                conversation_id: cid.clone(),
                message_id: mid.clone(),
                content,
                thinking,
            });
        };
        let request = ChatRequest {
            model: &model.model,
            messages: &messages,
            tools: sent_tools,
            temperature: settings.generation.temperature,
            context_length: settings.generation.context_length,
        };
        let result = provider.chat(request, &mut output, &mut on_delta, &cancel).await;

        let reply = |output: &ChatOutput| {
            let mut m = Message::new(Role::Assistant, output.content.trim());
            m.id = message_id.clone();
            m.thinking = Some(output.thinking.trim().to_string()).filter(|t| !t.is_empty());
            m.model = Some(model.model.clone());
            m.stats = Some(output.stats.clone());
            m
        };

        match result {
            Ok(()) => {}
            Err(ChatError::ToolsUnsupported) if !text_mode => {
                text_mode = true;
                core.sink.emit(AppEvent::AssistantDiscard {
                    conversation_id: conversation_id.clone(),
                    message_id: message_id.clone(),
                });
                core.sink.emit(AppEvent::Notice {
                    conversation_id: conversation_id.clone(),
                    text: "This model has no built-in tool calling, so Opcoda is describing the tools to it in text. A model with tool support will work better.".into(),
                });
                continue;
            }
            Err(ChatError::Cancelled) => {
                let mut partial = reply(&output);
                partial.status = Some(Status::Cancelled);
                core.append_message(&conversation_id, partial)?;
                return Ok(Outcome::Cancelled);
            }
            Err(e) => {
                let text = match e {
                    ChatError::Other(e) => format!("{e:#}"),
                    _ => "The server rejected the request".to_string(),
                };
                let mut failed = reply(&output);
                failed.status = Some(Status::Error);
                failed.error = Some(text.clone());
                core.append_message(&conversation_id, failed)?;
                return Ok(Outcome::Error);
            }
        }
        steps += 1;

        let mut calls = std::mem::take(&mut output.tool_calls);
        if calls.is_empty() && !tool_specs.is_empty() {
            let names: Vec<&str> = tool_specs.iter().map(|t| t.name).collect();
            // A model with real tool calling is only believed when the reply is nothing but calls.
            let (content, found) = textcalls::extract(&output.content, &names, !text_mode);
            if !found.is_empty() {
                output.content = content;
                calls = found;
            }
        }
        // Result matching relies on ids being unique within the chat.
        for call in &mut calls {
            let used = conversation
                .messages
                .iter()
                .any(|m| m.tool_calls.iter().any(|c| c.id == call.id));
            if used {
                call.id = format!("call-{}", util::new_id());
            }
        }

        let mut message = reply(&output);
        message.tool_calls = calls.clone();
        if calls.is_empty() {
            if message.content.is_empty() {
                message.status = Some(Status::Error);
                message.error = Some("The model sent an empty reply. Try again, or try another model.".into());
            } else if output.truncated {
                message.error = Some(
                    "The reply was cut off. Increase the context length in Settings, or ask it to continue.".into(),
                );
            }
            core.append_message(&conversation_id, message)?;
            return Ok(Outcome::Complete);
        }
        core.append_message(&conversation_id, message)?;

        for call in &calls {
            // Every call needs a result in the history, even if the user stopped the run.
            if cancel.is_cancelled() {
                core.append_message(
                    &conversation_id,
                    Message::tool_result(call, Status::Cancelled, "Stopped by the user before it ran."),
                )?;
                continue;
            }
            let (status, mut text) = run_call(&core, &conversation_id, call, &cancel).await?;
            let signature = format!("{}{}", call.name, call.arguments);
            if status == Status::Error {
                let count = match &last_failure {
                    Some((s, n)) if *s == signature => n + 1,
                    _ => 1,
                };
                last_failure = Some((signature, count));
                if count == REPEAT_LIMIT - 1 {
                    text.push_str("\n\nYou have made this exact call several times. Do something different or explain the problem to the user.");
                }
            } else {
                last_failure = None;
            }
            core.append_message(&conversation_id, Message::tool_result(call, status, text))?;
        }
        if cancel.is_cancelled() {
            return Ok(Outcome::Cancelled);
        }
        if last_failure.as_ref().is_some_and(|(_, n)| *n >= REPEAT_LIMIT) {
            let mut stop = Message::new(Role::Assistant, "");
            stop.status = Some(Status::Error);
            stop.error = Some("Stopped because the model kept repeating an action that fails. Rephrase the request or try another model.".into());
            core.append_message(&conversation_id, stop)?;
            return Ok(Outcome::Error);
        }
    }

    let mut paused = Message::new(Role::Assistant, "");
    paused.error = Some(format!(
        "Paused after {} steps. Send \"continue\" to keep going, or raise the limit in Settings.",
        settings.generation.max_steps
    ));
    core.append_message(&conversation_id, paused)?;
    Ok(Outcome::Limit)
}

/// Check, ask if needed, then run one tool call.
async fn run_call(
    core: &Arc<Core>,
    conversation_id: &str,
    call: &ToolCall,
    cancel: &CancellationToken,
) -> Result<(Status, String)> {
    let conversation = core.conversations.get(conversation_id)?;
    let settings = core.settings.get();
    let sandbox = core.sandbox_for(&conversation)?;
    let mut ctx = tools::ToolContext {
        chat: conversation_id.to_string(),
        unrestricted: conversation.approval == ApprovalMode::Full,
        grants: core.approvals.grants(conversation_id),
        toggles: conversation.tools,
        sandbox: &sandbox,
        backups: core.backups_for(conversation_id),
        browser: &core.browser,
        browser_settings: settings.browser.clone(),
        skills: &core.skills,
        command_timeout: Duration::from_secs(settings.sandbox.command_timeout_secs.into()),
        cancel: cancel.clone(),
    };
    core.sink.emit(AppEvent::ToolStart {
        conversation_id: conversation_id.into(),
        call_id: call.id.clone(),
    });

    let plan = match tools::plan(&ctx, call).await {
        Ok(plan) => plan,
        Err(e) => return Ok((Status::Error, format!("Error: {e:#}"))),
    };

    if needs_approval(conversation.approval, &plan.risk, &ctx.grants) {
        let request = ApprovalRequest {
            id: util::new_id(),
            conversation_id: conversation_id.into(),
            call_id: call.id.clone(),
            tool: call.name.clone(),
            risk: plan.risk.label().into(),
            title: plan.title.clone(),
            detail: plan.detail.clone(),
            preview: plan.preview.clone(),
            diff: plan.diff,
            remember_label: plan.risk.remember_label(),
        };
        let request_id = request.id.clone();
        let answer = core.approvals.open(request.clone());
        core.sink.emit(AppEvent::Approval {
            conversation_id: conversation_id.into(),
            request,
        });
        let decision = tokio::select! {
            _ = cancel.cancelled() => None,
            answer = answer => answer.ok(),
        };
        core.sink.emit(AppEvent::ApprovalResolved {
            conversation_id: conversation_id.into(),
            request_id,
        });
        match decision {
            None => return Ok((Status::Cancelled, "Stopped by the user before it ran.".into())),
            Some(Decision::Deny { note }) => {
                let mut text = "The user declined this action, so it did not run.".to_string();
                if !note.trim().is_empty() {
                    text.push_str(&format!(" They said: {}", note.trim()));
                }
                return Ok((Status::Denied, text));
            }
            Some(Decision::Chat) => {
                if let Some(key) = plan.risk.grant_key() {
                    core.approvals.grant(conversation_id, key);
                }
            }
            Some(Decision::Once) => {}
        }
    }

    // Includes anything just allowed for the rest of the chat.
    ctx.grants = core.approvals.grants(conversation_id);
    let result = tools::execute(&ctx, call, &plan).await;
    if call.name.starts_with("browser_") {
        core.sink.emit(AppEvent::BrowserChanged);
    }
    Ok(match result {
        Ok(output) => {
            if let Some(change) = output.change {
                core.conversations
                    .update(conversation_id, |c| c.changes.push(change.clone()))?;
                core.sink.emit(AppEvent::Change {
                    conversation_id: conversation_id.into(),
                    change,
                });
            }
            (Status::Ok, output.message)
        }
        Err(_) if cancel.is_cancelled() => (Status::Cancelled, "Stopped by the user.".into()),
        Err(e) => (Status::Error, format!("Error: {e:#}")),
    })
}

#[cfg(test)]
mod tests;
