//! Shared application state, independent of the window so it can be tested on its own.

use crate::agent::{self, approval::ApprovalBroker};
use crate::browser::Browser;
use crate::conversations::{Conversation, ConversationStore, Message, Role, Workspace, DEFAULT_TITLE};
use crate::dirs_app::AppDirs;
use crate::downloads::DownloadManager;
use crate::events::{AppEvent, EventSink, Outcome};
use crate::providers::Provider;
use crate::sandbox::{Backups, Sandbox};
use crate::secrets;
use crate::settings::SettingsStore;
use crate::skills::SkillStore;
use crate::util;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

pub struct Core {
    pub dirs: AppDirs,
    pub settings: SettingsStore,
    pub conversations: ConversationStore,
    pub skills: SkillStore,
    pub browser: Browser,
    pub approvals: ApprovalBroker,
    pub downloads: DownloadManager,
    pub sink: Arc<dyn EventSink>,
    runs: Mutex<HashMap<String, CancellationToken>>,
}

impl Core {
    pub fn new(dirs: AppDirs, sink: Arc<dyn EventSink>) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&dirs.data).with_context(|| format!("creating {}", dirs.data.display()))?;
        Ok(Arc::new(Self {
            settings: SettingsStore::load(dirs.settings_file()),
            conversations: ConversationStore::load(dirs.conversations()),
            skills: SkillStore::load(dirs.skills_file()),
            browser: Browser::new(dirs.browser_profile()),
            approvals: ApprovalBroker::default(),
            downloads: DownloadManager::new(sink.clone()),
            sink,
            runs: Mutex::new(HashMap::new()),
            dirs,
        }))
    }

    pub fn provider(&self, id: &str) -> Result<Provider> {
        let config = self
            .settings
            .provider(id)
            .context("That model server is no longer set up")?;
        let api_key = secrets::get_api_key(id);
        Ok(Provider { config, api_key })
    }

    /// The folder new chats start in, creating the built-in sandbox if needed.
    pub fn default_folder(&self) -> Result<PathBuf> {
        let configured = self.settings.get().sandbox.default_folder;
        if !configured.trim().is_empty() {
            let path = PathBuf::from(configured.trim());
            if path.is_dir() {
                return Ok(path);
            }
        }
        let path = self.dirs.default_sandbox.clone();
        std::fs::create_dir_all(&path).with_context(|| format!("creating the sandbox folder {}", path.display()))?;
        Ok(path)
    }

    pub fn sandbox_for(&self, conversation: &Conversation) -> Result<Sandbox> {
        let folder = PathBuf::from(&conversation.workspace.folder);
        if folder == self.dirs.default_sandbox {
            std::fs::create_dir_all(&folder)?;
        }
        Sandbox::new(&folder, conversation.workspace.scope, &self.dirs)
    }

    pub fn backups_for(&self, conversation_id: &str) -> Backups {
        Backups::new(self.dirs.backups().join(conversation_id))
    }

    pub fn create_conversation(&self) -> Result<Conversation> {
        let settings = self.settings.get();
        let now = util::now_ms();
        let conversation = Conversation {
            id: util::new_id(),
            title: DEFAULT_TITLE.into(),
            created_at: now,
            updated_at: now,
            model: settings.default_model,
            workspace: Workspace {
                scope: settings.sandbox.default_scope,
                folder: self.default_folder()?.to_string_lossy().into_owned(),
            },
            approval: settings.sandbox.default_approval,
            tools: settings.sandbox.default_tools,
            messages: Vec::new(),
            changes: Vec::new(),
        };
        self.conversations.insert(conversation)
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        self.stop_run(id);
        self.approvals.forget(id);
        self.conversations.delete(id)?;
        let backups = self.dirs.backups().join(id);
        if backups.is_dir() {
            let _ = std::fs::remove_dir_all(backups);
        }
        Ok(())
    }

    /// Append a message, save, and tell the window.
    pub fn append_message(&self, conversation_id: &str, message: Message) -> Result<()> {
        let saved = self
            .conversations
            .update(conversation_id, |c| c.messages.push(message.clone()))?;
        self.sink.emit(AppEvent::Message {
            conversation_id: conversation_id.into(),
            message,
        });
        self.sink.emit(AppEvent::Conversation {
            summary: saved.summary(),
        });
        Ok(())
    }

    pub fn running(&self) -> Vec<String> {
        self.runs().keys().cloned().collect()
    }

    pub fn is_running(&self, conversation_id: &str) -> bool {
        self.runs().contains_key(conversation_id)
    }

    fn runs(&self) -> std::sync::MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn claim_run(&self, conversation_id: &str) -> Result<CancellationToken> {
        let mut runs = self.runs();
        if runs.contains_key(conversation_id) {
            bail!("This chat is still working. Stop it first.");
        }
        let token = CancellationToken::new();
        runs.insert(conversation_id.to_string(), token.clone());
        Ok(token)
    }

    /// Add the user's message and start the model working on it.
    pub fn send_message(self: &Arc<Self>, conversation_id: &str, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            bail!("Type a message first");
        }
        if text.len() > 200_000 {
            bail!("That message is too long");
        }
        let token = self.claim_run(conversation_id)?;
        let added = self.conversations.update(conversation_id, |c| {
            if c.messages.is_empty() && c.title == DEFAULT_TITLE {
                c.title = crate::conversations::title_from(text);
            }
        });
        let result = added.and_then(|_| self.append_message(conversation_id, Message::new(Role::User, text)));
        if let Err(e) = result {
            self.runs().remove(conversation_id);
            return Err(e);
        }
        self.spawn_run(conversation_id.to_string(), token);
        Ok(())
    }

    /// Drop everything after the last user message and answer it again.
    pub fn retry(self: &Arc<Self>, conversation_id: &str) -> Result<()> {
        let token = self.claim_run(conversation_id)?;
        let mut found = false;
        let updated = self.conversations.update(conversation_id, |c| {
            if let Some(last) = c.messages.iter().rposition(|m| m.role == Role::User) {
                c.messages.truncate(last + 1);
                found = true;
            }
        });
        if updated.is_err() || !found {
            self.runs().remove(conversation_id);
            updated?;
            bail!("There is nothing to retry yet");
        }
        self.spawn_run(conversation_id.to_string(), token);
        Ok(())
    }

    fn spawn_run(self: &Arc<Self>, conversation_id: String, token: CancellationToken) {
        let core = self.clone();
        self.sink.emit(AppEvent::RunStarted {
            conversation_id: conversation_id.clone(),
        });
        tokio::spawn(async move {
            // A separate task so that even a panic ends the run cleanly.
            let task = tokio::spawn(agent::drive(core.clone(), conversation_id.clone(), token));
            let (outcome, error) = match task.await {
                Ok(Ok(outcome)) => (outcome, None),
                Ok(Err(e)) => (Outcome::Error, Some(format!("{e:#}"))),
                Err(_) => (
                    Outcome::Error,
                    Some("Opcoda hit an internal error while working on this reply".into()),
                ),
            };
            core.approvals.cancel(&conversation_id);
            core.runs().remove(&conversation_id);
            core.sink.emit(AppEvent::RunFinished {
                conversation_id,
                outcome,
                error,
            });
        });
    }

    pub fn stop_run(&self, conversation_id: &str) {
        if let Some(token) = self.runs().get(conversation_id) {
            token.cancel();
        }
        self.approvals.cancel(conversation_id);
    }

    pub async fn shutdown(&self) {
        for token in self.runs().values() {
            token.cancel();
        }
        self.downloads.cancel_all();
        self.browser.close().await;
    }
}
