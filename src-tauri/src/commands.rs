use std::path::PathBuf;

use serde::Serialize;
use tauri::State;
use tauri::ipc::Response;

use crate::dmx::open_dmx::SerialPortSummary;
use crate::dmx::output::OutputConfig;
use crate::engine::{DmxTestConfig, EngineHandle, EngineSnapshot, GroupUpdate};
use crate::midi::config::{MidiConfig, mpd218_preset};
use crate::midi::service::{MidiHandle, MidiStatus};
use crate::model::backup::{self, BackupSource, build_backup, parse_backup, restore_backup};
use crate::model::fixture::FixtureProfile;
use crate::model::library::is_builtin;
use crate::model::ofl::import_ofl_json;
use crate::model::patch::PatchEntry;
use crate::model::project::{Project, ShowPhase, slugify_project_id};
use crate::model::settings::AppSettings;
use crate::model::state::{
    AbstractFixtureState, EffectLayer, FixtureOverride, LivePerformanceState, MibConfig,
    StageConfig,
};

#[tauri::command]
pub fn get_engine_snapshot(engine: State<'_, EngineHandle>) -> EngineSnapshot {
    engine.snapshot()
}

/// Binary DMX frame polling endpoint (zero JSON overhead).
#[tauri::command]
pub fn get_dmx_frame(engine: State<'_, EngineHandle>) -> Response {
    Response::new(engine.serialize_binary_dmx_frame())
}

#[tauri::command]
pub fn set_blackout(engine: State<'_, EngineHandle>, blackout: bool) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.blackout = blackout;
    }
    engine.snapshot()
}

/// Panic switch: all DMX channels of all universes to 0.
#[tauri::command]
pub fn set_mega_blackout(engine: State<'_, EngineHandle>, active: bool) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.mega_blackout = active;
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_grand_master(engine: State<'_, EngineHandle>, value: f32) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.grand_master = value.clamp(0.0, 1.0);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_bpm(engine: State<'_, EngineHandle>, bpm: f32) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.meta.bpm = bpm.clamp(20.0, 300.0);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_mib_config(engine: State<'_, EngineHandle>, mib: MibConfig) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.meta.mib = mib;
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_stage_config(engine: State<'_, EngineHandle>, stage: StageConfig) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.stage = stage;
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_fixture_base_state(
    engine: State<'_, EngineHandle>,
    patch_id: String,
    state: AbstractFixtureState,
) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.base_states.insert(patch_id, state);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_fixture_override(
    engine: State<'_, EngineHandle>,
    patch_id: String,
    override_state: FixtureOverride,
) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.overrides.insert(patch_id, override_state);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn clear_fixture_override(engine: State<'_, EngineHandle>, patch_id: String) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.overrides.remove(&patch_id);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn upsert_effect(engine: State<'_, EngineHandle>, effect: EffectLayer) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        if let Some(existing) = guard.project.effects.iter_mut().find(|e| e.id == effect.id) {
            *existing = effect;
        } else {
            guard.project.effects.push(effect);
        }
    }
    engine.snapshot()
}

#[tauri::command]
pub fn delete_effect(engine: State<'_, EngineHandle>, effect_id: String) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.effects.retain(|e| e.id != effect_id);
        for phase in &mut guard.project.shows {
            phase.effect_ids.retain(|id| id != &effect_id);
        }
    }
    engine.snapshot()
}

#[tauri::command]
pub fn upsert_show_phase(engine: State<'_, EngineHandle>, phase: ShowPhase) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        if let Some(existing) = guard.project.shows.iter_mut().find(|s| s.id == phase.id) {
            *existing = phase;
        } else {
            guard.project.shows.push(phase);
        }
    }
    engine.snapshot()
}

