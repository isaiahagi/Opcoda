//! A record of what the model changed, with enough saved to undo it.

use crate::util;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use super::Sandbox;

const MAX_BACKUP_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Create,
    Modify,
    Delete,
    Move,
    Mkdir,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    pub kind: ChangeKind,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// File name of the saved original inside the chat's backup folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
    /// Hash of what was written, so undo never overwrites newer edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash_after: Option<String>,
    #[serde(default)]
    pub added: u32,
    #[serde(default)]
    pub removed: u32,
    pub created_at: i64,
    #[serde(default)]
    pub undone: bool,
}

impl Change {
    pub fn new(kind: ChangeKind, path: &Path) -> Self {
        Self {
            id: util::new_id(),
            kind,
            path: path.to_string_lossy().into_owned(),
            to: None,
            backup: None,
            hash_after: None,
            added: 0,
            removed: 0,
            created_at: util::now_ms(),
            undone: false,
        }
    }
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone)]
pub struct Backups {
    dir: PathBuf,
}

impl Backups {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Copy a file aside before it changes. `None` if it is too large to keep.
    pub fn save(&self, source: &Path) -> Result<Option<String>> {
        let meta = std::fs::metadata(source)?;
        if !meta.is_file() || meta.len() > MAX_BACKUP_BYTES {
            return Ok(None);
        }
        std::fs::create_dir_all(&self.dir)?;
        let name = util::new_id();
        std::fs::copy(source, self.dir.join(&name)).context("saving a backup before changing the file")?;
        Ok(Some(name))
    }

    fn read(&self, name: &str) -> Result<Vec<u8>> {
        if !util::is_valid_id(name) {
            bail!("Invalid backup name");
        }
        std::fs::read(self.dir.join(name)).context("the saved copy is missing")
    }
}

/// Put things back the way they were. Anything this removes goes to the Recycle Bin.
pub fn undo(change: &Change, backups: &Backups, sandbox: &Sandbox) -> Result<String> {
    if change.undone {
        bail!("This change was already undone");
    }
    let path = PathBuf::from(&change.path);
    sandbox.check_write(&path)?;
    let unchanged_since = |expected: &Option<String>| -> Result<()> {
        let current = std::fs::read(&path).context("reading the current file")?;
        if expected.as_deref().is_some_and(|h| h != hash(&current)) {
            bail!(
                "{} has changed since then, so undoing would overwrite newer edits",
                path.display()
            );
        }
        Ok(())
    };
    match change.kind {
        ChangeKind::Create => {
            if path.exists() {
                unchanged_since(&change.hash_after)?;
                trash::delete(&path).context("moving the file to the Recycle Bin")?;
            }
            Ok(format!("Removed {}", path.display()))
        }
        ChangeKind::Modify => {
            let name = change.backup.as_deref().context("The original was too large to save")?;
            unchanged_since(&change.hash_after)?;
            std::fs::write(&path, backups.read(name)?)?;
            Ok(format!("Restored {}", path.display()))
        }
        ChangeKind::Delete => {
            let name = change
                .backup
                .as_deref()
                .context("Restore this one from the Recycle Bin")?;
            if path.exists() {
                bail!("Something new exists at {}, so nothing was overwritten", path.display());
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, backups.read(name)?)?;
            Ok(format!("Restored {}", path.display()))
        }
        ChangeKind::Move => {
            let to = PathBuf::from(change.to.as_deref().context("missing destination")?);
            sandbox.check_write(&to)?;
            if path.exists() {
                bail!("Something new exists at {}, so nothing was moved", path.display());
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(&to, &path).context("moving it back")?;
            Ok(format!("Moved back to {}", path.display()))
        }
        ChangeKind::Mkdir => {
            if path.exists() {
                std::fs::remove_dir(&path).context("the folder is no longer empty")?;
            }
            Ok(format!("Removed folder {}", path.display()))
        }
    }
}
