//! Downloading models: through Ollama or LM Studio, or as GGUF files from Hugging Face.

use crate::events::{AppEvent, EventSink};
use crate::huggingface::{self, HfFile};
use crate::providers::{self, LineBuffer, Provider};
use crate::util;
use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    /// "ollama", "lmstudio" or "file".
    pub kind: String,
    pub name: String,
    pub status: DownloadStatus,
    /// What is happening right now.
    pub message: String,
    pub completed: u64,
    pub total: u64,
    pub bytes_per_second: f64,
    pub destination: Option<String>,
    pub started_at: i64,
}

struct Inner {
    items: Mutex<HashMap<String, (Download, CancellationToken)>>,
    sink: Arc<dyn EventSink>,
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Inner>,
}

/// Updates one download and keeps the window informed without flooding it.
struct Progress {
    manager: DownloadManager,
    id: String,
    last_sent: Instant,
    mark: (Instant, u64),
}

impl Progress {
    fn update(&mut self, message: &str, completed: u64, total: u64) {
        let elapsed = self.mark.0.elapsed();
        let mut speed = None;
        if elapsed >= Duration::from_millis(900) {
            speed = Some(completed.saturating_sub(self.mark.1) as f64 / elapsed.as_secs_f64());
            self.mark = (Instant::now(), completed);
        }
        let notify = self.last_sent.elapsed() >= Duration::from_millis(250);
        if notify {
            self.last_sent = Instant::now();
        }
        self.manager.change(&self.id, notify, |d| {
            d.message = message.to_string();
            d.completed = completed;
            d.total = total;
            if let Some(speed) = speed {
                d.bytes_per_second = speed;
            }
        });
    }
}

pub fn is_valid_model_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 220
        && !name.starts_with(['-', '/'])
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:@".contains(c))
}

impl DownloadManager {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self {
            inner: Arc::new(Inner {
                items: Mutex::new(HashMap::new()),
                sink,
            }),
        }
    }

    fn items(&self) -> MutexGuard<'_, HashMap<String, (Download, CancellationToken)>> {
        self.inner.items.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<Download> {
        let mut list: Vec<Download> = self.items().values().map(|(d, _)| d.clone()).collect();
        list.sort_by_key(|d| std::cmp::Reverse(d.started_at));
        list
    }

    pub fn cancel(&self, id: &str) {
        if let Some((_, token)) = self.items().get(id) {
            token.cancel();
        }
    }

    pub fn cancel_all(&self) {
        for (_, token) in self.items().values() {
            token.cancel();
        }
    }

    /// Remove a finished entry from the list.
    pub fn dismiss(&self, id: &str) {
        let mut items = self.items();
        if items
            .get(id)
            .is_some_and(|(d, _)| d.status != DownloadStatus::Downloading)
        {
            items.remove(id);
        }
    }

    fn change(&self, id: &str, notify: bool, apply: impl FnOnce(&mut Download)) {
        let snapshot = {
            let mut items = self.items();
            let Some((download, _)) = items.get_mut(id) else { return };
            apply(download);
            download.clone()
        };
        if notify {
            self.inner.sink.emit(AppEvent::Download { download: snapshot });
        }
    }

    /// Register a download and run it in the background.
    fn start<F, Fut>(&self, kind: &str, name: &str, destination: Option<String>, work: F) -> Result<Download>
    where
        F: FnOnce(Progress, CancellationToken) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<String>> + Send + 'static,
    {
        let token = CancellationToken::new();
        let download = Download {
            id: util::new_id(),
            kind: kind.into(),
            name: name.into(),
            status: DownloadStatus::Downloading,
            message: "Starting".into(),
            completed: 0,
            total: 0,
            bytes_per_second: 0.0,
            destination,
            started_at: util::now_ms(),
        };
        {
            let mut items = self.items();
            let duplicate = items
                .values()
                .any(|(d, _)| d.status == DownloadStatus::Downloading && d.kind == kind && d.name == name);
            if duplicate {
                bail!("{name} is already downloading");
            }
            items.insert(download.id.clone(), (download.clone(), token.clone()));
        }
        self.inner.sink.emit(AppEvent::Download {
            download: download.clone(),
        });
        let progress = Progress {
            manager: self.clone(),
            id: download.id.clone(),
            last_sent: Instant::now(),
            mark: (Instant::now(), 0),
        };
        let manager = self.clone();
        let id = download.id.clone();
        tokio::spawn(async move {
            let result = tokio::select! {
                _ = token.cancelled() => None,
                result = work(progress, token.clone()) => Some(result),
            };
            manager.change(&id, true, |d| {
                d.bytes_per_second = 0.0;
                match result {
                    None => {
                        d.status = DownloadStatus::Cancelled;
                        d.message = if d.kind == "lmstudio" {
                            "Stopped watching. Cancel it in LM Studio to stop the download.".into()
                        } else {
                            "Cancelled. Start it again to resume.".into()
                        };
                    }
                    Some(Ok(message)) => {
                        d.status = DownloadStatus::Completed;
                        d.message = message;
                        d.completed = d.total.max(d.completed);
                    }
                    Some(Err(e)) => {
                        d.status = DownloadStatus::Failed;
                        d.message = format!("{e:#}");
                    }
                }
            });
        });
        Ok(download)
    }

    pub fn start_ollama(&self, provider: Provider, model: String) -> Result<Download> {
        if !is_valid_model_name(&model) {
            bail!("That doesn't look like a model name");
        }
        let name = model.clone();
        self.start("ollama", &name, None, move |progress, _| {
            ollama_pull(provider, model, progress)
        })
    }

    pub fn start_lmstudio(&self, provider: Provider, model: String) -> Result<Download> {
        let web = model.starts_with("https://huggingface.co/");
        if !web && !is_valid_model_name(&model) {
            bail!("That doesn't look like a model name");
        }
        let name = model.clone();
        self.start("lmstudio", &name, None, move |progress, _| {
            lmstudio_pull(provider, model, progress)
        })
    }

    /// Download GGUF files into `folder`. File names are taken from the last path segment only.
    pub fn start_files(&self, repo: String, name: String, files: Vec<HfFile>, folder: PathBuf) -> Result<Download> {
        if !huggingface::is_valid_repo(&repo) {
            bail!("Invalid repository name");
        }
        if files.is_empty() || files.len() > 64 {
            bail!("Nothing to download");
        }
        for file in &files {
            huggingface::local_file_name(&file.path)?;
        }
        let destination = Some(folder.to_string_lossy().into_owned());
        let label = name.clone();
        self.start("file", &label, destination, move |progress, _| {
            download_files(repo, files, folder, progress)
        })
    }
}