#[tauri::command]
pub fn delete_show_phase(engine: State<'_, EngineHandle>, phase_id: String) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.shows.retain(|s| s.id != phase_id);
        if guard.active_phase_id.as_deref() == Some(phase_id.as_str()) {
            guard.active_phase_id = None;
        }
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_active_phase(engine: State<'_, EngineHandle>, phase_id: Option<String>) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.active_phase_id = phase_id;
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_manual_pauses_effects(engine: State<'_, EngineHandle>, paused: bool) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.manual_pauses_effects = paused;
    }
    engine.snapshot()
}

#[tauri::command]
pub fn set_live_performance(
    engine: State<'_, EngineHandle>,
    performance: LivePerformanceState,
) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.live_performance = performance;
    }
    engine.snapshot()
}

#[tauri::command]
pub fn apply_group_state(
    engine: State<'_, EngineHandle>,
    target_groups: Vec<String>,
    color: Option<[f32; 3]>,
    dimmer: Option<f32>,
    shutter_open: Option<bool>,
    strobe_hz: Option<f32>,
    gobo: Option<u8>,
) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.apply_group_state(
            &target_groups,
            GroupUpdate {
                color,
                dimmer,
                shutter_open,
                strobe_hz,
                gobo,
            },
        );
    }
    engine.snapshot()
}

#[tauri::command]
pub fn upsert_patch_entry(engine: State<'_, EngineHandle>, entry: PatchEntry) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        let id = entry.id.clone();
        if let Some(existing) = guard.project.patch.iter_mut().find(|p| p.id == entry.id) {
            *existing = entry;
        } else {
            guard.project.patch.push(entry);
        }
        guard
            .base_states
            .entry(id)
            .or_insert_with(AbstractFixtureState::default);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn remove_patch_entry(engine: State<'_, EngineHandle>, patch_id: String) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.patch.retain(|p| p.id != patch_id);
        guard.base_states.remove(&patch_id);
        guard.overrides.remove(&patch_id);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn upsert_fixture_profile(
    engine: State<'_, EngineHandle>,
    profile: FixtureProfile,
) -> Result<EngineSnapshot, String> {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.library.save(profile)?;
        guard.refresh_fixtures();
    }
    Ok(engine.snapshot())
}

/// Drops the user's copy of a profile: customized built-ins return to their
/// original, user profiles are deleted (only if no patch entry uses them).
#[tauri::command]
pub fn reset_fixture_profile(
    engine: State<'_, EngineHandle>,
    fixture_id: String,
) -> Result<EngineSnapshot, String> {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        if !is_builtin(&fixture_id)
            && let Some(entry) = guard.project.patch.iter().find(|p| p.fixture_id == fixture_id)
        {
            return Err(format!(
                "Profil wird noch von '{}' im Patch verwendet.",
                entry.name
            ));
        }
        guard.library.reset(&fixture_id)?;
        guard.refresh_fixtures();
    }
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn import_ofl_fixture(
    engine: State<'_, EngineHandle>,
    ofl_json: String,
    manufacturer: Option<String>,
) -> Result<EngineSnapshot, String> {
    let profile = import_ofl_json(&ofl_json, manufacturer.as_deref(), None).map_err(|e| e.to_string())?;
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.library.save(profile)?;
        guard.refresh_fixtures();
    }
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn set_output_config(engine: State<'_, EngineHandle>, config: OutputConfig) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.output_config = config.clone();
        guard.output_dirty = true;
    }
    // Persist so the output comes back after a restart. A failure here must
    // not block the live output change, so it is only logged.
    let path = AppSettings::default_path();
    let mut settings = AppSettings::load_from(&path);
    settings.output = config;
    if let Err(err) = settings.save_to(&path) {
        eprintln!("Beamline: {err}");
    }
    engine.snapshot()
}

/// Sets (or with `None` clears) the DMX tester's raw channel values.
#[tauri::command]
pub fn set_dmx_test(
    engine: State<'_, EngineHandle>,
    test: Option<DmxTestConfig>,
) -> Result<(), String> {
    if let Some(t) = &test
        && !(1..=512).contains(&t.start_address)
    {
        return Err("Startadresse muss zwischen 1 und 512 liegen.".to_string());
    }
    let mut guard = engine.data.lock().expect("engine mutex poisoned");
    guard.dmx_test = test;
    Ok(())
}

