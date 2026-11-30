//! File operations offered to the model. Every path goes through the sandbox first.

use super::changes::hash;
use super::{Backups, Change, ChangeKind, Sandbox};
use crate::util;
use anyhow::{bail, Context, Result};
use ignore::WalkBuilder;
use serde::Serialize;
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;
const MAX_READ_CHARS: usize = 24_000;
const MAX_LIST: usize = 400;
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".venv",
    "__pycache__",
    "$RECYCLE.BIN",
];

pub struct Outcome {
    pub message: String,
    pub change: Option<Change>,
}

impl Outcome {
    fn changed(message: String, change: Change) -> Self {
        Self {
            message,
            change: Some(change),
        }
    }
    fn unchanged(message: String) -> Self {
        Self { message, change: None }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    /// Path relative to the working folder when inside it.
    pub path: String,
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub path: String,
    pub content: String,
    pub truncated: bool,
    pub binary: bool,
    pub size: u64,
}

pub fn entries(sandbox: &Sandbox, path: &str) -> Result<Vec<Entry>> {
    let dir = sandbox.resolve(path)?;
    let reader = std::fs::read_dir(&dir).with_context(|| format!("can't list {}", sandbox.display(&dir)))?;
    let mut entries: Vec<Entry> = reader
        .flatten()
        .map(|e| {
            let meta = e.metadata().ok();
            let file_type = e.file_type().ok();
            Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                path: sandbox.display(&e.path()),
                is_dir: file_type.is_some_and(|t| t.is_dir()),
                is_link: file_type.is_some_and(|t| t.is_symlink()),
                size: meta.map(|m| m.len()).unwrap_or(0),
            }
        })
        .collect();
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

pub fn list_directory(sandbox: &Sandbox, path: &str) -> Result<Outcome> {
    let all = entries(sandbox, path)?;
    let dir = sandbox.resolve(path)?;
    if all.is_empty() {
        return Ok(Outcome::unchanged(format!("{} is empty", sandbox.display(&dir))));
    }
    let mut out = format!("Contents of {} ({} items):\n", sandbox.display(&dir), all.len());
    for e in all.iter().take(MAX_LIST) {
        if e.is_dir {
            out.push_str(&format!("{}/\n", e.name));
        } else if e.is_link {
            out.push_str(&format!("{} (link)\n", e.name));
        } else {
            out.push_str(&format!("{}  ({} bytes)\n", e.name, e.size));
        }
    }
    if all.len() > MAX_LIST {
        out.push_str(&format!("... and {} more\n", all.len() - MAX_LIST));
    }
    Ok(Outcome::unchanged(out))
}

/// Read text, refusing binaries and very large files.
fn read_text(sandbox: &Sandbox, file: &Path) -> Result<String> {
    let meta = std::fs::metadata(file).with_context(|| format!("{} was not found", sandbox.display(file)))?;
    if meta.is_dir() {
        bail!("{} is a folder. Use list_directory.", sandbox.display(file));
    }
    if !meta.is_file() {
        bail!("{} is not a regular file", sandbox.display(file));
    }
    if meta.len() > MAX_READ_BYTES {
        bail!("{} is too large to read ({} bytes)", sandbox.display(file), meta.len());
    }
    let bytes = std::fs::read(file)?;
    if bytes.iter().take(8000).any(|b| *b == 0) {
        bail!("{} is a binary file", sandbox.display(file));
    }
    String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("{} is not UTF-8 text", sandbox.display(file)))
}

