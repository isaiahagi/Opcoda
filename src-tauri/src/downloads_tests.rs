//! Download behavior against a small local server, so nothing is fetched from the internet.

use super::*;
use crate::settings::{ProviderConfig, ProviderKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Silent;

impl EventSink for Silent {
    fn emit(&self, _: AppEvent) {}
}

/// Serve requests with `answer(request_head) -> (status line, body)`.
async fn serve(answer: impl Fn(&str) -> (&'static str, Vec<u8>) + Send + Sync + 'static) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = socket.read(&mut chunk).await.unwrap_or(0);
                request.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&request);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length: usize = text
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse().ok())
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
            let (status, body) = answer(&String::from_utf8_lossy(&request));
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(&body).await;
            let _ = socket.shutdown().await;
        }
    });
    address
}

fn model_bytes() -> Vec<u8> {
    (0..200_000u32).map(|i| (i % 251) as u8).collect()
}

fn described(bytes: &[u8]) -> HfFile {
    let sha256 = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    HfFile {
        path: "m.gguf".into(),
        size: bytes.len() as u64,
        sha256: Some(sha256),
    }
}

/// A server that honors `Range: bytes=N-`.
async fn ranged() -> String {
    serve(|request| {
        let data = model_bytes();
        let from = request.lines().find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("range: bytes=")
                .map(|v| v.trim_end_matches('-').parse::<usize>().unwrap())
        });
        match from {
            Some(from) => ("206 Partial Content", data[from..].to_vec()),
            None => ("200 OK", data),
        }
    })
    .await
}

#[tokio::test]
async fn downloads_verifies_and_resumes() {
    let url = ranged().await;
    let dir = tempfile::tempdir().unwrap();
    let data = model_bytes();
    let file = described(&data);
    let target = dir.path().join("m.gguf");

    // Half a file from an earlier attempt is completed, not restarted.
    std::fs::write(dir.path().join("m.gguf.part"), &data[..90_000]).unwrap();
    let mut seen = Vec::new();
    download_one(&url, &target, &file, &mut |n| seen.push(n)).await.unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), data);
    assert!(seen.first().is_some_and(|n| *n > 90_000), "did not resume");
    assert!(!dir.path().join("m.gguf.part").exists());

    // Already there: nothing to do.
    download_one(&url, &target, &file, &mut |_| panic!("downloaded again"))
        .await
        .unwrap();
}

#[tokio::test]
async fn restarts_when_the_server_ignores_ranges() {
    let url = serve(|_| ("200 OK", model_bytes())).await;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("m.gguf");
    std::fs::write(dir.path().join("m.gguf.part"), vec![9u8; 500]).unwrap();
    download_one(&url, &target, &described(&model_bytes()), &mut |_| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), model_bytes());
}

#[tokio::test]
async fn rejects_bad_checksums_and_never_overwrites() {
    let url = serve(|_| ("200 OK", vec![0u8; 200_000])).await;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("m.gguf");
    let file = described(&model_bytes());
    let error = download_one(&url, &target, &file, &mut |_| {}).await.unwrap_err();
    assert!(error.to_string().contains("checksum"), "{error}");
    assert!(!target.exists() && !dir.path().join("m.gguf.part").exists());

    std::fs::write(&target, "mine").unwrap();
    assert!(download_one(&url, &target, &file, &mut |_| {}).await.is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "mine");
}

fn provider(kind: ProviderKind, base_url: String) -> Provider {
    Provider {
        config: ProviderConfig {
            id: "p".into(),
            kind,
            name: "Test".into(),
            base_url,
            enabled: true,
        },
        api_key: None,
    }
}

async fn finished(manager: &DownloadManager, id: &str) -> Download {
    for _ in 0..200 {
        let download = manager.list().into_iter().find(|d| d.id == id).unwrap();
        if download.status != DownloadStatus::Downloading {
            return download;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("download never finished");
}

#[tokio::test]
async fn follows_an_ollama_pull() {
    let url = serve(|request| {
        let lines = if request.contains("\"bad:1\"") {
            "{\"status\":\"pulling manifest\"}\n{\"error\":\"model not found\"}\n"
        } else {
            "{\"status\":\"pulling manifest\"}\n{\"status\":\"pulling abc\",\"digest\":\"a\",\"total\":100,\"completed\":100}\n{\"status\":\"success\"}\n"
        };
        ("200 OK", lines.as_bytes().to_vec())
    })
    .await;
    let manager = DownloadManager::new(Arc::new(Silent));
    let good = manager
        .start_ollama(provider(ProviderKind::Ollama, url.clone()), "good:1".into())
        .unwrap();
    assert_eq!(finished(&manager, &good.id).await.status, DownloadStatus::Completed);
    let bad = manager
        .start_ollama(provider(ProviderKind::Ollama, url), "bad:1".into())
        .unwrap();
    let bad = finished(&manager, &bad.id).await;
    assert_eq!(bad.status, DownloadStatus::Failed);
    assert!(bad.message.contains("model not found"), "{}", bad.message);
    manager.dismiss(&bad.id);
    assert_eq!(manager.list().len(), 1);
}

#[tokio::test]
async fn follows_an_lm_studio_job() {
    let url = serve(|request| {
        let body = if request.starts_with("POST /api/v1/models/download ") {
            r#"{"job_id":"job_1","status":"downloading","total_size_bytes":10}"#
        } else if request.starts_with("GET /api/v1/models/download/status/job_1 ") {
            r#"{"job_id":"job_1","status":"completed","total_size_bytes":10,"downloaded_bytes":10}"#
        } else {
            r#"{"status":"failed"}"#
        };
        ("200 OK", body.as_bytes().to_vec())
    })
    .await;
    let manager = DownloadManager::new(Arc::new(Silent));
    let job = manager
        .start_lmstudio(provider(ProviderKind::LmStudio, url), "openai/gpt-oss-20b".into())
        .unwrap();
    assert_eq!(finished(&manager, &job.id).await.status, DownloadStatus::Completed);
}
