// SPDX-License-Identifier: GPL-3.0-only

//! Settings persistence — Python `_settings_path`/`_restore_settings`/
//! `_save_settings` (lines 1123–1157). Same paths and JSON keys, so an
//! existing Python-written settings file loads unchanged.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub mo2_instance: String,
    #[serde(default)]
    pub game_path: String,
    #[serde(default)]
    pub extra_path: String,
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub active_only: bool,
}

/// Per-user settings path on Windows and Linux (Python `_settings_path`).
pub fn settings_path() -> PathBuf {
    if cfg!(windows) {
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("AppData").join("Roaming"));
        base.join("VoiceFX Patcher Studio").join("settings.json")
    } else {
        home_dir()
            .join(".config")
            .join("voicefx-patcher-studio")
            .join("settings.json")
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Load settings from `path`; missing file, missing keys, or malformed JSON
/// all fall back to defaults (Python's `data.get(key, default)` behavior).
pub fn load_from(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|err| err.to_string())?;
    std::fs::write(path, text).map_err(|err| err.to_string())
}

pub fn load() -> Settings {
    load_from(&settings_path())
}

pub fn save(settings: &Settings) -> Result<(), String> {
    save_to(&settings_path(), settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        let settings = Settings {
            mo2_instance: "C:/Games/MO2".to_owned(),
            game_path: "D:/Steam/Fallout 4".to_owned(),
            extra_path: String::new(),
            profile: "Default".to_owned(),
            active_only: true,
        };
        save_to(&path, &settings).expect("save");
        assert_eq!(load_from(&path), settings);
    }

    #[test]
    fn loads_python_written_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // Byte-for-byte the shape `json.dumps({...}, indent=2)` produces.
        std::fs::write(
            &path,
            r#"{
  "mo2_instance": "C:/Games/MO2",
  "game_path": "D:/Steam/Fallout 4",
  "extra_path": "",
  "profile": "Default",
  "active_only": false
}"#,
        )
        .unwrap();
        let settings = load_from(&path);
        assert_eq!(settings.mo2_instance, "C:/Games/MO2");
        assert_eq!(settings.profile, "Default");
        assert!(!settings.active_only);
    }

    #[test]
    fn missing_keys_and_files_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"mo2_instance": "X"}"#).unwrap();
        let settings = load_from(&path);
        assert_eq!(settings.mo2_instance, "X");
        assert_eq!(settings.game_path, "");
        assert!(!settings.active_only);
        assert_eq!(
            load_from(&dir.path().join("absent.json")),
            Settings::default()
        );
    }
}
