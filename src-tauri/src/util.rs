//! Small helpers shared across modules.

use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// IDs that arrive from the webview are used in file names, so only accept our own format.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Write JSON through a temporary file so a crash never leaves a half-written file behind.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", new_id()));
    let bytes = serde_json::to_vec_pretty(value)?;
    std::fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("saving {}", path.display()));
    }
    Ok(())
}

/// `Ok(None)` when the file does not exist. A file that exists but cannot be parsed is
/// renamed aside (never silently overwritten) and reported as an error.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    match serde_json::from_slice(&bytes) {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            let aside: PathBuf = path.with_extension(format!("corrupt-{}", now_ms()));
            let _ = std::fs::rename(path, &aside);
            Err(e).with_context(|| format!("{} was unreadable and was moved to {}", path.display(), aside.display()))
        }
    }
}

/// Keep the start and end of long output, which is where the useful parts usually are.
pub fn truncate_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let head_len = max_chars * 2 / 3;
    let tail_len = max_chars.saturating_sub(head_len);
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text.chars().skip(count - tail_len).collect();
    format!(
        "{head}\n\n[... {} characters omitted ...]\n\n{tail}",
        count - head_len - tail_len
    )
}

/// What the user approves must be what runs, so previews are only cut at a very large size,
/// and say so loudly when they are.
pub fn approval_preview(text: &str) -> String {
    const LIMIT: usize = 400_000;
    let count = text.chars().count();
    if count <= LIMIT {
        return text.to_string();
    }
    let shown: String = text.chars().take(LIMIT).collect();
    format!(
        "WARNING: {} more characters are NOT shown below. Deny unless you trust this.\n\n{shown}",
        count - LIMIT
    )
}

pub fn truncate_end(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// A command that never flashes a console window on Windows.
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_the_middle() {
        let text = "a".repeat(100) + &"b".repeat(100);
        let out = truncate_middle(&text, 60);
        assert!(out.starts_with("aaaa"));
        assert!(out.ends_with("bbbb"));
        assert!(out.contains("omitted"));
    }

    #[test]
    fn rejects_path_like_ids() {
        assert!(is_valid_id(&new_id()));
        assert!(!is_valid_id("../etc"));
        assert!(!is_valid_id("a/b"));
        assert!(!is_valid_id(""));
    }
}
