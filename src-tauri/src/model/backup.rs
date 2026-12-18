//! Full backup: every project, the user's fixture profiles and the machine
//! settings in one JSON file, to move Beamline to another computer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::fixture::FixtureProfile;
use super::fsutil::write_atomic;
use super::library::FixtureLibrary;
use super::project::{Project, same_path};
use super::settings::AppSettings;
use crate::midi::config::MidiConfig;

pub const BACKUP_FORMAT: &str = "beamline-backup";
pub const BACKUP_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// Always `"beamline-backup"`; tells a backup apart from a project bundle.
    pub format: String,
    pub schema_version: u32,
    pub app_version: String,
    /// UTC, e.g. `2026-12-18T19:30:00Z`.
    pub exported_at: String,
    pub settings: AppSettings,
    /// Customized and user-made fixture profiles (stock built-ins ship with the app).
    pub fixtures: Vec<FixtureProfile>,
    pub projects: Vec<BackupProject>,
    /// MIDI controller mapping (`midi.json`); missing in older backups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi: Option<MidiConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupProject {
    /// Folder name on the exporting machine (informational).
    pub id: String,
    /// The project that was open when the backup was made.
    #[serde(default)]
    pub active: bool,
    /// Project without fixture profiles (those are in `Backup::fixtures`).
    pub project: Project,
}

/// What a backup needs from the running engine, copied out so the disk work
/// happens without holding the engine lock.
pub struct BackupSource {
    pub settings: AppSettings,
    /// The library's customized and user-made profiles.
    pub custom_profiles: Vec<FixtureProfile>,
    /// Every profile id the library knows (built-in or user).
    pub known_fixture_ids: BTreeSet<String>,
    pub active_dir: PathBuf,
    /// The open project, including unsaved changes.
    pub active_project: Project,
}

impl BackupSource {
    pub fn new(
        settings: AppSettings,
        library: &FixtureLibrary,
        active_dir: &Path,
        active_project: &Project,
    ) -> Self {
        Self {
            settings,
            custom_profiles: library.custom_profiles(),
            known_fixture_ids: library.profiles().into_iter().map(|p| p.id).collect(),
            active_dir: active_dir.to_path_buf(),
            active_project: active_project.clone(),
        }
    }
}

/// Collects everything into a [`Backup`]. The active project is taken from
/// memory (including unsaved changes); the others are read from disk.
/// Returns the backup and warnings for projects that could not be read.
pub fn build_backup(source: &BackupSource, project_dirs: &[PathBuf]) -> (Backup, Vec<String>) {
    let mut warnings = Vec::new();
    let mut fixtures = source.custom_profiles.clone();
    let mut fixture_ids: BTreeSet<String> = fixtures.iter().map(|f| f.id.clone()).collect();
    let mut projects = Vec::new();

    for dir in project_dirs {
        let id = folder_name(dir);
        let active = same_path(dir, &source.active_dir);
        let mut project = if active {
            source.active_project.clone()
        } else {
            match Project::load_from_dir(dir) {
                Ok(p) => p,
                Err(err) => {
                    warnings.push(format!("Projekt '{id}' übersprungen: {err}"));
                    continue;
                }
            }
        };
        if !active {
            // Profiles still sitting in a legacy project folder that the
            // library has never seen would otherwise be lost.
            for profile in &project.fixtures {
                if !source.known_fixture_ids.contains(&profile.id)
                    && fixture_ids.insert(profile.id.clone())
                {
                    fixtures.push(profile.clone());
                }
            }
        }
        project.fixtures.clear();
        projects.push(BackupProject {
            id,
            active,
            project,
        });
    }

    let backup = Backup {
        format: BACKUP_FORMAT.to_string(),
        schema_version: BACKUP_SCHEMA_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: format_utc(unix_now()),
        settings: source.settings.clone(),
        fixtures,
        projects,
        midi: None,
    };
    (backup, warnings)
}

/// Parses a backup file and checks that it really is one.
pub fn parse_backup(raw: &str) -> Result<Backup, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Keine gültige JSON-Datei: {e}"))?;
    if value.get("format").and_then(|f| f.as_str()) != Some(BACKUP_FORMAT) {
        if value.get("project").is_some() || value.get("meta").is_some() {
            return Err(
                "Das ist ein einzelnes Projekt, kein Komplett-Backup. Bitte über \
                 „JSON importieren“ bei den Projekten laden."
                    .to_string(),
            );
        }
        return Err("Keine Beamline-Backup-Datei.".to_string());
    }
    let version = value
        .get("schemaVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if version > u64::from(BACKUP_SCHEMA_VERSION) {
        return Err(format!(
            "Das Backup stammt von einer neueren Beamline-Version (Format {version}). \
             Bitte Beamline aktualisieren."
        ));
    }
    serde_json::from_value(value).map_err(|e| format!("Backup ist beschädigt: {e}"))
}

