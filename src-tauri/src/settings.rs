//! App settings (mirrors upstream gschema keys where they exist).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Path of the shared GNOME Authenticator-compatible DB. None = not chosen yet (first run).
    pub db_path: Option<PathBuf>,
    /// "system" | "light" | "dark"
    pub theme: String,
    /// upstream `auto-lock` (default false)
    pub auto_lock: bool,
    /// upstream `auto-lock-timeout`, minutes (default 5)
    pub auto_lock_timeout: u32,
    /// upstream `download-favicons` (default true)
    pub download_favicons: bool,
    /// First-run wizard completed.
    pub onboarded: bool,
    /// User acknowledged the two-writers HOTP warning for a shared DB.
    pub shared_db_warning_ack: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            db_path: None,
            theme: "system".into(),
            auto_lock: false,
            auto_lock_timeout: 5,
            download_favicons: true,
            onboarded: false,
            shared_db_warning_ack: false,
        }
    }
}

impl Settings {
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
}
