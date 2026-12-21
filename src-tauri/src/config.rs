//! User settings, stored as JSON in the app data folder. The API key is not stored here.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_MODEL: &str = "gemini-flash-lite-latest";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Hotkey in GNOME format, for example `<Control><Alt>g`. Empty means not set.
    pub hotkey: String,
    /// Hotkey as shown to the user, for example `Ctrl+Alt+G`.
    pub hotkey_label: String,
    pub model: String,
    /// Start TypeWell when the user logs in.
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { hotkey: String::new(), hotkey_label: String::new(), model: DEFAULT_MODEL.into(), autostart: true }
    }
}

pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("Could not save settings: {e}"))
}