#[tauri::command]
pub fn list_serial_ports() -> Vec<SerialPortSummary> {
    crate::dmx::open_dmx::list_serial_ports()
}

#[tauri::command]
pub fn save_project(
    engine: State<'_, EngineHandle>,
    directory: Option<String>,
) -> Result<EngineSnapshot, String> {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        if let Some(dir) = directory.filter(|d| !d.trim().is_empty()) {
            guard.project_dir = PathBuf::from(dir);
        }
        guard.sync_looks();
        guard
            .project
            .save_to_dir(&guard.project_dir)
            .map_err(|e| e.to_string())?;
        Project::remember_last_project(&guard.project_dir);
    }
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn reset_default_project(engine: State<'_, EngineHandle>) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        let dir = guard.project_dir.clone();
        guard.activate_project(Project::default_mvp(), dir);
    }
    engine.snapshot()
}

#[tauri::command]
pub fn load_project(
    engine: State<'_, EngineHandle>,
    directory: String,
) -> Result<EngineSnapshot, String> {
    let dir = PathBuf::from(directory);
    let project = Project::load_from_dir(&dir).map_err(|e| e.to_string())?;
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.activate_project(project, dir.clone());
    }
    Project::remember_last_project(&dir);
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn list_projects(engine: State<'_, EngineHandle>) -> Vec<crate::model::project::ProjectSummary> {
    let guard = engine.data.lock().expect("engine mutex poisoned");
    Project::list_projects(&guard.project_dir, &guard.project)
}

#[tauri::command]
pub fn create_project(
    engine: State<'_, EngineHandle>,
    name: String,
    template: String,
) -> Result<EngineSnapshot, String> {
    let clean_name = if name.trim().is_empty() {
        "Neues Projekt".to_string()
    } else {
        name.trim().to_string()
    };

    let dir = Project::allocate_project_dir(&clean_name);
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        let project = match template.as_str() {
            "empty" => Project::empty_stage(clean_name.clone()),
            "duplicate" => {
                guard.sync_looks();
                let mut dup = guard.project.clone();
                dup.meta.name = clean_name.clone();
                dup
            }
            _ => {
                let mut def = Project::default_mvp();
                def.meta.name = clean_name.clone();
                def
            }
        };
        project.save_to_dir(&dir).map_err(|e| e.to_string())?;
        guard.activate_project(project, dir.clone());
    }
    Project::remember_last_project(&dir);
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn rename_project(
    engine: State<'_, EngineHandle>,
    name: String,
) -> Result<EngineSnapshot, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Projektname darf nicht leer sein.".to_string());
    }
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.project.meta.name = clean.to_string();
        guard.sync_looks();
        guard
            .project
            .save_to_dir(&guard.project_dir)
            .map_err(|e| e.to_string())?;
    }
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn delete_project(
    engine: State<'_, EngineHandle>,
    directory: String,
) -> Result<Vec<crate::model::project::ProjectSummary>, String> {
    let target = PathBuf::from(&directory);
    let data_root = Project::data_root();
    let canonical_root = std::fs::canonicalize(&data_root).unwrap_or(data_root);
    let canonical_target = std::fs::canonicalize(&target)
        .map_err(|_| "Projektordner nicht gefunden.".to_string())?;

    if !canonical_target.starts_with(&canonical_root) || canonical_target == canonical_root {
        return Err("Nur Projekte im Beamline-Datenordner können gelöscht werden.".to_string());
    }

    let guard = engine.data.lock().expect("engine mutex poisoned");
    if crate::model::project::same_path(&guard.project_dir, &canonical_target) {
        return Err("Das aktuell aktive Projekt kann nicht gelöscht werden.".to_string());
    }
    std::fs::remove_dir_all(&canonical_target).map_err(|e| e.to_string())?;
    Ok(Project::list_projects(&guard.project_dir, &guard.project))
}

