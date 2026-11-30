//! User settings: profile, appearance, model instructions, providers, sandbox and browser.

use crate::util;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Ollama,
    LmStudio,
    Unsloth,
    OpenAi,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRef {
    pub provider_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub name: String,
    /// A small `data:image/...` URL.
    pub avatar: Option<String>,
    pub about: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    #[default]
    Dark,
    System,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Instructions {
    pub global: String,
    /// Keyed by `providerId/model`.
    pub per_model: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Generation {
    pub temperature: f32,
    /// Context window requested from Ollama and used to trim long chats.
    pub context_length: u32,
    /// How many model turns one message may take before Opcoda pauses.
    pub max_steps: u32,
}

impl Default for Generation {
    fn default() -> Self {
        Self {
            temperature: 0.4,
            context_length: 8192,
            max_steps: 25,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// The model can only touch files inside the chosen folder.
    #[default]
    Folder,
    /// The model can touch any file your Windows account can.
    Computer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalMode {
    /// Ask before anything changes.
    #[default]
    Ask,
    /// File edits inside the working folder happen automatically.
    Edits,
    /// Never ask.
    Full,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolToggles {
    pub files: bool,
    pub terminal: bool,
    pub browser: bool,
    pub skills: bool,
}

impl Default for ToolToggles {
    fn default() -> Self {
        Self {
            files: true,
            terminal: true,
            browser: true,
            skills: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SandboxSettings {
    /// Empty means the built-in "Opcoda Sandbox" folder.
    pub default_folder: String,
    pub default_scope: Scope,
    pub default_approval: ApprovalMode,
    pub default_tools: ToolToggles,
    pub command_timeout_secs: u32,
}

impl Default for SandboxSettings {
    fn default() -> Self {
        Self {
            default_folder: String::new(),
            default_scope: Scope::Folder,
            default_approval: ApprovalMode::Ask,
            default_tools: ToolToggles::default(),
            command_timeout_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Bing,
    Google,
    Brave,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrowserSettings {
    /// Run without a separate window; the in-app panel shows what the model sees.
    pub headless: bool,
    /// Path to a Chromium based browser. Empty means find Edge, Chrome or Brave.
    pub executable: String,
    pub search_engine: SearchEngine,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            headless: true,
            executable: String::new(),
            search_engine: SearchEngine::DuckDuckGo,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub profile: Profile,
    pub theme: Theme,
    pub instructions: Instructions,
    pub generation: Generation,
    pub providers: Vec<ProviderConfig>,
    pub default_model: Option<ModelRef>,
    pub sandbox: SandboxSettings,
    pub browser: BrowserSettings,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            theme: Theme::Dark,
            instructions: Instructions::default(),
            generation: Generation::default(),
            providers: builtin_providers(),
            default_model: None,
            sandbox: SandboxSettings::default(),
            browser: BrowserSettings::default(),
            onboarded: false,
        }
    }
}

fn yes() -> bool {
    true
}

pub fn builtin_providers() -> Vec<ProviderConfig> {
    let p = |id: &str, kind, name: &str, url: &str| ProviderConfig {
        id: id.into(),
        kind,
        name: name.into(),
        base_url: url.into(),
        enabled: true,
    };
    vec![
        p("ollama", ProviderKind::Ollama, "Ollama", "http://127.0.0.1:11434"),
        p("lmstudio", ProviderKind::LmStudio, "LM Studio", "http://127.0.0.1:1234"),
        p(
            "unsloth",
            ProviderKind::Unsloth,
            "Unsloth Studio",
            "http://127.0.0.1:8888",
        ),
    ]
}

/// Accept `http://host:port`, with or without a trailing `/v1` or `/api`.
pub fn normalize_base_url(raw: &str) -> Result<String> {
    let mut s = raw.trim().trim_end_matches('/').to_string();
    if s.is_empty() {
        bail!("The server address is empty");
    }
    if !s.contains("://") {
        s = format!("http://{s}");
    }
    let parsed = url::Url::parse(&s).map_err(|_| anyhow::anyhow!("\"{raw}\" is not a valid address"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        bail!("Server addresses must start with http:// or https://");
    }
    for suffix in ["/v1", "/api"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.to_string();
        }
    }
    Ok(s)
}

impl Settings {
    /// Clamp numbers, restore built-in providers and reject malformed values.
    pub fn sanitize(mut self) -> Result<Self> {
        self.generation.temperature = self.generation.temperature.clamp(0.0, 2.0);
        self.generation.context_length = self.generation.context_length.clamp(2048, 262_144);
        self.generation.max_steps = self.generation.max_steps.clamp(1, 100);
        self.sandbox.command_timeout_secs = self.sandbox.command_timeout_secs.clamp(5, 600);
        self.profile.name = util::truncate_end(self.profile.name.trim(), 60);
        if let Some(avatar) = &self.profile.avatar {
            if !avatar.starts_with("data:image/") || avatar.len() > 600_000 {
                bail!("The profile picture must be an image under 400 KB");
            }
        }
        for provider in &mut self.providers {
            provider.base_url = normalize_base_url(&provider.base_url)?;
            if !util::is_valid_id(&provider.id) {
                bail!("Invalid provider id");
            }
        }
        let mut seen = std::collections::HashSet::new();
        self.providers.retain(|p| seen.insert(p.id.clone()));
        for builtin in builtin_providers() {
            match self.providers.iter_mut().find(|p| p.id == builtin.id) {
                Some(existing) => existing.kind = builtin.kind,
                None => self.providers.push(builtin),
            }
        }
        self.instructions.per_model.retain(|_, v| !v.trim().is_empty());
        Ok(self)
    }
}

pub struct SettingsStore {
    path: PathBuf,
    inner: RwLock<Settings>,
    /// Set when the saved file could not be read, so the UI can say so.
    pub load_warning: Option<String>,
}

impl SettingsStore {
    pub fn load(path: PathBuf) -> Self {
        let (settings, load_warning) = match util::read_json::<Settings>(&path) {
            Ok(Some(s)) => match s.sanitize() {
                Ok(s) => (s, None),
                Err(e) => (Settings::default(), Some(format!("Settings were reset: {e:#}"))),
            },
            Ok(None) => (Settings::default(), None),
            Err(e) => (Settings::default(), Some(format!("Settings were reset: {e:#}"))),
        };
        Self {
            path,
            inner: RwLock::new(settings),
            load_warning,
        }
    }

    pub fn get(&self) -> Settings {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn replace(&self, next: Settings) -> Result<Settings> {
        let next = next.sanitize()?;
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        util::write_json_atomic(&self.path, &next)?;
        *guard = next.clone();
        Ok(next)
    }

    pub fn provider(&self, id: &str) -> Option<ProviderConfig> {
        self.get().providers.into_iter().find(|p| p.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_addresses() {
        assert_eq!(
            normalize_base_url("localhost:1234/v1/").unwrap(),
            "http://localhost:1234"
        );
        assert_eq!(
            normalize_base_url("http://127.0.0.1:11434/api").unwrap(),
            "http://127.0.0.1:11434"
        );
        assert!(normalize_base_url("file:///c:/x").is_err());
        assert!(normalize_base_url("  ").is_err());
    }

    #[test]
    fn restores_builtins_and_clamps() {
        let mut s = Settings {
            providers: vec![],
            ..Settings::default()
        };
        s.generation.max_steps = 9999;
        let s = s.sanitize().unwrap();
        assert_eq!(s.providers.len(), 3);
        assert_eq!(s.generation.max_steps, 100);
    }

    #[test]
    fn old_files_load_with_defaults() {
        let s: Settings = serde_json::from_str(r#"{"profile":{"name":"Sam"}}"#).unwrap();
        assert_eq!(s.profile.name, "Sam");
        assert_eq!(s.generation.context_length, 8192);
    }
}