#[derive(Debug, Default)]
pub struct RestoreOutcome {
    pub projects_imported: usize,
    /// Projects already present with identical content (not duplicated).
    pub projects_unchanged: usize,
    pub fixtures_imported: usize,
    pub warnings: Vec<String>,
    /// The backup's active project and the folder it now lives in.
    pub active: Option<(Project, PathBuf)>,
}

/// Restores a backup: fixture profiles go into the library (replacing the
/// local version), every project is saved as a new folder under
/// `projects_root` unless an identical project already exists.
/// Settings are left to the caller.
pub fn restore_backup(
    backup: &Backup,
    library: &mut FixtureLibrary,
    existing_dirs: &[PathBuf],
    projects_root: &Path,
) -> RestoreOutcome {
    let mut outcome = RestoreOutcome::default();

    for profile in &backup.fixtures {
        match library.import(profile.clone()) {
            Ok(()) => outcome.fixtures_imported += 1,
            Err(err) => outcome
                .warnings
                .push(format!("Fixture '{}' nicht übernommen: {err}", profile.id)),
        }
    }

    let mut existing: Vec<(PathBuf, serde_json::Value)> = existing_dirs
        .iter()
        .filter_map(|dir| {
            let mut project = Project::load_from_dir(dir).ok()?;
            project.fixtures.clear();
            Some((dir.clone(), serde_json::to_value(&project).ok()?))
        })
        .collect();

    let wanted_active = backup
        .projects
        .iter()
        .position(|p| p.active)
        .unwrap_or(0);

    for (idx, entry) in backup.projects.iter().enumerate() {
        let mut project = entry.project.clone();
        project.fixtures.clear();
        let fingerprint = serde_json::to_value(&project).ok();

        let reused = existing
            .iter()
            .find(|(_, value)| Some(value) == fingerprint.as_ref())
            .map(|(dir, _)| dir.clone());

        let dir = match reused {
            Some(dir) => {
                outcome.projects_unchanged += 1;
                dir
            }
            None => {
                let dir = Project::allocate_project_dir_in(projects_root, &project.meta.name);
                if let Err(err) = project.save_to_dir(&dir) {
                    outcome.warnings.push(format!(
                        "Projekt '{}' konnte nicht gespeichert werden: {err}",
                        project.meta.name
                    ));
                    continue;
                }
                outcome.projects_imported += 1;
                if let Some(value) = fingerprint {
                    existing.push((dir.clone(), value));
                }
                dir
            }
        };

        if idx == wanted_active || outcome.active.is_none() {
            outcome.active = Some((project, dir));
        }
    }

    outcome
}

/// Where exports are written: the Downloads folder, else Documents, else the
/// Beamline data folder.
pub fn export_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::document_dir)
        .unwrap_or_else(Project::data_root)
}

/// `<dir>/<stem>.json`, or `<stem>-2.json`, `<stem>-3.json`, … if taken.
pub fn unique_file_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.json"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|idx| dir.join(format!("{stem}-{idx}.json")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}-{}.json", uuid::Uuid::new_v4())))
}

/// Writes an export file into [`export_dir`] and returns its path.
pub fn write_export(stem: &str, json: &str) -> Result<PathBuf, String> {
    let dir = export_dir();
    let path = unique_file_path(&dir, stem);
    write_atomic(&path, json.as_bytes())
        .map_err(|e| format!("Konnte {} nicht schreiben: {e}", path.display()))?;
    Ok(path)
}

/// Today's date (UTC) as `YYYY-MM-DD`, for file names.
pub fn today_utc() -> String {
    format_utc(unix_now())[..10].to_string()
}

fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Formats Unix seconds as an ISO-8601 UTC timestamp (no external crates).
fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant), valid for the whole Unix era.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::library::builtin_fixtures;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("beamline-{name}-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_utc(1_798_054_245), "2026-12-23T19:30:45Z");
    }

    #[test]
    fn backup_roundtrip_restores_projects_fixtures_and_skips_duplicates() {
        let source_root = temp("backup-src");
        let a_dir = source_root.join("club");
        let b_dir = source_root.join("garten");

        let mut club = Project::default_mvp();
        club.meta.name = "Club".into();
        club.save_to_dir(&a_dir).unwrap();

        let mut garden = Project::empty_stage("Garten".into());
        garden.meta.bpm = 98.0;
        garden.save_to_dir(&b_dir).unwrap();
        // A legacy profile only present in the garden folder.
        let mut legacy = builtin_fixtures()[0].clone();
        legacy.id = "legacy-spot".into();
        fs::create_dir_all(b_dir.join("fixtures")).unwrap();
        fs::write(
            b_dir.join("fixtures").join("legacy-spot.json"),
            serde_json::to_string(&legacy).unwrap(),
        )
        .unwrap();

        let mut library = FixtureLibrary::in_memory();
        let mut custom = builtin_fixtures()[2].clone();
        custom.physical.pan_range_deg = 77.0;
        library.save(custom.clone()).unwrap();

        // Unsaved change in the active project must be in the backup.
        let mut active = club.clone();
        active.meta.bpm = 140.0;
        let mut settings = AppSettings::default();
        settings.output.serial_port = "COM9".into();

        let source = BackupSource::new(settings, &library, &a_dir, &active);
        let (backup, warnings) = build_backup(&source, &[a_dir.clone(), b_dir.clone()]);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(backup.projects.len(), 2);
        assert!(backup.projects[0].active);
        assert_eq!(backup.projects[0].project.meta.bpm, 140.0);
        assert!(backup.projects.iter().all(|p| p.project.fixtures.is_empty()));
        let ids: Vec<&str> = backup.fixtures.iter().map(|f| f.id.as_str()).collect();
        assert!(ids.contains(&custom.id.as_str()));
        assert!(ids.contains(&"legacy-spot"));

        // Through JSON, like a real file.
        let json = serde_json::to_string_pretty(&backup).unwrap();
        let parsed = parse_backup(&json).unwrap();
        assert_eq!(parsed.settings.output.serial_port, "COM9");

        // Restore on a "fresh machine".
        let target_root = temp("backup-dst");
        let mut target_lib = FixtureLibrary::in_memory();
        let outcome = restore_backup(&parsed, &mut target_lib, &[], &target_root);
        assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
        assert_eq!(outcome.projects_imported, 2);
        assert_eq!(outcome.fixtures_imported, 2);
        assert_eq!(target_lib.get(&custom.id).unwrap().physical.pan_range_deg, 77.0);
        assert!(target_lib.contains("legacy-spot"));
        let (active_project, active_dir) = outcome.active.unwrap();
        assert_eq!(active_project.meta.bpm, 140.0);
        assert_eq!(Project::load_from_dir(&active_dir).unwrap().meta.bpm, 140.0);

        // Importing the same backup again does not duplicate projects.
        let dirs: Vec<PathBuf> = fs::read_dir(&target_root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(dirs.len(), 2);
        let again = restore_backup(&parsed, &mut target_lib, &dirs, &target_root);
        assert_eq!(again.projects_imported, 0);
        assert_eq!(again.projects_unchanged, 2);
        assert_eq!(fs::read_dir(&target_root).unwrap().count(), 2);

        let _ = fs::remove_dir_all(&source_root);
        let _ = fs::remove_dir_all(&target_root);
    }

    #[test]
    fn parse_backup_rejects_other_files() {
        assert!(parse_backup("nope").is_err());
        let bundle = Project::default_mvp().export_bundle_json(&[]).unwrap();
        let err = parse_backup(&bundle).unwrap_err();
        assert!(err.contains("einzelnes Projekt"), "{err}");
        let future = format!(r#"{{"format":"{BACKUP_FORMAT}","schemaVersion":99}}"#);
        assert!(parse_backup(&future).unwrap_err().contains("neueren"));
    }

    #[test]
    fn unique_file_path_never_overwrites() {
        let dir = temp("export");
        fs::create_dir_all(&dir).unwrap();
        let first = unique_file_path(&dir, "x");
        fs::write(&first, "1").unwrap();
        let second = unique_file_path(&dir, "x");
        assert_ne!(first, second);
        assert!(second.ends_with("x-2.json"));
        let _ = fs::remove_dir_all(&dir);
    }
}