async fn ollama_pull(provider: Provider, model: String, mut progress: Progress) -> Result<String> {
    let response = provider
        .authorize(providers::http().post(provider.url("/api/pull")))
        .json(&json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|e| providers::connection_error(&provider, e))?;
    if !response.status().is_success() {
        return Err(providers::error_from_response(response).await);
    }
    let mut stream = response.bytes_stream();
    let mut lines = LineBuffer::default();
    let mut layers: HashMap<String, (u64, u64)> = HashMap::new();
    while let Some(bytes) = stream.next().await {
        let bytes = bytes.context("the download was interrupted")?;
        for line in lines.push(&bytes) {
            let Ok(value) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if let Some(error) = value.get("error").and_then(Value::as_str) {
                bail!("Ollama: {error}");
            }
            let status = value.get("status").and_then(Value::as_str).unwrap_or_default();
            if status == "success" {
                return Ok("Ready to use".into());
            }
            if let (Some(digest), Some(total)) = (
                value.get("digest").and_then(Value::as_str),
                value.get("total").and_then(Value::as_u64),
            ) {
                let done = value.get("completed").and_then(Value::as_u64).unwrap_or(0);
                layers.insert(digest.to_string(), (done, total));
            }
            let (done, total) = layers.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            let shown = if status.starts_with("pulling ") {
                "Downloading"
            } else {
                status
            };
            progress.update(shown, done, total);
        }
    }
    bail!("Ollama stopped before the download finished. Start it again to resume.")
}

async fn lmstudio_pull(provider: Provider, model: String, mut progress: Progress) -> Result<String> {
    let response = provider
        .authorize(providers::http().post(provider.url("/api/v1/models/download")))
        .json(&json!({ "model": model }))
        .send()
        .await
        .map_err(|e| providers::connection_error(&provider, e))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("This LM Studio version can't download over its API. Update to 0.4 or newer.");
    }
    if !response.status().is_success() {
        return Err(providers::error_from_response(response).await);
    }
    let mut state: Value = response.json().await?;
    let job = state.get("job_id").and_then(Value::as_str).map(str::to_string);
    loop {
        let status = state
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("failed")
            .to_string();
        let number = |k: &str| state.get(k).and_then(Value::as_u64).unwrap_or(0);
        match status.as_str() {
            "completed" => return Ok("Ready to use in LM Studio".into()),
            "already_downloaded" => return Ok("Already downloaded".into()),
            "failed" => bail!("LM Studio could not download this model"),
            _ => progress.update(
                if status == "paused" {
                    "Paused in LM Studio"
                } else {
                    "Downloading"
                },
                number("downloaded_bytes"),
                number("total_size_bytes"),
            ),
        }
        let job = job.as_deref().context("LM Studio did not report a download job")?;
        if !job.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)) {
            bail!("LM Studio returned an unexpected job id");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        let response = provider
            .authorize(providers::http().get(provider.url(&format!("/api/v1/models/download/status/{job}"))))
            .send()
            .await
            .map_err(|e| providers::connection_error(&provider, e))?;
        if !response.status().is_success() {
            return Err(providers::error_from_response(response).await);
        }
        state = response.json().await?;
    }
}

