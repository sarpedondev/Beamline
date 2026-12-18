use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::fixture::FixtureProfile;
use super::fsutil::write_atomic;
use super::library::builtin_fixtures;
use super::patch::PatchEntry;
use super::state::{AbstractFixtureState, EffectLayer, MibConfig, StageConfig};

pub const PROJECT_SCHEMA_VERSION: u32 = 1;

const DEFAULT_RIG_JSON: &str = include_str!("../../presets/default-rig.json");
/// The previous demo rig (incl. BC-6), kept as a stable fixture for tests.
#[cfg(test)]
const DEMO_RIG_JSON: &str = include_str!("../../presets/demo-rig.json");

/// Pre-library projects kept a copy of every profile in this sub-folder.
const LEGACY_FIXTURES_DIR: &str = "fixtures";
/// After migration into the fixture library the old copies are kept here as a backup.
const LEGACY_FIXTURES_BACKUP_DIR: &str = "fixtures-legacy";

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
    #[serde(default)]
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
struct VersionedLooks {
    schema_version: u32,
    looks: BTreeMap<String, AbstractFixtureState>,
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
    /// Ids of embedded profiles that were customized or user-made on the
    /// exporting machine; those replace the importer's version. Other embedded
    /// profiles are only adopted when the importer does not know the id.
    #[serde(default)]
    pub custom_fixture_ids: Vec<String>,
}

/// A project read from a `.beamline.json` bundle.
#[derive(Debug, Clone)]
pub struct ImportedBundle {
    /// `project.fixtures` holds the profiles embedded in the bundle.
    pub project: Project,
    pub custom_fixture_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub meta: ProjectMeta,
    /// Runtime view of the fixture library. Not stored in the project folder;
    /// in exported bundles it carries the profiles the patch uses.
    #[serde(default)]
    pub fixtures: Vec<FixtureProfile>,
    pub patch: Vec<PatchEntry>,
    pub stage: StageConfig,
    pub effects: Vec<EffectLayer>,
    pub shows: Vec<ShowPhase>,
    /// Saved start look per patch id (pan/tilt, color, dimmer, zoom, pattern).
    /// Patch entries without an entry get the type-based default look.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<String, AbstractFixtureState>,
}

impl Project {
    /// The bundled default rig (`src-tauri/presets/default-rig.json`), with
    /// the built-in fixture profiles attached.
    pub fn default_mvp() -> Self {
        let mut project: Project = serde_json::from_str(DEFAULT_RIG_JSON)
            .expect("bundled default-rig.json is a valid project");
        project.fixtures = builtin_fixtures();
        project
    }

    /// Test-only rig with every built-in fixture patched, independent of
    /// whatever the shipped default rig looks like.
    #[cfg(test)]
    pub fn demo_rig() -> Self {
        let mut project: Project =
            serde_json::from_str(DEMO_RIG_JSON).expect("demo-rig.json is a valid project");
        project.fixtures = builtin_fixtures();
        project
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
        Self::allocate_project_dir_in(&Self::projects_root(), name)
    }

