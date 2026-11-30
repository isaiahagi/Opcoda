//! Chats and their messages, one JSON file each.

use crate::providers::{Stats, ToolCall};
use crate::sandbox::Change;
use crate::settings::{ApprovalMode, ModelRef, Scope, ToolToggles};
use crate::util;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

pub const DEFAULT_TITLE: &str = "New chat";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Error,
    Denied,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub role: Role,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
    pub created_at: i64,
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            id: util::new_id(),
            role,
            content: content.into(),
            thinking: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            status: None,
            error: None,
            model: None,
            stats: None,
            created_at: util::now_ms(),
        }
    }

    pub fn tool_result(call: &ToolCall, status: Status, content: impl Into<String>) -> Self {
        let mut m = Self::new(Role::Tool, content);
        m.tool_call_id = Some(call.id.clone());
        m.tool_name = Some(call.name.clone());
        m.status = Some(status);
        m
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub scope: Scope,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub model: Option<ModelRef>,
    pub workspace: Workspace,
    pub approval: ApprovalMode,
    pub tools: ToolToggles,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub message_count: usize,
}

impl Conversation {
    pub fn summary(&self) -> Summary {
        Summary {
            id: self.id.clone(),
            title: self.title.clone(),
            updated_at: self.updated_at,
            message_count: self.messages.len(),
        }
    }
}

pub fn title_from(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(DEFAULT_TITLE);
    util::truncate_end(line, 48)
}

pub struct ConversationStore {
    dir: PathBuf,
    items: Mutex<HashMap<String, Conversation>>,
}

impl ConversationStore {
    pub fn load(dir: PathBuf) -> Self {
        let mut items = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                match util::read_json::<Conversation>(&path) {
                    Ok(Some(c)) if util::is_valid_id(&c.id) => {
                        items.insert(c.id.clone(), c);
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("skipping chat: {e:#}"),
                }
            }
        }
        Self {
            dir,
            items: Mutex::new(items),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Conversation>> {
        self.items.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    pub fn list(&self) -> Vec<Summary> {
        let mut list: Vec<Summary> = self.lock().values().map(Conversation::summary).collect();
        list.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        list
    }

    pub fn get(&self, id: &str) -> Result<Conversation> {
        self.lock().get(id).cloned().context("That chat no longer exists")
    }

    pub fn insert(&self, conversation: Conversation) -> Result<Conversation> {
        if !util::is_valid_id(&conversation.id) {
            bail!("Invalid chat id");
        }
        let mut items = self.lock();
        util::write_json_atomic(&self.path(&conversation.id), &conversation)?;
        items.insert(conversation.id.clone(), conversation.clone());
        Ok(conversation)
    }

    /// Read, change and save under one lock so concurrent writers never lose each other's work.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut Conversation)) -> Result<Conversation> {
        let mut items = self.lock();
        let conversation = items.get_mut(id).context("That chat no longer exists")?;
        change(conversation);
        conversation.updated_at = util::now_ms();
        let snapshot = conversation.clone();
        util::write_json_atomic(&self.path(id), &snapshot)?;
        Ok(snapshot)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        if !util::is_valid_id(id) {
            bail!("Invalid chat id");
        }
        let mut items = self.lock();
        match std::fs::remove_file(self.path(id)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("deleting the chat"),
        }
        items.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConversationStore::load(dir.path().to_path_buf());
        let c = Conversation {
            id: util::new_id(),
            title: DEFAULT_TITLE.into(),
            created_at: 1,
            updated_at: 1,
            model: None,
            workspace: Workspace {
                scope: Scope::Folder,
                folder: "x".into(),
            },
            approval: ApprovalMode::Ask,
            tools: ToolToggles::default(),
            messages: vec![],
            changes: vec![],
        };
        let c = store.insert(c).unwrap();
        store
            .update(&c.id, |c| c.messages.push(Message::new(Role::User, "hi")))
            .unwrap();
        let again = ConversationStore::load(dir.path().to_path_buf());
        assert_eq!(again.get(&c.id).unwrap().messages.len(), 1);
        again.delete(&c.id).unwrap();
        assert!(again.list().is_empty());
    }

    #[test]
    fn titles_come_from_the_first_line() {
        assert_eq!(title_from("\n  Fix my website\nplease"), "Fix my website");
        assert_eq!(title_from(&"x".repeat(80)).chars().count(), 49);
    }
}