async fn download_files(repo: String, files: Vec<HfFile>, folder: PathBuf, mut progress: Progress) -> Result<String> {
    tokio::fs::create_dir_all(&folder)
        .await
        .with_context(|| format!("creating {}", folder.display()))?;
    let total: u64 = files.iter().map(|f| f.size).sum();
    let mut finished = 0u64;
    for (index, file) in files.iter().enumerate() {
        let name = huggingface::local_file_name(&file.path)?;
        let label = if files.len() > 1 {
            format!("Downloading part {} of {}", index + 1, files.len())
        } else {
            "Downloading".to_string()
        };
        let url = huggingface::file_url(&repo, &file.path)?;
        download_one(&url, &folder.join(name), file, &mut |done| {
            progress.update(&label, finished + done, total)
        })
        .await?;
        finished += file.size;
    }
    progress.update("Finishing", finished, total);
    Ok(format!("Saved to {}", folder.display()))
}

async fn hash_file(path: &Path, hasher: &mut Sha256) -> Result<()> {
    let mut existing = tokio::fs::File::open(path).await?;
    let mut chunk = vec![0u8; 1024 * 1024];
    loop {
        let n = existing.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        hasher.update(&chunk[..n]);
    }
}

/// True when no checksum was published, or the file on disk has it.
async fn matches_checksum(path: &Path, file: &HfFile) -> Result<bool> {
    let Some(expected) = &file.sha256 else { return Ok(true) };
    let mut hasher = Sha256::new();
    hash_file(path, &mut hasher).await?;
    let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(actual.eq_ignore_ascii_case(expected))
}

/// Resumable download to `<name>.part`, verified against the published checksum.
async fn download_one(url: &str, target: &Path, file: &HfFile, report: &mut (dyn FnMut(u64) + Send)) -> Result<()> {
    if let Ok(meta) = tokio::fs::metadata(target).await {
        if meta.len() == file.size && matches_checksum(target, file).await? {
            return Ok(());
        }
        bail!(
            "{} already exists and is a different file, so it was left alone",
            target.display()
        );
    }
    let mut part_name = target.file_name().context("missing file name")?.to_os_string();
    part_name.push(".part");
    let part = target.with_file_name(part_name);

    let mut have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    if have > file.size {
        have = 0;
    }
    let mut hasher = Sha256::new();
    if have > 0 {
        hash_file(&part, &mut hasher).await?;
    }
    if have < file.size {
        let mut request = huggingface::client().get(url);
        if have > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let response = request.send().await.context("contacting Hugging Face")?;
        let status = response.status();
        if !status.is_success() {
            if status.as_u16() == 401 || status.as_u16() == 403 {
                bail!("This model is gated or private on Hugging Face, so it can't be downloaded here");
            }
            bail!("Hugging Face returned {status}");
        }
        if have > 0 && status != reqwest::StatusCode::PARTIAL_CONTENT {
            have = 0;
            hasher = Sha256::new();
        }
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create(true);
        if have > 0 {
            options.append(true);
        } else {
            options.truncate(true);
        }
        let mut output = options
            .open(&part)
            .await
            .with_context(|| format!("writing {}", part.display()))?;
        let mut stream = response.bytes_stream();
        loop {
            // A stalled connection fails instead of hanging forever.
            let next = tokio::time::timeout(Duration::from_secs(60), stream.next())
                .await
                .map_err(|_| anyhow!("the connection stalled. Start it again to resume."))?;
            let Some(bytes) = next else { break };
            let bytes = bytes.context("the download was interrupted. Start it again to resume.")?;
            have += bytes.len() as u64;
            if have > file.size {
                bail!("The server sent more data than expected");
            }
            output
                .write_all(&bytes)
                .await
                .context("writing to disk (is it full?)")?;
            hasher.update(&bytes);
            report(have);
        }
        output.flush().await?;
    }
    if have != file.size {
        bail!("The download is incomplete. Start it again to resume.");
    }
    if let Some(expected) = &file.sha256 {
        let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&part).await;
            bail!("The file failed its checksum and was deleted. Try again.");
        }
    }
    tokio::fs::rename(&part, target)
        .await
        .context("saving the finished file")?;
    Ok(())
}

#[cfg(test)]
#[path = "downloads_tests.rs"]
mod network_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_model_names() {
        for good in [
            "qwen3:4b",
            "hf.co/unsloth/Qwen3-4B-GGUF:Q4_K_M",
            "openai/gpt-oss-20b",
            "qwen/qwen3.5-9b@q8_0",
        ] {
            assert!(is_valid_model_name(good), "{good}");
        }
        for bad in ["", "--help", "a b", "x;rm", "../x", "/abs"] {
            assert!(!is_valid_model_name(bad), "{bad}");
        }
    }
}