fn active_bundle_json(engine: &EngineHandle) -> Result<String, String> {
    let mut guard = engine.data.lock().expect("engine mutex poisoned");
    guard.sync_looks();
    let custom_ids: Vec<String> = guard
        .library
        .custom_profiles()
        .into_iter()
        .map(|p| p.id)
        .collect();
    guard
        .project
        .export_bundle_json(&custom_ids)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_project_json(engine: State<'_, EngineHandle>) -> Result<String, String> {
    active_bundle_json(&engine)
}

#[tauri::command]
pub fn import_project_json(
    engine: State<'_, EngineHandle>,
    json: String,
    name: Option<String>,
) -> Result<EngineSnapshot, String> {
    let imported = Project::import_bundle_json(&json).map_err(|e| e.to_string())?;
    let mut project = imported.project;
    if let Some(custom_name) = name.filter(|n| !n.trim().is_empty()) {
        project.meta.name = custom_name.trim().to_string();
    }
    let dir = Project::allocate_project_dir(&project.meta.name);
    project.save_to_dir(&dir).map_err(|e| e.to_string())?;

    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        // Profiles the exporting machine had customized replace the local
        // version; all others are only added if unknown (activate_project).
        for profile in &project.fixtures {
            if imported.custom_fixture_ids.contains(&profile.id)
                && let Err(err) = guard.library.import(profile.clone())
            {
                eprintln!("Beamline: fixture {} not imported: {err}", profile.id);
            }
        }
        guard.activate_project(project, dir.clone());
    }
    Project::remember_last_project(&dir);
    Ok(engine.snapshot())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileExportResult {
    pub path: String,
    pub project_count: usize,
    pub fixture_count: usize,
    pub warnings: Vec<String>,
}

/// Writes the active project as `<name>.beamline.json` into the Downloads
/// folder and shows it in the file manager.
#[tauri::command]
pub fn export_project_file(engine: State<'_, EngineHandle>) -> Result<FileExportResult, String> {
    let json = active_bundle_json(&engine)?;
    let (name, fixture_count) = {
        let guard = engine.data.lock().expect("engine mutex poisoned");
        let used = guard
            .project
            .fixtures
            .iter()
            .filter(|f| guard.project.patch.iter().any(|p| p.fixture_id == f.id))
            .count();
        (guard.project.meta.name.clone(), used)
    };
    let stem = format!("{}.beamline", slugify_project_id(&name));
    let path = backup::write_export(&stem, &json)?;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&path);
    Ok(FileExportResult {
        path: path.to_string_lossy().to_string(),
        project_count: 1,
        fixture_count,
        warnings: Vec::new(),
    })
}