pub fn read_file(sandbox: &Sandbox, path: &str, offset: Option<usize>, limit: Option<usize>) -> Result<Outcome> {
    let file = sandbox.resolve(path)?;
    let text = read_text(sandbox, &file)?;
    if offset.is_none() && limit.is_none() && text.chars().count() <= MAX_READ_CHARS {
        let body = if text.is_empty() {
            "(the file is empty)".into()
        } else {
            text
        };
        return Ok(Outcome::unchanged(body));
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = offset.unwrap_or(1).max(1) - 1;
    if start >= lines.len() {
        bail!("The file only has {} lines", lines.len());
    }
    let mut body = String::new();
    let mut end = start;
    for line in lines.iter().skip(start).take(limit.unwrap_or(usize::MAX)) {
        if !body.is_empty() && body.len() + line.len() > MAX_READ_CHARS {
            break;
        }
        body.push_str(&util::truncate_end(line, MAX_READ_CHARS));
        body.push('\n');
        end += 1;
    }
    let mut out = format!("[lines {}-{} of {}]\n{body}", start + 1, end, lines.len());
    if end < lines.len() {
        out.push_str(&format!("[continue with offset {}]", end + 1));
    }
    Ok(Outcome::unchanged(out))
}

pub fn preview(sandbox: &Sandbox, path: &str) -> Result<Preview> {
    let file = sandbox.resolve(path)?;
    let size = std::fs::metadata(&file)?.len();
    let shown = sandbox.display(&file);
    match read_text(sandbox, &file) {
        Ok(text) => {
            let truncated = text.chars().count() > 60_000;
            let content = if truncated {
                text.chars().take(60_000).collect()
            } else {
                text
            };
            Ok(Preview {
                path: shown,
                content,
                truncated,
                binary: false,
                size,
            })
        }
        Err(_) if file.is_file() => Ok(Preview {
            path: shown,
            content: String::new(),
            truncated: false,
            binary: true,
            size,
        }),
        Err(e) => Err(e),
    }
}

/// Lines added and removed, ignoring the unchanged start and end.
pub fn line_delta(before: &str, after: &str) -> (u32, u32) {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let (prefix, suffix) = common_edges(&a, &b);
    ((b.len() - prefix - suffix) as u32, (a.len() - prefix - suffix) as u32)
}

fn common_edges(a: &[&str], b: &[&str]) -> (usize, usize) {
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    (prefix, suffix)
}

/// A compact diff shown when asking the user to approve a change.
pub fn diff_preview(before: &str, after: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let (prefix, suffix) = common_edges(&a, &b);
    let mut out = String::new();
    for line in &a[prefix.saturating_sub(3)..prefix] {
        out.push_str(&format!("  {line}\n"));
    }
    for line in &a[prefix..a.len() - suffix] {
        out.push_str(&format!("- {line}\n"));
    }
    for line in &b[prefix..b.len() - suffix] {
        out.push_str(&format!("+ {line}\n"));
    }
    for line in a[a.len() - suffix..].iter().take(3) {
        out.push_str(&format!("  {line}\n"));
    }
    util::approval_preview(&out)
}

fn write_with_record(sandbox: &Sandbox, backups: &Backups, file: &Path, content: &str) -> Result<Outcome> {
    sandbox.check_write(file)?;
    let shown = sandbox.display(file);
    let existed = match std::fs::metadata(file) {
        Ok(m) if m.is_dir() => bail!("{shown} is a folder"),
        Ok(m) if !m.is_file() => bail!("{shown} is not a regular file"),
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    let before = if existed { std::fs::read(file)? } else { Vec::new() };
    if existed && before == content.as_bytes() {
        return Ok(Outcome::unchanged(format!("{shown} already has exactly that content")));
    }
    let mut change = Change::new(
        if existed {
            ChangeKind::Modify
        } else {
            ChangeKind::Create
        },
        file,
    );
    if existed {
        change.backup = backups.save(file)?;
        if change.backup.is_none() {
            bail!("{shown} is larger than 10 MB, too big to keep a copy of, so it won't be overwritten");
        }
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("creating folders for {shown}"))?;
    }
    std::fs::write(file, content).with_context(|| format!("writing {shown}"))?;
    change.hash_after = Some(hash(content.as_bytes()));
    let (added, removed) = line_delta(&String::from_utf8_lossy(&before), content);
    change.added = added;
    change.removed = removed;
    let verb = if existed { "Updated" } else { "Created" };
    Ok(Outcome::changed(
        format!("{verb} {shown} (+{added} -{removed} lines)"),
        change,
    ))
}

pub fn write_file(sandbox: &Sandbox, backups: &Backups, path: &str, content: &str) -> Result<Outcome> {
    let file = sandbox.resolve(path)?;
    write_with_record(sandbox, backups, &file, content)
}

/// Compute the result of an edit without writing it.
pub fn plan_edit(sandbox: &Sandbox, path: &str, old: &str, new: &str, replace_all: bool) -> Result<(String, String)> {
    let file = sandbox.resolve(path)?;
    let before = read_text(sandbox, &file)?;
    if old.is_empty() {
        bail!("old_text is empty. Use write_file to create or replace a whole file.");
    }
    let (mut old, mut new) = (old.to_string(), new.to_string());
    // Models write \n; match files that use Windows line endings.
    if !before.contains(&old) && before.contains("\r\n") {
        old = old.replace("\r\n", "\n").replace('\n', "\r\n");
        new = new.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    let count = before.matches(&old).count();
    if count == 0 {
        bail!("old_text was not found in {path}. Read the file again and copy the text exactly, including spaces.");
    }
    if count > 1 && !replace_all {
        bail!("old_text appears {count} times in {path}. Include more surrounding lines, or set replace_all to true.");
    }
    let after = if replace_all {
        before.replace(&old, &new)
    } else {
        before.replacen(&old, &new, 1)
    };
    Ok((before, after))
}

pub fn edit_file(
    sandbox: &Sandbox,
    backups: &Backups,
    path: &str,
    old: &str,
    new: &str,
    replace_all: bool,
) -> Result<Outcome> {
    let (_, after) = plan_edit(sandbox, path, old, new, replace_all)?;
    let file = sandbox.resolve(path)?;
    write_with_record(sandbox, backups, &file, &after)
}

pub fn create_folder(sandbox: &Sandbox, path: &str) -> Result<Outcome> {
    let dir = sandbox.resolve(path)?;
    sandbox.check_write(&dir)?;
    let shown = sandbox.display(&dir);
    if dir.is_dir() {
        return Ok(Outcome::unchanged(format!("{shown} already exists")));
    }
    // Record the topmost folder that is new so undo removes what was added.
    let created_leaf = Change::new(ChangeKind::Mkdir, &dir);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {shown}"))?;
    Ok(Outcome::changed(format!("Created folder {shown}"), created_leaf))
}

pub fn move_path(sandbox: &Sandbox, from: &str, to: &str) -> Result<Outcome> {
    let source = sandbox.resolve_entry(from)?;
    sandbox.check_remove(&source)?;
    if std::fs::symlink_metadata(&source).is_err() {
        bail!("{} was not found", sandbox.display(&source));
    }
    let mut target = sandbox.resolve_entry(to)?;
    // "move a.txt into folder/" keeps the name.
    if target.is_dir() {
        if let Some(name) = source.file_name() {
            target = sandbox.resolve_entry(&target.join(name).to_string_lossy())?;
        }
    }
    sandbox.check_write(&target)?;
    if std::fs::symlink_metadata(&target).is_ok() {
        if !same_entry_different_case(&source, &target) {
            bail!(
                "{} already exists, so nothing was overwritten",
                sandbox.display(&target)
            );
        }
        // Renaming only the capitalization: keep the spelling that was asked for.
        if let Some(name) = Path::new(to.trim().trim_matches('"')).file_name() {
            target = source.with_file_name(name);
        }
    }
    if target.starts_with(&source) && target != source {
        bail!("A folder can't be moved inside itself");
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&source, &target)
        .with_context(|| format!("moving {} to {}", sandbox.display(&source), sandbox.display(&target)))?;
    let mut change = Change::new(ChangeKind::Move, &source);
    change.to = Some(target.to_string_lossy().into_owned());
    let message = format!("Moved {} to {}", sandbox.display(&source), sandbox.display(&target));
    Ok(Outcome::changed(message, change))
}

fn same_entry_different_case(a: &Path, b: &Path) -> bool {
    cfg!(windows) && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

pub fn delete_path(sandbox: &Sandbox, backups: &Backups, path: &str) -> Result<Outcome> {
    let target = sandbox.resolve_entry(path)?;
    sandbox.check_remove(&target)?;
    let shown = sandbox.display(&target);
    let meta = std::fs::symlink_metadata(&target).with_context(|| format!("{shown} was not found"))?;
    let mut change = Change::new(ChangeKind::Delete, &target);
    if meta.is_file() {
        change.backup = backups.save(&target)?;
    }
    trash::delete(&target).with_context(|| format!("moving {shown} to the Recycle Bin"))?;
    let what = if meta.is_dir() { "folder" } else { "file" };
    Ok(Outcome::changed(
        format!("Moved {what} {shown} to the Recycle Bin"),
        change,
    ))
}

pub fn search_files(sandbox: &Sandbox, query: &str, path: &str) -> Result<Outcome> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        bail!("The search text is empty");
    }
    let start = sandbox.resolve(path)?;
    let began = Instant::now();
    let mut results = Vec::new();
    let mut scanned = 0usize;
    let mut stopped = false;
    let walker = WalkBuilder::new(&start)
        .hidden(false)
        .require_git(false)
        .max_depth(Some(14))
        .filter_entry(|e| !(e.depth() > 0 && SKIP_DIRS.iter().any(|d| e.file_name() == *d)))
        .build();
    for entry in walker.flatten() {
        if results.len() >= 80 || scanned >= 6000 || began.elapsed() > Duration::from_secs(8) {
            stopped = true;
            break;
        }
        // Links are skipped: following one could leave the sandbox.
        let Some(file_type) = entry.file_type() else { continue };
        if entry.depth() == 0 || file_type.is_symlink() {
            continue;
        }
        let full = entry.path();
        let shown = sandbox.display(full);
        if entry.file_name().to_string_lossy().to_lowercase().contains(&needle) {
            results.push(format!("{shown}{}", if file_type.is_dir() { "/" } else { "" }));
        }
        if !file_type.is_file() || sandbox.resolve(&full.to_string_lossy()).is_err() {
            continue;
        }
        scanned += 1;
        if entry.metadata().map(|m| m.len() > 1_000_000).unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(full) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                results.push(format!("{shown}:{}: {}", n + 1, util::truncate_end(line.trim(), 180)));
                if results.len() >= 80 {
                    break;
                }
            }
        }
    }
    let mut message = if results.is_empty() {
        format!("No matches for \"{query}\"")
    } else {
        results.join("\n")
    };
    if stopped {
        message.push_str("\n[search stopped early; search a smaller folder for complete results]");
    }
    Ok(Outcome::unchanged(message))
}
