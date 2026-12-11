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
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub directory: String,
    pub fixture_count: usize,
    pub bpm: f32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectBundle {
    pub schema_version: u32,
    pub project: Project,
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

    pub fn data_root() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("beamline")
    }

    pub fn projects_root() -> PathBuf {
        Self::data_root().join("projects")
    }

    pub fn default_directory() -> PathBuf {
        Self::data_root().join("default-project")
    }

    /// Returns the last active project directory if it still exists, otherwise `default_directory()`.
    pub fn last_project_dir() -> PathBuf {
        let marker = Self::data_root().join("last_project.txt");
        if let Ok(raw) = fs::read_to_string(&marker) {
            let candidate = PathBuf::from(raw.trim());
            if candidate.join("project.json").is_file() {
                return candidate;
            }
        }
        Self::default_directory()
    }

    /// Persist the path of the active project so Beamline reopens it on next launch.
    pub fn remember_last_project(dir: &Path) {
        let root = Self::data_root();
        let _ = fs::create_dir_all(&root);
        let _ = fs::write(root.join("last_project.txt"), dir.to_string_lossy().as_bytes());
    }

    /// Create an empty venue project with all built-in fixtures ready to patch.
    pub fn empty_stage(name: String) -> Self {
        let mut base = Self::default_mvp();
        base.meta.name = if name.trim().is_empty() {
            "Neues Projekt".to_string()
        } else {
            name.trim().to_string()
        };
        base.patch.clear();
        base
    }

    /// Allocate a unique project folder under `projects/<slug>`.
    pub fn allocate_project_dir(name: &str) -> PathBuf {
        let root = Self::projects_root();
        let slug = slugify_project_id(name);
        let first = root.join(&slug);
        if !first.exists() {
            return first;
        }
        for idx in 2..1000 {
            let candidate = root.join(format!("{slug}-{idx}"));
            if !candidate.exists() {
                return candidate;
            }
        }
        root.join(format!("{slug}-{}", uuid::Uuid::new_v4()))
    }

    /// List all saved projects across `default-project` and `projects/*`, marking the active one.
    pub fn list_projects(active_dir: &Path, active_project: &Project) -> Vec<ProjectSummary> {
        let mut dirs_to_scan: Vec<PathBuf> = Vec::new();

        let default_dir = Self::default_directory();
        if default_dir.join("project.json").is_file() || same_path(&default_dir, active_dir) {
            dirs_to_scan.push(default_dir);
        }

        let projects_root = Self::projects_root();
        if let Ok(entries) = fs::read_dir(&projects_root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("project.json").is_file() {
                    if !dirs_to_scan.iter().any(|existing| same_path(existing, &p)) {
                        dirs_to_scan.push(p);
                    }
                }
            }
        }

        if !dirs_to_scan.iter().any(|existing| same_path(existing, active_dir)) {
            dirs_to_scan.push(active_dir.to_path_buf());
        }

        let mut summaries = Vec::new();
        for dir in dirs_to_scan {
            let is_active = same_path(&dir, active_dir);
            let id = dir
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "project".to_string());

            if is_active {
                summaries.push(ProjectSummary {
                    id,
                    name: active_project.meta.name.clone(),
                    directory: dir.to_string_lossy().to_string(),
                    fixture_count: active_project.patch.len(),
                    bpm: active_project.meta.bpm,
                    is_active: true,
                });
                continue;
            }

            if let Ok(meta) = read_json::<ProjectMeta>(&dir.join("project.json")) {
                let fixture_count = read_json::<VersionedList<PatchEntry>>(&dir.join("patch.json"))
                    .map(|list| list.items.len())
                    .unwrap_or(0);
                summaries.push(ProjectSummary {
                    id,
                    name: meta.name,
                    directory: dir.to_string_lossy().to_string(),
                    fixture_count,
                    bpm: meta.bpm,
                    is_active: false,
                });
            }
        }

        summaries.sort_by(|a, b| {
            b.is_active
                .cmp(&a.is_active)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        summaries
    }

    /// Export the entire project into a single portable `.beamline.json` string.
    pub fn export_bundle_json(&self) -> Result<String, ProjectError> {
        let bundle = ProjectBundle {
            schema_version: PROJECT_SCHEMA_VERSION,
            project: self.clone(),
        };
        Ok(serde_json::to_string_pretty(&bundle)?)
    }

    /// Import a project from either a wrapped `ProjectBundle` JSON or a raw `Project` JSON.
    pub fn import_bundle_json(raw: &str) -> Result<Self, ProjectError> {
        let mut project = match serde_json::from_str::<ProjectBundle>(raw) {
            Ok(bundle) => bundle.project,
            Err(_) => serde_json::from_str::<Project>(raw)?,
        };
        project.ensure_builtin_fixtures();
        Ok(project)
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

pub fn slugify_project_id(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "project".to_string()
    } else {
        trimmed
    }
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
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

    #[test]
    fn bundle_export_import_and_slugify_work() {
        assert_eq!(slugify_project_id("  Club Keller 2026! "), "club-keller-2026");
        assert_eq!(slugify_project_id("!!!"), "project");

        let empty = Project::empty_stage("Mein Club".into());
        assert_eq!(empty.meta.name, "Mein Club");
        assert!(empty.patch.is_empty());
        assert_eq!(empty.fixtures.len(), 6);

        let project = Project::default_mvp();
        let json = project.export_bundle_json().unwrap();
        let imported = Project::import_bundle_json(&json).unwrap();
        assert_eq!(imported.meta.name, project.meta.name);
        assert_eq!(imported.patch.len(), project.patch.len());
    }
}
