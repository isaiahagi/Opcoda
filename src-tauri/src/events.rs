//! Everything the backend tells the window about.

use crate::agent::approval::ApprovalRequest;
use crate::conversations::{Message, Summary};
use crate::downloads::Download;
use crate::sandbox::Change;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Complete,
    Cancelled,
    Error,
    Limit,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AppEvent {
    RunStarted {
        conversation_id: String,
    },
    AssistantStart {
        conversation_id: String,
        message_id: String,
        model: String,
    },
    Delta {
        conversation_id: String,
        message_id: String,
        content: Option<String>,
        thinking: Option<String>,
    },
    /// The streaming reply is being thrown away and retried.
    AssistantDiscard {
        conversation_id: String,
        message_id: String,
    },
    /// A finished message was saved to the chat.
    Message {
        conversation_id: String,
        message: Message,
    },
    ToolStart {
        conversation_id: String,
        call_id: String,
    },
    Approval {
        conversation_id: String,
        request: ApprovalRequest,
    },
    ApprovalResolved {
        conversation_id: String,
        request_id: String,
    },
    Change {
        conversation_id: String,
        change: Change,
    },
    Conversation {
        summary: Summary,
    },
    BrowserChanged,
    Notice {
        conversation_id: String,
        text: String,
    },
    RunFinished {
        conversation_id: String,
        outcome: Outcome,
        error: Option<String>,
    },
    Download {
        download: Download,
    },
}

pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: AppEvent);
}
