use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::fixture::FixtureProfile;
use super::patch::PatchEntry;
use super::state::{EffectKind, EffectLayer, MibConfig, StageConfig};

pub const PROJECT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("I/O-Fehler: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON-Fehler: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMeta {
    pub schema_version: u32,
    pub name: String,
    pub bpm: f32,
    pub mib: MibConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowPhase {
    pub id: String,
    pub name: String,
    pub effect_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionedList<T> {
    schema_version: u32,
    items: Vec<T>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionedStage {
    schema_version: u32,
    stage: StageConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub meta: ProjectMeta,
    pub fixtures: Vec<FixtureProfile>,
    pub patch: Vec<PatchEntry>,
    pub stage: StageConfig,
    pub effects: Vec<EffectLayer>,
    pub shows: Vec<ShowPhase>,
}

impl Project {
    /// Default MVP project: one 16-bit Moving Head hanging on the back truss with ready-to-toggle effects.
    pub fn default_mvp() -> Self {
        let mh = FixtureProfile::default_moving_head();
        let mode_name = mh.modes[0].name.clone();
        let fixture_id = mh.id.clone();

        Self {
            meta: ProjectMeta {
                schema_version: PROJECT_SCHEMA_VERSION,
                name: "Beamline Studio".to_string(),
                bpm: 124.0,
                mib: MibConfig::default(),
            },
            fixtures: vec![mh],
            patch: vec![PatchEntry {
                id: "mh-1".to_string(),
                name: "MH Spot 01".to_string(),
                fixture_id,
                mode_name,
                universe: 1,
                address: 1,
                position: [0.0, 4.2, -1.8],
                rotation: [180.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["moving-heads".to_string(), "back-truss".to_string()],
            }],
            stage: StageConfig::default(),
            effects: vec![
                EffectLayer {
                    id: "fx-circle".to_string(),
                    name: "Pan/Tilt Circle".to_string(),
                    kind: EffectKind::PanTiltCircle,
                    enabled: false,
                    target_groups: vec![],
                    speed_cycles_per_beat: 0.125,
                    size: 28.0,
                    mix: 1.0,
                    phase_spread_deg: 90.0,
                    priority: 10,
                },
                EffectLayer {
                    id: "fx-fig8".to_string(),
                    name: "Figure-8 Sweep".to_string(),
                    kind: EffectKind::PanTiltFigure8,
                    enabled: false,
                    target_groups: vec![],
                    speed_cycles_per_beat: 0.125,
                    size: 32.0,
                    mix: 1.0,
                    phase_spread_deg: 90.0,
                    priority: 15,
                },
                EffectLayer {
                    id: "fx-pulse".to_string(),
                    name: "Dimmer Pulse".to_string(),
                    kind: EffectKind::DimmerPulse,
                    enabled: false,
                    target_groups: vec![],
                    speed_cycles_per_beat: 0.5,
                    size: 0.75,
                    mix: 1.0,
                    phase_spread_deg: 60.0,
                    priority: 20,
                },
                EffectLayer {
                    id: "fx-rainbow".to_string(),
                    name: "Color Rainbow".to_string(),
                    kind: EffectKind::ColorRainbow,
                    enabled: false,
                    target_groups: vec![],
                    speed_cycles_per_beat: 0.0625,
                    size: 1.0,
                    mix: 1.0,
                    phase_spread_deg: 45.0,
                    priority: 25,
                },
                EffectLayer {
                    id: "fx-strobe".to_string(),
                    name: "Strobe Burst".to_string(),
                    kind: EffectKind::Strobe,
                    enabled: false,
                    target_groups: vec![],
                    speed_cycles_per_beat: 1.0,
                    size: 10.0,
                    mix: 1.0,
                    phase_spread_deg: 0.0,
                    priority: 30,
                },
            ],
            shows: vec![
                ShowPhase {
                    id: "phase-chill".to_string(),
                    name: "Intro / Ambient".to_string(),
                    effect_ids: vec!["fx-circle".to_string()],
                },
                ShowPhase {
                    id: "phase-drop".to_string(),
                    name: "Drop / Peak".to_string(),
                    effect_ids: vec!["fx-fig8".to_string(), "fx-pulse".to_string()],
                },
            ],
        }
    }

    pub fn default_directory() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("beamline")
            .join("default-project")
    }

    /// Save the project as clean, readable JSON files inside a project folder.
    pub fn save_to_dir(&self, dir: &Path) -> Result<(), ProjectError> {
        let fixtures_dir = dir.join("fixtures");
        fs::create_dir_all(&fixtures_dir)?;

        write_json(&dir.join("project.json"), &self.meta)?;

        for fixture in &self.fixtures {
            let file_name = format!("{}.json", fixture.id);
            write_json(&fixtures_dir.join(file_name), fixture)?;
        }

        write_json(
            &dir.join("patch.json"),
            &VersionedList {
                schema_version: PROJECT_SCHEMA_VERSION,
                items: self.patch.clone(),
            },
        )?;

        write_json(
            &dir.join("stage.json"),
            &VersionedStage {
                schema_version: PROJECT_SCHEMA_VERSION,
                stage: self.stage.clone(),
            },
        )?;

        write_json(
            &dir.join("effects.json"),
            &VersionedList {
                schema_version: PROJECT_SCHEMA_VERSION,
                items: self.effects.clone(),
            },
        )?;

        write_json(
            &dir.join("shows.json"),
            &VersionedList {
                schema_version: PROJECT_SCHEMA_VERSION,
                items: self.shows.clone(),
            },
        )?;

        Ok(())
    }

    /// Load a project from a folder containing JSON files.
    pub fn load_from_dir(dir: &Path) -> Result<Self, ProjectError> {
        let meta: ProjectMeta = read_json(&dir.join("project.json"))?;

        let mut fixtures = Vec::new();
        let fixtures_dir = dir.join("fixtures");
        if fixtures_dir.is_dir() {
            let mut paths: Vec<PathBuf> = fs::read_dir(&fixtures_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                .collect();
            paths.sort();
            for p in paths {
                fixtures.push(read_json(&p)?);
            }
        }

        let patch: VersionedList<PatchEntry> = read_json(&dir.join("patch.json"))?;
        let stage: VersionedStage = read_json(&dir.join("stage.json"))?;
        let effects: VersionedList<EffectLayer> = read_json(&dir.join("effects.json"))?;
        let shows: VersionedList<ShowPhase> = read_json(&dir.join("shows.json"))?;

        Ok(Self {
            meta,
            fixtures,
            patch: patch.items,
            stage: stage.stage,
            effects: effects.items,
            shows: shows.items,
        })
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), ProjectError> {
    let pretty = serde_json::to_string_pretty(value)?;
    fs::write(path, pretty)?;
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, ProjectError> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_project_directory() {
        let tmp = std::env::temp_dir().join(format!("beamline-test-{}", uuid::Uuid::new_v4()));
        let project = Project::default_mvp();
        project.save_to_dir(&tmp).unwrap();
        let loaded = Project::load_from_dir(&tmp).unwrap();
        assert_eq!(loaded.meta.name, project.meta.name);
        assert_eq!(loaded.fixtures.len(), 1);
        assert_eq!(loaded.patch.len(), 1);
        assert_eq!(loaded.effects.len(), project.effects.len());
        let _ = fs::remove_dir_all(&tmp);
    }
}
