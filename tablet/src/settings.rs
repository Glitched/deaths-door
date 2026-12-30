//! What the app remembers between starts, and where it keeps its files.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The server connected to last, as it was typed.
    pub server: String,
}

const FILE: &str = "settings.json";

impl Settings {
    /// The saved settings, or the defaults if there are none or they are damaged.
    pub fn load(folder: &Path) -> Self {
        load(folder, FILE).unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        save(folder, FILE, self)
    }
}

/// What was saved in a file of the app's folder. `None` if it is damaged.
pub fn load<T: DeserializeOwned>(folder: &Path, file: &str) -> Option<T> {
    let text = std::fs::read_to_string(folder.join(file)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Replace a file of the app's folder in one go, so it is never half written.
pub fn save(folder: &Path, file: &str, what: &impl Serialize) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let new = folder.join(format!("{file}.new"));
    std::fs::write(&new, serde_json::to_string_pretty(what)?)?;
    std::fs::rename(new, folder.join(file))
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
