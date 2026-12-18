//! Machine-wide settings that are not part of a project, stored as
//! `<data dir>/beamline/settings.json`. Every field has a default, so the file
//! can be edited by hand and missing keys are filled in.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::fsutil::write_atomic;
use super::project::Project;
use crate::dmx::output::OutputConfig;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub schema_version: u32,
    /// DMX output (protocol, IP / serial port, universe, enabled).
    pub output: OutputConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            output: OutputConfig::default(),
        }
    }
}

impl AppSettings {
    pub fn default_path() -> PathBuf {
        Project::data_root().join(SETTINGS_FILE)
    }

    /// Reads the settings file. A missing file gives the defaults; an
    /// unreadable one is kept as `settings.json.broken` and replaced by the
    /// defaults, so a typo never stops Beamline from starting.
    pub fn load_from(path: &Path) -> Self {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(_) => return Self::default(),
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(settings) => settings,
            Err(err) => {
                eprintln!("Beamline: {} is invalid ({err}), using defaults", path.display());
                let mut backup = path.as_os_str().to_owned();
                backup.push(".broken");
                let _ = fs::rename(path, PathBuf::from(backup));
                Self::default()
            }
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let mut settings = self.clone();
        settings.schema_version = SETTINGS_SCHEMA_VERSION;
        let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
        write_atomic(path, (json + "\n").as_bytes())
            .map_err(|e| format!("Einstellungen speichern: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dmx::output::OutputProtocol;

    #[test]
    fn settings_roundtrip_and_tolerate_partial_or_broken_files() {
        let dir = std::env::temp_dir().join(format!("beamline-settings-{}", uuid::Uuid::new_v4()));
        let path = dir.join(SETTINGS_FILE);

        // Missing file -> defaults.
        let defaults = AppSettings::load_from(&path);
        assert!(!defaults.output.enabled);

        let mut settings = AppSettings::default();
        settings.output.protocol = OutputProtocol::OpenDmx;
        settings.output.serial_port = "COM7".into();
        settings.output.enabled = true;
        settings.save_to(&path).unwrap();
        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded.output.protocol, OutputProtocol::OpenDmx);
        assert_eq!(loaded.output.serial_port, "COM7");
        assert!(loaded.output.enabled);

        // Hand-edited file with only a few keys.
        fs::write(&path, r#"{ "output": { "protocol": "artNet", "targetHost": "10.0.0.5" } }"#)
            .unwrap();
        let partial = AppSettings::load_from(&path);
        assert_eq!(partial.output.protocol, OutputProtocol::ArtNet);
        assert_eq!(partial.output.target_host, "10.0.0.5");
        assert_eq!(partial.output.universe, 1);
        assert!(!partial.output.enabled);

        // Broken file -> defaults, original kept aside.
        fs::write(&path, "{ not json").unwrap();
        let broken = AppSettings::load_from(&path);
        assert!(!broken.output.enabled);
        assert!(dir.join("settings.json.broken").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
