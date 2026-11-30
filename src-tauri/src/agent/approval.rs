//! Decides which actions need a yes from the user, and waits for the answer.

use crate::settings::ApprovalMode;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use tokio::sync::oneshot;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Risk {
    /// Looking at things inside the working folder, or nothing at all.
    Safe,
    ReadOutside,
    Write {
        outside: bool,
    },
    /// Changing folders that other programs run code from, such as .git hooks.
    Sensitive,
    Delete {
        outside: bool,
    },
    Command,
    /// Opening a website: the address itself can carry data out.
    Website {
        host: String,
    },
    /// Clicking or typing on a website.
    Interact {
        host: String,
    },
}

impl Risk {
    /// What "Allow for this chat" remembers.
    pub fn grant_key(&self) -> Option<String> {
        Some(match self {
            Risk::Safe => return None,
            Risk::ReadOutside => "read-outside".into(),
            Risk::Write { outside: false } => "write".into(),
            Risk::Write { outside: true } => "write-outside".into(),
            Risk::Sensitive => "sensitive".into(),
            Risk::Delete { outside: false } => "delete".into(),
            Risk::Delete { outside: true } => "delete-outside".into(),
            Risk::Command => "command".into(),
            Risk::Website { host } => format!("site:{host}"),
            Risk::Interact { host } => format!("interact:{host}"),
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::ReadOutside => "read",
            Risk::Write { .. } | Risk::Sensitive => "write",
            Risk::Delete { .. } => "delete",
            Risk::Command => "command",
            Risk::Website { .. } => "website",
            Risk::Interact { .. } => "interact",
        }
    }

    pub fn remember_label(&self) -> String {
        match self {
            Risk::Safe => String::new(),
            Risk::ReadOutside => "Allow reading outside the folder in this chat".into(),
            Risk::Write { outside: false } => "Allow file changes in this chat".into(),
            Risk::Write { outside: true } => "Allow changes outside the folder in this chat".into(),
            Risk::Sensitive => "Allow changes to tool folders in this chat".into(),
            Risk::Delete { outside: false } => "Allow deleting in the folder in this chat".into(),
            Risk::Delete { outside: true } => "Allow deleting outside the folder in this chat".into(),
            Risk::Command => "Allow all commands in this chat".into(),
            Risk::Website { host } => format!("Allow {host} in this chat"),
            Risk::Interact { host } => format!("Allow using {host} in this chat"),
        }
    }
}

pub fn needs_approval(mode: ApprovalMode, risk: &Risk, grants: &HashSet<String>) -> bool {
    let Some(key) = risk.grant_key() else { return false };
    if mode == ApprovalMode::Full || grants.contains(&key) {
        return false;
    }
    !(mode == ApprovalMode::Edits && *risk == Risk::Write { outside: false })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub id: String,
    pub conversation_id: String,
    pub call_id: String,
    pub tool: String,
    pub risk: String,
    pub title: String,
    pub detail: String,
    pub preview: Option<String>,
    pub diff: bool,
    pub remember_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "choice", rename_all = "camelCase")]
pub enum Decision {
    Once,
    Chat,
    Deny {
        #[serde(default)]
        note: String,
    },
}

#[derive(Default)]
pub struct ApprovalBroker {
    pending: Mutex<HashMap<String, (ApprovalRequest, oneshot::Sender<Decision>)>>,
    grants: Mutex<HashMap<String, HashSet<String>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ApprovalBroker {
    pub fn grants(&self, conversation_id: &str) -> HashSet<String> {
        lock(&self.grants).get(conversation_id).cloned().unwrap_or_default()
    }

    pub fn grant(&self, conversation_id: &str, key: String) {
        lock(&self.grants)
            .entry(conversation_id.into())
            .or_default()
            .insert(key);
    }

    pub fn open(&self, request: ApprovalRequest) -> oneshot::Receiver<Decision> {
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(request.id.clone(), (request, tx));
        rx
    }

    /// Returns false if the request is no longer waiting.
    pub fn resolve(&self, request_id: &str, decision: Decision) -> bool {
        match lock(&self.pending).remove(request_id) {
            Some((_, tx)) => tx.send(decision).is_ok(),
            None => false,
        }
    }

    pub fn pending(&self) -> Vec<ApprovalRequest> {
        lock(&self.pending).values().map(|(r, _)| r.clone()).collect()
    }

    /// Drop anything waiting in a chat. The waiting run sees this as a cancel.
    pub fn cancel(&self, conversation_id: &str) {
        lock(&self.pending).retain(|_, (r, _)| r.conversation_id != conversation_id);
    }

    /// Permissions granted earlier don't survive a change of folder, scope or mode.
    pub fn forget(&self, conversation_id: &str) {
        lock(&self.grants).remove(conversation_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_modes() {
        let none = HashSet::new();
        let risky = [
            Risk::ReadOutside,
            Risk::Write { outside: false },
            Risk::Write { outside: true },
            Risk::Sensitive,
            Risk::Delete { outside: false },
            Risk::Delete { outside: true },
            Risk::Command,
            Risk::Website { host: "a.com".into() },
            Risk::Interact { host: "a.com".into() },
        ];
        for risk in &risky {
            assert!(needs_approval(ApprovalMode::Ask, risk, &none), "{risk:?}");
            assert!(!needs_approval(ApprovalMode::Full, risk, &none));
            let auto_in_edits = *risk == Risk::Write { outside: false };
            assert_eq!(
                needs_approval(ApprovalMode::Edits, risk, &none),
                !auto_in_edits,
                "{risk:?}"
            );
        }
        assert!(!needs_approval(ApprovalMode::Ask, &Risk::Safe, &none));
    }

    #[test]
    fn grants_are_narrow() {
        let grants: HashSet<String> = [Risk::Website { host: "a.com".into() }.grant_key().unwrap()].into();
        assert!(!needs_approval(
            ApprovalMode::Ask,
            &Risk::Website { host: "a.com".into() },
            &grants
        ));
        assert!(needs_approval(
            ApprovalMode::Ask,
            &Risk::Website { host: "b.com".into() },
            &grants
        ));
        assert!(needs_approval(
            ApprovalMode::Ask,
            &Risk::Interact { host: "a.com".into() },
            &grants
        ));
        assert!(needs_approval(ApprovalMode::Ask, &Risk::Command, &grants));
    }

    #[test]
    fn cancelling_wakes_the_waiter() {
        let broker = ApprovalBroker::default();
        let request = ApprovalRequest {
            id: "r".into(),
            conversation_id: "c".into(),
            call_id: "x".into(),
            tool: "t".into(),
            risk: "write".into(),
            title: String::new(),
            detail: String::new(),
            preview: None,
            diff: false,
            remember_label: String::new(),
        };
        let mut rx = broker.open(request);
        broker.cancel("c");
        assert!(matches!(rx.try_recv(), Err(oneshot::error::TryRecvError::Closed)));
        assert!(!broker.resolve("r", Decision::Once));
    }
}
