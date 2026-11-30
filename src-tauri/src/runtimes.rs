//! Finds the local model apps already on this computer and starts their servers.

use crate::providers::{self, Provider};
use crate::settings::ProviderKind;
use crate::util;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Running,
    /// The server answers but wants an API key.
    NeedsKey,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub provider_id: String,
    pub state: State,
    pub installed: bool,
    pub can_start: bool,
    pub version: Option<String>,
}

fn on_path(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

/// The program that starts this kind of server, if it is installed.
fn launcher(kind: ProviderKind) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let exe = |name: &str| {
        if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        }
    };
    match kind {
        ProviderKind::Ollama => on_path("ollama").or_else(|| {
            let mut places = Vec::new();
            if let Some(local) = dirs::data_local_dir() {
                places.push(local.join("Programs").join("Ollama").join(exe("ollama")));
            }
            places.push(PathBuf::from("/usr/local/bin/ollama"));
            places.into_iter().find(|p| p.is_file())
        }),
        ProviderKind::LmStudio => {
            let cli = home.join(".lmstudio").join("bin").join(exe("lms"));
            // The command line tool can outlive an uninstalled app, so check the app too.
            let marker = home
                .join(".lmstudio")
                .join(".internal")
                .join("app-install-location.json");
            let app_present = std::fs::read(marker)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v.get("path").and_then(Value::as_str).map(PathBuf::from))
                .map(|p| p.exists());
            (cli.is_file() && app_present != Some(false)).then_some(cli)
        }
        ProviderKind::Unsloth => {
            let bundled = home.join(".unsloth").join("studio").join("bin").join(exe("unsloth"));
            bundled.is_file().then_some(bundled).or_else(|| on_path("unsloth"))
        }
        ProviderKind::OpenAi => None,
    }
}

fn is_local(base_url: &str) -> bool {
    url::Url::parse(base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .is_some_and(|h| matches!(h.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1"))
}

pub async fn status(provider: &Provider) -> RuntimeStatus {
    let kind = provider.config.kind;
    let path = if kind == ProviderKind::Ollama {
        "/api/version"
    } else {
        "/v1/models"
    };
    let response = provider
        .authorize(providers::http().get(provider.url(path)))
        .timeout(Duration::from_millis(2500))
        .send()
        .await;
    let mut version = None;
    let state = match response {
        Ok(r) if matches!(r.status().as_u16(), 401 | 403) => State::NeedsKey,
        Ok(r) if r.status().is_success() => {
            let body: Option<Value> = r.json().await.ok();
            match (&body, kind) {
                (Some(b), ProviderKind::Ollama) if b.get("version").is_some() => {
                    version = b.get("version").and_then(Value::as_str).map(str::to_string);
                    State::Running
                }
                (Some(b), k) if k != ProviderKind::Ollama && b.get("data").is_some() => State::Running,
                // Something else is using the port.
                _ => State::Stopped,
            }
        }
        _ => State::Stopped,
    };
    let installed = launcher(kind).is_some();
    RuntimeStatus {
        provider_id: provider.config.id.clone(),
        state,
        installed: installed || state != State::Stopped,
        can_start: installed && state == State::Stopped && is_local(&provider.config.base_url),
        version,
    }
}

/// Start the server and wait for it to answer. It keeps running after Opcoda closes.
pub async fn start(provider: &Provider) -> Result<()> {
    if !is_local(&provider.config.base_url) {
        bail!("Only servers on this computer can be started from here");
    }
    let kind = provider.config.kind;
    let program = launcher(kind).with_context(|| format!("{} doesn't seem to be installed", provider.config.name))?;
    let port = url::Url::parse(&provider.config.base_url)?
        .port_or_known_default()
        .context("no port")?;
    let mut command = util::hidden_command(&program);
    match kind {
        ProviderKind::Ollama => {
            command.arg("serve").env("OLLAMA_HOST", format!("127.0.0.1:{port}"));
        }
        ProviderKind::LmStudio => {
            command.args(["server", "start", "--port", &port.to_string()]);
        }
        ProviderKind::Unsloth => {
            command.args(["studio", "-p", &port.to_string(), "--no-cloudflare", "--disable-tools"]);
        }
        ProviderKind::OpenAi => bail!("Start this server yourself"),
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("starting {}", program.display()))?;

    let limit = Duration::from_secs(if kind == ProviderKind::Unsloth { 90 } else { 30 });
    let began = Instant::now();
    while began.elapsed() < limit {
        tokio::time::sleep(Duration::from_millis(700)).await;
        if status(provider).await.state != State::Stopped {
            return Ok(());
        }
        // `lms server start` exits once the server is up; the others must stay alive.
        if let Ok(Some(exit)) = child.try_wait() {
            if !exit.success() {
                bail!(
                    "{} stopped right after starting. Open it directly to see why.",
                    provider.config.name
                );
            }
        }
    }
    bail!(
        "{} did not answer yet. Give it a moment, then refresh.",
        provider.config.name
    )
}
