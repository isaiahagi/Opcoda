//! Where Opcoda keeps its files.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppDirs {
    pub data: PathBuf,
    /// The sandbox folder new chats start in until the user picks another one.
    pub default_sandbox: PathBuf,
}

impl AppDirs {
    /// `OPCODA_DATA_DIR` keeps everything in one folder, which is handy for portable use and tests.
    pub fn resolve(platform_data_dir: PathBuf) -> Self {
        if let Some(custom) = std::env::var_os("OPCODA_DATA_DIR").filter(|v| !v.is_empty()) {
            let data = PathBuf::from(custom);
            return Self {
                default_sandbox: data.join("sandbox"),
                data,
            };
        }
        let documents = dirs::document_dir().unwrap_or_else(|| platform_data_dir.clone());
        Self {
            default_sandbox: documents.join("Opcoda Sandbox"),
            data: platform_data_dir,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data.join("settings.json")
    }
    pub fn skills_file(&self) -> PathBuf {
        self.data.join("skills.json")
    }
    pub fn conversations(&self) -> PathBuf {
        self.data.join("conversations")
    }
    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }
    pub fn browser_profile(&self) -> PathBuf {
        self.data.join("browser-profile")
    }
}