/// Writes a full backup (all projects, own fixture profiles, settings, MIDI
/// mapping) into the Downloads folder and shows it in the file manager.
#[tauri::command]
pub fn export_backup(
    engine: State<'_, EngineHandle>,
    midi: State<'_, MidiHandle>,
) -> Result<FileExportResult, String> {
    let source = {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.sync_looks();
        let settings = AppSettings {
            output: guard.output_config.clone(),
            ..AppSettings::load_from(&AppSettings::default_path())
        };
        BackupSource::new(settings, &guard.library, &guard.project_dir, &guard.project)
    };
    // Disk work without the engine lock, so DMX keeps running smoothly.
    let dirs = Project::project_dirs(&source.active_dir);
    let (mut backup, warnings) = build_backup(&source, &dirs);
    backup.midi = Some(midi.shared.lock().expect("midi mutex poisoned").config.clone());
    let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
    let stem = format!("beamline-backup-{}", backup::today_utc());
    let path = backup::write_export(&stem, &json)?;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&path);
    Ok(FileExportResult {
        path: path.to_string_lossy().to_string(),
        project_count: backup.projects.len(),
        fixture_count: backup.fixtures.len(),
        warnings,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportResult {
    pub snapshot: EngineSnapshot,
    pub projects_imported: usize,
    pub projects_unchanged: usize,
    pub fixtures_imported: usize,
    /// False when the output was running and its settings were left alone.
    pub output_settings_applied: bool,
    pub warnings: Vec<String>,
}

/// Restores a full backup: adds its projects (identical ones are not
/// duplicated), takes over its fixture profiles and output settings and
/// opens the project that was active when the backup was made. Imported
/// output settings stay switched off until armed on this machine; if the
/// output is running right now, its settings are not touched at all.
#[tauri::command]
pub fn import_backup(
    engine: State<'_, EngineHandle>,
    midi: State<'_, MidiHandle>,
    json: String,
) -> Result<BackupImportResult, String> {
    let backup = parse_backup(&json)?;
    let mut warnings = Vec::new();
    if let Some(mut config) = backup.midi.clone() {
        config.normalize();
        if let Err(err) = config.save_to(&MidiConfig::default_path()) {
            warnings.push(err);
        }
        let mut guard = midi.shared.lock().expect("midi mutex poisoned");
        guard.config = config;
        guard.generation += 1;
    }
    let (outcome, output_settings_applied) = {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        let dirs = Project::project_dirs(&guard.project_dir);
        let outcome = restore_backup(&backup, &mut guard.library, &dirs, &Project::projects_root());

        let output_settings_applied = !guard.output_config.enabled;
        if output_settings_applied {
            let mut output = backup.settings.output.clone();
            output.enabled = false;
            guard.output_config = output.clone();
            guard.output_dirty = true;
            let path = AppSettings::default_path();
            let mut settings = AppSettings::load_from(&path);
            settings.output = output;
            if let Err(err) = settings.save_to(&path) {
                warnings.push(err);
            }
        }

        match outcome.active.clone() {
            Some((project, dir)) => {
                guard.activate_project(project, dir.clone());
                Project::remember_last_project(&dir);
            }
            None => guard.refresh_fixtures(),
        }
        (outcome, output_settings_applied)
    };
    warnings.extend(outcome.warnings);
    Ok(BackupImportResult {
        snapshot: engine.snapshot(),
        projects_imported: outcome.projects_imported,
        projects_unchanged: outcome.projects_unchanged,
        fixtures_imported: outcome.fixtures_imported,
        output_settings_applied,
        warnings,
    })
}

/// Opens the Beamline data folder (projects, fixtures, settings.json) in the
/// file manager, so the JSON files can be inspected or edited by hand.
#[tauri::command]
pub fn open_data_dir() -> Result<String, String> {
    let root = Project::data_root();
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(&root, None::<&str>).map_err(|e| e.to_string())?;
    Ok(root.to_string_lossy().to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiState {
    pub config: MidiConfig,
    pub status: MidiStatus,
}

fn midi_state(midi: &MidiHandle) -> MidiState {
    let guard = midi.shared.lock().expect("midi mutex poisoned");
    MidiState {
        config: guard.config.clone(),
        status: guard.status.clone(),
    }
}

#[tauri::command]
pub fn get_midi_state(midi: State<'_, MidiHandle>) -> MidiState {
    midi_state(&midi)
}

/// Replaces all mappings with the MPD218 suggestion (port and on/off stay).
#[tauri::command]
pub fn reset_midi_preset(midi: State<'_, MidiHandle>) -> Result<MidiState, String> {
    let mut config = midi.shared.lock().expect("midi mutex poisoned").config.clone();
    config.mappings = mpd218_preset();
    set_midi_config(midi, config)
}

/// Replaces the MIDI mapping (from the dialog or its JSON tab), saves
/// `midi.json` and reconnects if the port or on/off switch changed.
#[tauri::command]
pub fn set_midi_config(
    midi: State<'_, MidiHandle>,
    mut config: MidiConfig,
) -> Result<MidiState, String> {
    config.normalize();
    config.save_to(&MidiConfig::default_path())?;
    {
        let mut guard = midi.shared.lock().expect("midi mutex poisoned");
        let reconnect = guard.config.enabled != config.enabled || guard.config.port != config.port;
        guard.config = config;
        if reconnect {
            guard.generation += 1;
        }
    }
    Ok(midi_state(&midi))
}
