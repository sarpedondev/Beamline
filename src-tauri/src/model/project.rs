use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::fixture::FixtureProfile;
use super::library::builtin_fixtures;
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
    /// Complete 12-fixture rig matching the user's real hardware setup in Universe 1 (Ch 1–112).
    pub fn default_mvp() -> Self {
        let fixtures = builtin_fixtures();

        let patch = vec![
            // 2x Eurolite LED TMH-6 (13ch 16-bit: Ch 1-13 & Ch 14-26)
            PatchEntry {
                id: "tmh6-1".to_string(),
                name: "TMH-6 L".to_string(),
                fixture_id: "eurolite-led-tmh-6".to_string(),
                mode_name: "13ch 16-bit".to_string(),
                universe: 1,
                address: 1,
                position: [-2.6, 4.2, -1.8],
                rotation: [180.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["moving-heads".into(), "tmh-6".into(), "truss".into()],
            },
            PatchEntry {
                id: "tmh6-2".to_string(),
                name: "TMH-6 R".to_string(),
                fixture_id: "eurolite-led-tmh-6".to_string(),
                mode_name: "13ch 16-bit".to_string(),
                universe: 1,
                address: 14,
                position: [2.6, 4.2, -1.8],
                rotation: [180.0, 0.0, 0.0],
                pan_invert: true,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["moving-heads".into(), "tmh-6".into(), "truss".into()],
            },
            // 2x PURElight MUVY SpotOne (12ch 16-bit: Ch 27-38 & Ch 39-50)
            PatchEntry {
                id: "muvy-1".to_string(),
                name: "MUVY Spot L".to_string(),
                fixture_id: "purelight-muvy-spot-one".to_string(),
                mode_name: "12ch 16-bit (2022)".to_string(),
                universe: 1,
                address: 27,
                position: [-1.1, 4.2, -1.8],
                rotation: [180.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["moving-heads".into(), "muvy-spot".into(), "truss".into()],
            },
            PatchEntry {
                id: "muvy-2".to_string(),
                name: "MUVY Spot R".to_string(),
                fixture_id: "purelight-muvy-spot-one".to_string(),
                mode_name: "12ch 16-bit (2022)".to_string(),
                universe: 1,
                address: 39,
                position: [1.1, 4.2, -1.8],
                rotation: [180.0, 0.0, 0.0],
                pan_invert: true,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["moving-heads".into(), "muvy-spot".into(), "truss".into()],
            },
            // 1x Laserworld EL-230RGB MK2 (9ch: Ch 51-59)
            PatchEntry {
                id: "laser-1".to_string(),
                name: "EL-230RGB MK2".to_string(),
                fixture_id: "laserworld-el-230rgb-mk2".to_string(),
                mode_name: "9ch DMX (MK2)".to_string(),
                universe: 1,
                address: 51,
                position: [0.0, 4.18, -1.7],
                rotation: [108.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["laser".into(), "truss".into()],
            },
            // 1x Eurolite LED BC-6 Strahleneffekt (9ch: Ch 60-68)
            PatchEntry {
                id: "bc6-1".to_string(),
                name: "LED BC-6".to_string(),
                fixture_id: "eurolite-led-bc-6".to_string(),
                mode_name: "9ch DMX".to_string(),
                universe: 1,
                address: 60,
                position: [0.0, 4.46, -1.8],
                rotation: [135.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["beam-effect".into(), "truss".into()],
            },
            // 2x lightmaXX LED NANO PAR 12x1W RGBW (8ch: Ch 69-76 & Ch 77-84)
            PatchEntry {
                id: "nanopar-1".to_string(),
                name: "NANO PAR L".to_string(),
                fixture_id: "lightmaxx-led-nano-par-12x1w".to_string(),
                mode_name: "8ch RGBW".to_string(),
                universe: 1,
                address: 69,
                position: [-3.5, 4.2, -1.8],
                rotation: [155.0, 0.0, -10.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["pars".into(), "nanopar".into(), "truss".into()],
            },
            PatchEntry {
                id: "nanopar-2".to_string(),
                name: "NANO PAR R".to_string(),
                fixture_id: "lightmaxx-led-nano-par-12x1w".to_string(),
                mode_name: "8ch RGBW".to_string(),
                universe: 1,
                address: 77,
                position: [3.5, 4.2, -1.8],
                rotation: [155.0, 0.0, 10.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["pars".into(), "nanopar".into(), "truss".into()],
            },
            // 4x Vymaksras LED PAR OEM (7ch RGB: Ch 85-91, 92-98, 99-105, 106-112)
            PatchEntry {
                id: "vymaksras-1".to_string(),
                name: "Vymaksras 1".to_string(),
                fixture_id: "vymaksras-led-par-oem".to_string(),
                mode_name: "7ch RGB (A001 OEM)".to_string(),
                universe: 1,
                address: 85,
                position: [-3.2, 0.14, -2.5],
                rotation: [18.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["pars".into(), "vymaksras".into(), "floor".into()],
            },
            PatchEntry {
                id: "vymaksras-2".to_string(),
                name: "Vymaksras 2".to_string(),
                fixture_id: "vymaksras-led-par-oem".to_string(),
                mode_name: "7ch RGB (A001 OEM)".to_string(),
                universe: 1,
                address: 92,
                position: [-1.1, 0.14, -2.5],
                rotation: [18.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["pars".into(), "vymaksras".into(), "floor".into()],
            },
            PatchEntry {
                id: "vymaksras-3".to_string(),
                name: "Vymaksras 3".to_string(),
                fixture_id: "vymaksras-led-par-oem".to_string(),
                mode_name: "7ch RGB (A001 OEM)".to_string(),
                universe: 1,
                address: 99,
                position: [1.1, 0.14, -2.5],
                rotation: [18.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["pars".into(), "vymaksras".into(), "floor".into()],
            },
            PatchEntry {
                id: "vymaksras-4".to_string(),
                name: "Vymaksras 4".to_string(),
                fixture_id: "vymaksras-led-par-oem".to_string(),
                mode_name: "7ch RGB (A001 OEM)".to_string(),
                universe: 1,
                address: 106,
                position: [3.2, 0.14, -2.5],
                rotation: [18.0, 0.0, 0.0],
                pan_invert: false,
                tilt_invert: false,
                pan_offset_deg: 0.0,
                tilt_offset_deg: 0.0,
                groups: vec!["pars".into(), "vymaksras".into(), "floor".into()],
            },
        ];

        Self {
            meta: ProjectMeta {
                schema_version: PROJECT_SCHEMA_VERSION,
                name: "Beamline Rig".to_string(),
                bpm: 124.0,
                mib: MibConfig::default(),
            },
            fixtures,
            patch,
            stage: StageConfig::default(),
            effects: vec![
                EffectLayer {
                    id: "fx-circle".to_string(),
                    name: "Pan/Tilt Circle".to_string(),
                    kind: EffectKind::PanTiltCircle,
                    enabled: false,
                    target_groups: vec!["moving-heads".to_string()],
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
                    target_groups: vec!["moving-heads".to_string()],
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
                    phase_spread_deg: 45.0,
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
                    phase_spread_deg: 35.0,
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
                    effect_ids: vec![
                        "fx-fig8".to_string(),
                        "fx-pulse".to_string(),
                        "fx-rainbow".to_string(),
                    ],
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

    /// Ensure all built-in fixture profiles exist in this project's library.
    pub fn ensure_builtin_fixtures(&mut self) {
        for builtin in builtin_fixtures() {
            if !self.fixtures.iter().any(|f| f.id == builtin.id) {
                self.fixtures.push(builtin);
            }
        }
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

        let mut project = Self {
            meta,
            fixtures,
            patch: patch.items,
            stage: stage.stage,
            effects: effects.items,
            shows: shows.items,
        };
        project.ensure_builtin_fixtures();
        Ok(project)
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
    use crate::model::patch::validate_patch;

    #[test]
    fn default_rig_has_no_patch_conflicts_and_roundtrips() {
        let project = Project::default_mvp();
        assert_eq!(project.fixtures.len(), 6);
        assert_eq!(project.patch.len(), 12);
        let conflicts = validate_patch(&project.patch, &project.fixtures);
        assert!(conflicts.is_empty(), "Unexpected patch conflicts: {:?}", conflicts);

        let tmp = std::env::temp_dir().join(format!("beamline-test-{}", uuid::Uuid::new_v4()));
        project.save_to_dir(&tmp).unwrap();
        let loaded = Project::load_from_dir(&tmp).unwrap();
        assert_eq!(loaded.meta.name, project.meta.name);
        assert_eq!(loaded.fixtures.len(), 6);
        assert_eq!(loaded.patch.len(), 12);
        let _ = fs::remove_dir_all(&tmp);
    }
}
