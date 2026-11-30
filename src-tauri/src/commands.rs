//! The only things the window can ask the backend to do. There is deliberately no command
//! that writes files or runs programs on the window's say-so: actions happen inside a model
//! run, behind the approval rules.

use crate::agent::approval::{ApprovalRequest, Decision};
use crate::browser::{BrowserView, UserInput};
use crate::conversations::{Conversation, Summary};
use crate::core::Core;
use crate::downloads::Download;
use crate::huggingface::{self, HfFile, HfModel, HfVariant};
use crate::providers::{self, ModelInfo};
use crate::runtimes::{self, RuntimeStatus};
use crate::sandbox::{self, ops};
use crate::secrets;
use crate::settings::{ApprovalMode, ModelRef, ProviderKind, Scope, Settings, ToolToggles};
use crate::skills::Skill;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;
use tauri_plugin_opener::OpenerExt;

type App<'a> = State<'a, Arc<Core>>;
type Reply<T> = Result<T, String>;

fn fail(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    settings: Settings,
    conversations: Vec<Summary>,
    skills: Vec<Skill>,
    downloads: Vec<Download>,
    running: Vec<String>,
    approvals: Vec<ApprovalRequest>,
    default_folder: String,
    data_folder: String,
    keys: Vec<String>,
    total_memory_bytes: u64,
    version: String,
    warning: Option<String>,
}

fn providers_with_keys(settings: &Settings) -> Vec<String> {
    settings
        .providers
        .iter()
        .filter(|p| secrets::get_api_key(&p.id).is_some())
        .map(|p| p.id.clone())
        .collect()
}

#[tauri::command]
pub async fn bootstrap(core: App<'_>) -> Reply<Bootstrap> {
    let settings = core.settings.get();
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    Ok(Bootstrap {
        keys: providers_with_keys(&settings),
        settings,
        conversations: core.conversations.list(),
        skills: core.skills.list(),
        downloads: core.downloads.list(),
        running: core.running(),
        approvals: core.approvals.pending(),
        default_folder: core.default_folder().map_err(fail)?.to_string_lossy().into_owned(),
        data_folder: core.dirs.data.to_string_lossy().into_owned(),
        total_memory_bytes: system.total_memory(),
        version: env!("CARGO_PKG_VERSION").into(),
        warning: core.settings.load_warning.clone(),
    })
}

// ---- settings ---------------------------------------------------------------------------

#[tauri::command]
pub async fn save_settings(core: App<'_>, settings: Settings) -> Reply<Settings> {
    let before = core.settings.get();
    let saved = core.settings.replace(settings).map_err(fail)?;
    // Keys belong to a provider; drop them when it is removed or pointed somewhere else.
    for old in &before.providers {
        let moved = saved
            .providers
            .iter()
            .find(|p| p.id == old.id)
            .is_none_or(|p| p.base_url != old.base_url);
        if moved {
            let _ = secrets::set_api_key(&old.id, "");
        }
    }
    Ok(saved)
}

/// Store or clear a server's API key. Keys are never sent back to the window.
#[tauri::command]
pub async fn set_api_key(core: App<'_>, provider_id: String, key: String) -> Reply<Vec<String>> {
    core.settings.provider(&provider_id).ok_or("Unknown server")?;
    secrets::set_api_key(&provider_id, &key).map_err(fail)?;
    Ok(providers_with_keys(&core.settings.get()))
}

// ---- models -----------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModels {
    status: RuntimeStatus,
    models: Vec<ModelInfo>,
    error: Option<String>,
}

#[tauri::command]
pub async fn scan_providers(core: App<'_>) -> Reply<Vec<ProviderModels>> {
    let providers: Vec<_> = core
        .settings
        .get()
        .providers
        .into_iter()
        .filter(|p| p.enabled)
        .filter_map(|p| core.provider(&p.id).ok())
        .collect();
    let scans = providers.iter().map(|provider| async move {
        let status = runtimes::status(provider).await;
        let (models, error) = match status.state {
            runtimes::State::Stopped => (Vec::new(), None),
            _ => match provider.list_models().await {
                Ok(models) => (models, None),
                Err(e) => (Vec::new(), Some(fail(e))),
            },
        };
        ProviderModels { status, models, error }
    });
    Ok(futures_util::future::join_all(scans).await)
}

#[tauri::command]
pub async fn start_runtime(core: App<'_>, provider_id: String) -> Reply<()> {
    let provider = core.provider(&provider_id).map_err(fail)?;
    runtimes::start(&provider).await.map_err(fail)
}

