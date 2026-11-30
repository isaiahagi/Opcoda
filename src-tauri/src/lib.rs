mod agent;
mod browser;
mod commands;
mod conversations;
mod core;
mod dirs_app;
mod downloads;
mod events;
mod huggingface;
mod providers;
mod runtimes;
mod sandbox;
mod secrets;
mod settings;
mod shell;
mod skills;
mod util;

use crate::core::Core;
use events::{AppEvent, EventSink};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager, RunEvent};

/// Sends backend events to the window.
struct WindowSink(tauri::AppHandle);

impl EventSink for WindowSink {
    fn emit(&self, event: AppEvent) {
        let _ = self.0.emit("app-event", event);
    }
}

pub fn run() {
    let app = tauri::Builder::default()
        // Two copies would overwrite each other's chats, so focus the first one instead.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dirs = dirs_app::AppDirs::resolve(app.path().app_data_dir()?);
            let sink = Arc::new(WindowSink(app.handle().clone()));
            let core = tauri::async_runtime::block_on(async { Core::new(dirs, sink) })?;
            app.manage(core);
            // The window starts hidden to avoid a white flash. Show it even if the page fails.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(4)).await;
                if let Some(window) = handle.get_webview_window("main") {
                    let _ = window.show();
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_settings,
            commands::set_api_key,
            commands::scan_providers,
            commands::start_runtime,
            commands::delete_model,
            commands::download_ollama,
            commands::download_lmstudio,
            commands::download_files,
            commands::cancel_download,
            commands::dismiss_download,
            commands::search_models,
            commands::model_files,
            commands::get_conversation,
            commands::create_conversation,
            commands::delete_conversation,
            commands::rename_conversation,
            commands::configure_conversation,
            commands::send_message,
            commands::retry_message,
            commands::stop_run,
            commands::resolve_approval,
            commands::list_files,
            commands::preview_file,
            commands::undo_change,
            commands::open_folder,
            commands::save_skill,
            commands::delete_skill,
            commands::import_skill,
            commands::browser_view,
            commands::browser_open,
            commands::browser_input,
            commands::browser_close,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Opcoda");

    app.run(|handle, event| {
        // Close the model's browser and stop any running work before leaving.
        if let RunEvent::Exit = event {
            if let Some(core) = handle.try_state::<Arc<Core>>() {
                let core = core.inner().clone();
                tauri::async_runtime::block_on(async move {
                    let _ = tokio::time::timeout(Duration::from_secs(8), core.shutdown()).await;
                });
            }
        }
    });
}
