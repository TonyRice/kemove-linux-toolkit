use crate::startup;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub login_startup_initialized: bool,
    #[serde(default)]
    pub start_minimized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            login_startup_initialized: false,
            start_minimized: false,
        }
    }
}

pub fn settings_path() -> PathBuf {
    startup::config_home().join("kemove").join("settings.json")
}

pub fn load() -> Settings {
    fs::read_to_string(settings_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("creating {}: {err}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|err| format!("serializing settings: {err}"))?;
    fs::write(&path, format!("{json}\n"))
        .map_err(|err| format!("writing {}: {err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let settings = Settings {
            login_startup_initialized: true,
            start_minimized: true,
        };
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: Settings = serde_json::from_str(&json).unwrap();
        assert!(parsed.login_startup_initialized);
        assert!(parsed.start_minimized);
    }
}