#[tauri::command]
pub async fn delete_model(core: App<'_>, provider_id: String, model: String) -> Reply<()> {
    let provider = core.provider(&provider_id).map_err(fail)?;
    if provider.config.kind != ProviderKind::Ollama {
        return Err("Remove this model from the app that manages it".into());
    }
    let response = provider
        .authorize(providers::http().delete(provider.url("/api/delete")))
        .json(&json!({ "model": model }))
        .send()
        .await
        .map_err(|e| fail(providers::connection_error(&provider, e)))?;
    if !response.status().is_success() {
        return Err(fail(providers::error_from_response(response).await));
    }
    Ok(())
}

// ---- downloads --------------------------------------------------------------------------

#[tauri::command]
pub async fn download_ollama(core: App<'_>, model: String) -> Reply<Download> {
    let provider = core.provider("ollama").map_err(fail)?;
    core.downloads
        .start_ollama(provider, model.trim().to_string())
        .map_err(fail)
}

#[tauri::command]
pub async fn download_lmstudio(core: App<'_>, model: String) -> Reply<Download> {
    let provider = core.provider("lmstudio").map_err(fail)?;
    core.downloads
        .start_lmstudio(provider, model.trim().to_string())
        .map_err(fail)
}

#[derive(Deserialize)]
#[serde(tag = "to", rename_all = "camelCase")]
pub enum Destination {
    /// LM Studio picks up files placed in its models folder.
    LmStudio,
    Folder {
        path: String,
    },
}

#[tauri::command]
pub async fn download_files(
    core: App<'_>,
    repo: String,
    name: String,
    files: Vec<HfFile>,
    destination: Destination,
) -> Reply<Download> {
    if !huggingface::is_valid_repo(&repo) {
        return Err("Invalid repository name".into());
    }
    let folder = match destination {
        Destination::LmStudio => {
            let (owner, model) = repo.split_once('/').ok_or("Invalid repository name")?;
            dirs::home_dir()
                .ok_or("Your user folder could not be found")?
                .join(".lmstudio")
                .join("models")
                .join(owner)
                .join(model)
        }
        Destination::Folder { path } => {
            let path = PathBuf::from(path);
            if !path.is_absolute() || !path.is_dir() {
                return Err("Choose an existing folder".into());
            }
            path
        }
    };
    core.downloads.start_files(repo, name, files, folder).map_err(fail)
}

#[tauri::command]
pub async fn cancel_download(core: App<'_>, id: String) -> Reply<()> {
    core.downloads.cancel(&id);
    Ok(())
}

#[tauri::command]
pub async fn dismiss_download(core: App<'_>, id: String) -> Reply<()> {
    core.downloads.dismiss(&id);
    Ok(())
}

#[tauri::command]
pub async fn search_models(query: String) -> Reply<Vec<HfModel>> {
    huggingface::search(&query).await.map_err(fail)
}

#[tauri::command]
pub async fn model_files(repo: String) -> Reply<Vec<HfVariant>> {
    huggingface::variants(&repo).await.map_err(fail)
}

// ---- chats ------------------------------------------------------------------------------

#[tauri::command]
pub async fn get_conversation(core: App<'_>, id: String) -> Reply<Conversation> {
    core.conversations.get(&id).map_err(fail)
}

#[tauri::command]
pub async fn create_conversation(core: App<'_>) -> Reply<Conversation> {
    core.create_conversation().map_err(fail)
}

#[tauri::command]
pub async fn delete_conversation(core: App<'_>, id: String) -> Reply<()> {
    core.delete_conversation(&id).map_err(fail)
}

#[tauri::command]
pub async fn rename_conversation(core: App<'_>, id: String, title: String) -> Reply<Summary> {
    let title = crate::util::truncate_end(title.trim(), 80);
    if title.is_empty() {
        return Err("The name is empty".into());
    }
    core.conversations
        .update(&id, |c| c.title = title)
        .map(|c| c.summary())
        .map_err(fail)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConfig {
    model: Option<ModelRef>,
    scope: Option<Scope>,
    folder: Option<String>,
    approval: Option<ApprovalMode>,
    tools: Option<ToolToggles>,
}

#[tauri::command]
pub async fn configure_conversation(core: App<'_>, id: String, config: ChatConfig) -> Reply<Conversation> {
    if let Some(folder) = &config.folder {
        if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
            return Err("That folder doesn't exist".into());
        }
    }
    let permissions_changed = config.scope.is_some() || config.folder.is_some() || config.approval.is_some();
    let updated = core
        .conversations
        .update(&id, |c| {
            if let Some(model) = config.model {
                c.model = Some(model);
            }
            if let Some(scope) = config.scope {
                c.workspace.scope = scope;
            }
            if let Some(folder) = config.folder {
                c.workspace.folder = folder;
            }
            if let Some(approval) = config.approval {
                c.approval = approval;
            }
            if let Some(tools) = config.tools {
                c.tools = tools;
            }
        })
        .map_err(fail)?;
    if permissions_changed {
        core.approvals.forget(&id);
    }
    Ok(updated)
}

