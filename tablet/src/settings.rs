//! What the app remembers between starts, and where it keeps its files.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The server connected to last, as it was typed.
    pub server: String,
}

impl Settings {
    /// The saved settings, or the defaults if there are none or they are damaged.
    pub fn load(folder: &Path) -> Self {
        std::fs::read_to_string(folder.join("settings.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        let new = folder.join("settings.json.new");
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(new, folder.join("settings.json"))
    }
}

/// `$DEATHS_DOOR_DATA`, or `~/.local/share/deaths-door`: saved games and settings.
pub fn data_folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("DEATHS_DOOR_DATA") {
        return folder.into();
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")))
        .unwrap_or_default()
        .join("deaths-door")
}