    /// Allocate a unique `<root>/<slug>` folder that does not exist yet.
    pub fn allocate_project_dir_in(root: &Path, name: &str) -> PathBuf {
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

    /// All project folders: `default-project` (if saved or active), every
    /// `projects/*` folder with a `project.json`, and the active folder.
    pub fn project_dirs(active_dir: &Path) -> Vec<PathBuf> {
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
        dirs_to_scan
    }

    /// List all saved projects across `default-project` and `projects/*`, marking the active one.
    pub fn list_projects(active_dir: &Path, active_project: &Project) -> Vec<ProjectSummary> {
        let mut summaries = Vec::new();
        for dir in Self::project_dirs(active_dir) {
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
    /// Only the fixture profiles used by the patch are included;
    /// `custom_fixture_ids` names the library's customized / user profiles.
    pub fn export_bundle_json(&self, custom_fixture_ids: &[String]) -> Result<String, ProjectError> {
        let mut project = self.clone();
        project
            .fixtures
            .retain(|f| self.patch.iter().any(|p| p.fixture_id == f.id));
        let custom_fixture_ids = project
            .fixtures
            .iter()
            .filter(|f| custom_fixture_ids.contains(&f.id))
            .map(|f| f.id.clone())
            .collect();
        let bundle = ProjectBundle {
            schema_version: PROJECT_SCHEMA_VERSION,
            project,
            custom_fixture_ids,
        };
        Ok(serde_json::to_string_pretty(&bundle)?)
    }

    /// Import a project from either a wrapped `ProjectBundle` JSON or a raw `Project` JSON.
    /// Embedded fixture profiles stay in `project.fixtures` until the caller
    /// hands them to the fixture library.
    pub fn import_bundle_json(raw: &str) -> Result<ImportedBundle, ProjectError> {
        Ok(match serde_json::from_str::<ProjectBundle>(raw) {
            Ok(bundle) => ImportedBundle {
                project: bundle.project,
                custom_fixture_ids: bundle.custom_fixture_ids,
            },
            Err(_) => ImportedBundle {
                project: serde_json::from_str::<Project>(raw)?,
                custom_fixture_ids: Vec::new(),
            },
        })
    }

    /// Save the project as clean, readable JSON files inside a project folder.
    /// Fixture profiles live in the shared fixture library, not in the project.
    pub fn save_to_dir(&self, dir: &Path) -> Result<(), ProjectError> {
        fs::create_dir_all(dir)?;
        retire_legacy_fixtures_dir(dir)?;

        write_json(&dir.join("project.json"), &self.meta)?;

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

        write_json(
            &dir.join("looks.json"),
            &VersionedLooks {
                schema_version: PROJECT_SCHEMA_VERSION,
                looks: self.looks.clone(),
            },
        )?;

        Ok(())
    }

    /// Load a project from a folder containing JSON files. Profiles found in a
    /// legacy `fixtures/` sub-folder are returned in `fixtures` so the caller
    /// can migrate them into the fixture library.
    pub fn load_from_dir(dir: &Path) -> Result<Self, ProjectError> {
        let meta: ProjectMeta = read_json(&dir.join("project.json"))?;

        let mut fixtures = Vec::new();
        let fixtures_dir = dir.join(LEGACY_FIXTURES_DIR);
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

        // Optional (older projects have none); a broken file must not block
        // loading the project, it only costs the saved start looks.
        let looks_path = dir.join("looks.json");
        let looks = if looks_path.is_file() {
            match read_json::<VersionedLooks>(&looks_path) {
                Ok(v) => v.looks,
                Err(err) => {
                    eprintln!("Beamline: ignoring {}: {err}", looks_path.display());
                    BTreeMap::new()
                }
            }
        } else {
            BTreeMap::new()
        };

        Ok(Self {
            meta,
            fixtures,
            patch: patch.items,
            stage: stage.stage,
            effects: effects.items,
            shows: shows.items,
            looks,
        })
    }
}

/// Moves a pre-library `fixtures/` folder aside once the project is saved in
/// the new format (its profiles were adopted by the library on load).
fn retire_legacy_fixtures_dir(dir: &Path) -> Result<(), ProjectError> {
    let legacy = dir.join(LEGACY_FIXTURES_DIR);
    if !legacy.is_dir() {
        return Ok(());
    }
    let backup = dir.join(LEGACY_FIXTURES_BACKUP_DIR);
    if backup.exists() {
        fs::remove_dir_all(&legacy)?;
    } else {
        fs::rename(&legacy, &backup)?;
    }
    Ok(())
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
    write_atomic(path, pretty.as_bytes())?;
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
        for project in [Project::default_mvp(), Project::demo_rig()] {
            let conflicts = validate_patch(&project.patch, &project.fixtures);
            assert!(conflicts.is_empty(), "Unexpected patch conflicts: {:?}", conflicts);
        }
        let project = Project::default_mvp();
        assert_eq!(project.fixtures.len(), 6);
        assert_eq!(project.patch.len(), 11);

        let tmp = std::env::temp_dir().join(format!("beamline-test-{}", uuid::Uuid::new_v4()));
        project.save_to_dir(&tmp).unwrap();
        let loaded = Project::load_from_dir(&tmp).unwrap();
        assert_eq!(loaded.meta.name, project.meta.name);
        assert!(loaded.fixtures.is_empty(), "profiles live in the library, not the project");
        assert!(!tmp.join(LEGACY_FIXTURES_DIR).exists());
        assert_eq!(loaded.patch.len(), 11);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn looks_roundtrip_and_tolerate_missing_or_broken_files() {
        let tmp = std::env::temp_dir().join(format!("beamline-test-{}", uuid::Uuid::new_v4()));
        let mut project = Project::default_mvp();
        let id = project.patch[1].id.clone();
        project.looks.insert(
            id.clone(),
            AbstractFixtureState {
                pan_deg: 42.0,
                tilt_deg: -60.0,
                ..AbstractFixtureState::default()
            },
        );
        project.save_to_dir(&tmp).unwrap();
        let loaded = Project::load_from_dir(&tmp).unwrap();
        assert_eq!(loaded.looks[&id].pan_deg, 42.0);
        assert_eq!(loaded.looks[&id].tilt_deg, -60.0);

        // Hand-edited partial entry: missing keys use defaults.
        fs::write(
            tmp.join("looks.json"),
            format!(r#"{{"schemaVersion":1,"looks":{{"{id}":{{"panDeg":10}}}}}}"#),
        )
        .unwrap();
        let partial = Project::load_from_dir(&tmp).unwrap();
        assert_eq!(partial.looks[&id].pan_deg, 10.0);
        assert_eq!(partial.looks[&id].tilt_deg, AbstractFixtureState::default().tilt_deg);

        // Broken or missing looks.json still loads the project.
        fs::write(tmp.join("looks.json"), "{ kaputt").unwrap();
        assert!(Project::load_from_dir(&tmp).unwrap().looks.is_empty());
        fs::remove_file(tmp.join("looks.json")).unwrap();
        assert!(Project::load_from_dir(&tmp).unwrap().looks.is_empty());

        // Looks travel inside bundles.
        let bundle = project.export_bundle_json(&[]).unwrap();
        assert_eq!(Project::import_bundle_json(&bundle).unwrap().project.looks[&id].pan_deg, 42.0);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn legacy_fixture_folder_is_read_then_retired_on_save() {
        let tmp = std::env::temp_dir().join(format!("beamline-test-{}", uuid::Uuid::new_v4()));
        let project = Project::default_mvp();
        project.save_to_dir(&tmp).unwrap();
        let legacy = tmp.join(LEGACY_FIXTURES_DIR);
        fs::create_dir_all(&legacy).unwrap();
        write_json(&legacy.join("x.json"), &project.fixtures[0]).unwrap();

        let loaded = Project::load_from_dir(&tmp).unwrap();
        assert_eq!(loaded.fixtures.len(), 1);

        loaded.save_to_dir(&tmp).unwrap();
        assert!(!legacy.exists());
        assert!(tmp.join(LEGACY_FIXTURES_BACKUP_DIR).join("x.json").is_file());
        assert!(Project::load_from_dir(&tmp).unwrap().fixtures.is_empty());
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

        let project = Project::demo_rig();
        let custom = vec![project.fixtures[2].id.clone(), "not-patched".to_string()];
        let json = project.export_bundle_json(&custom).unwrap();
        let imported = Project::import_bundle_json(&json).unwrap();
        assert_eq!(imported.project.meta.name, project.meta.name);
        assert_eq!(imported.project.patch.len(), project.patch.len());
        // Every built-in is patched in the demo rig, so all six travel along.
        assert_eq!(imported.project.fixtures.len(), 6);
        assert_eq!(imported.custom_fixture_ids, vec![project.fixtures[2].id.clone()]);

        let empty_json = Project::empty_stage("Leer".into()).export_bundle_json(&custom).unwrap();
        let empty = Project::import_bundle_json(&empty_json).unwrap();
        assert!(empty.project.fixtures.is_empty());
        assert!(empty.custom_fixture_ids.is_empty());

        // Bundles from older versions have no customFixtureIds; raw projects work too.
        let raw = serde_json::to_string(&project).unwrap();
        let from_raw = Project::import_bundle_json(&raw).unwrap();
        assert!(from_raw.custom_fixture_ids.is_empty());
        assert_eq!(from_raw.project.patch.len(), project.patch.len());
    }
}