#[tauri::command]
pub async fn send_message(core: App<'_>, id: String, text: String) -> Reply<()> {
    core.inner().send_message(&id, &text).map_err(fail)
}

#[tauri::command]
pub async fn retry_message(core: App<'_>, id: String) -> Reply<()> {
    core.inner().retry(&id).map_err(fail)
}

#[tauri::command]
pub async fn stop_run(core: App<'_>, id: String) -> Reply<()> {
    core.stop_run(&id);
    Ok(())
}

#[tauri::command]
pub async fn resolve_approval(core: App<'_>, request_id: String, decision: Decision) -> Reply<bool> {
    Ok(core.approvals.resolve(&request_id, decision))
}

// ---- the working folder ------------------------------------------------------------------

#[tauri::command]
pub async fn list_files(core: App<'_>, id: String, path: String) -> Reply<Vec<ops::Entry>> {
    let conversation = core.conversations.get(&id).map_err(fail)?;
    let sandbox = core.sandbox_for(&conversation).map_err(fail)?;
    ops::entries(&sandbox, &path).map_err(fail)
}

#[tauri::command]
pub async fn preview_file(core: App<'_>, id: String, path: String) -> Reply<ops::Preview> {
    let conversation = core.conversations.get(&id).map_err(fail)?;
    let sandbox = core.sandbox_for(&conversation).map_err(fail)?;
    ops::preview(&sandbox, &path).map_err(fail)
}

#[tauri::command]
pub async fn undo_change(core: App<'_>, id: String, change_id: String) -> Reply<Conversation> {
    if core.is_running(&id) {
        return Err("Wait for the model to finish, or stop it, before undoing".into());
    }
    let conversation = core.conversations.get(&id).map_err(fail)?;
    let change = conversation
        .changes
        .iter()
        .find(|c| c.id == change_id)
        .ok_or("That change no longer exists")?;
    let sandbox = core.sandbox_for(&conversation).map_err(fail)?;
    sandbox::undo(change, &core.backups_for(&id), &sandbox).map_err(fail)?;
    core.conversations
        .update(&id, |c| {
            if let Some(change) = c.changes.iter_mut().find(|c| c.id == change_id) {
                change.undone = true;
            }
        })
        .map_err(fail)
}

/// Show the chat's working folder in the file manager.
#[tauri::command]
pub async fn open_folder(app: tauri::AppHandle, core: App<'_>, id: String) -> Reply<()> {
    let conversation = core.conversations.get(&id).map_err(fail)?;
    let folder = PathBuf::from(&conversation.workspace.folder);
    if !folder.is_dir() {
        return Err("That folder doesn't exist anymore".into());
    }
    app.opener()
        .open_path(folder.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

// ---- skills -----------------------------------------------------------------------------

#[tauri::command]
pub async fn save_skill(core: App<'_>, skill: Skill) -> Reply<Vec<Skill>> {
    core.skills.save(skill).map_err(fail)?;
    Ok(core.skills.list())
}

#[tauri::command]
pub async fn delete_skill(core: App<'_>, id: String) -> Reply<Vec<Skill>> {
    core.skills.delete(&id).map_err(fail)?;
    Ok(core.skills.list())
}

#[tauri::command]
pub async fn import_skill(core: App<'_>, path: String) -> Reply<Vec<Skill>> {
    let path = PathBuf::from(path);
    let markdown = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("txt"));
    if !markdown {
        return Err("Choose a .md or .txt file".into());
    }
    core.skills.import(&path).map_err(fail)?;
    Ok(core.skills.list())
}

// ---- browser ----------------------------------------------------------------------------

#[tauri::command]
pub async fn browser_view(core: App<'_>) -> Reply<Option<BrowserView>> {
    core.browser.view().await.map_err(fail)
}

#[tauri::command]
pub async fn browser_open(core: App<'_>, address: String) -> Reply<()> {
    let settings = core.settings.get().browser;
    core.browser.user_navigate(&settings, &address).await.map_err(fail)
}

#[tauri::command]
pub async fn browser_input(core: App<'_>, input: UserInput) -> Reply<()> {
    core.browser.user_input(input).await.map_err(fail)
}

#[tauri::command]
pub async fn browser_close(core: App<'_>) -> Reply<()> {
    core.browser.close().await;
    Ok(())
}
