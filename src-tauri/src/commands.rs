use std::path::PathBuf;

use tauri::State;
use tauri::ipc::Response;

use crate::dmx::open_dmx::SerialPortSummary;
use crate::dmx::output::OutputConfig;
use crate::engine::{EngineHandle, EngineSnapshot};
use crate::model::fixture::FixtureProfile;
use crate::model::ofl::import_ofl_json;
use crate::model::patch::PatchEntry;
use crate::model::project::{Project, ShowPhase};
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
        let target_ids: Vec<String> = guard
            .project
            .patch
            .iter()
            .filter(|p| {
                target_groups.is_empty()
                    || target_groups.iter().any(|g| p.groups.contains(g))
            })
            .map(|p| p.id.clone())
            .collect();

        for id in target_ids {
            let state = guard
                .base_states
                .entry(id)
                .or_insert_with(AbstractFixtureState::default);
            if let Some(c) = color {
                state.color = [
                    c[0].clamp(0.0, 1.0),
                    c[1].clamp(0.0, 1.0),
                    c[2].clamp(0.0, 1.0),
                ];
            }
            if let Some(d) = dimmer {
                state.dimmer = d.clamp(0.0, 1.0);
            }
            if let Some(open) = shutter_open {
                state.shutter_open = open;
            }
            if let Some(hz) = strobe_hz {
                state.strobe_hz = hz.max(0.0);
            }
            if let Some(g) = gobo {
                state.gobo = g;
            }
        }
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
) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        if let Some(existing) = guard.project.fixtures.iter_mut().find(|f| f.id == profile.id) {
            *existing = profile;
        } else {
            guard.project.fixtures.push(profile);
        }
    }
    engine.snapshot()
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
        if let Some(existing) = guard.project.fixtures.iter_mut().find(|f| f.id == profile.id) {
            *existing = profile;
        } else {
            guard.project.fixtures.push(profile);
        }
    }
    Ok(engine.snapshot())
}

#[tauri::command]
pub fn set_output_config(engine: State<'_, EngineHandle>, config: OutputConfig) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.output_config = config;
        guard.output_dirty = true;
    }
    engine.snapshot()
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
        let project = Project::default_mvp();
        guard.base_states = crate::engine::default_base_states(&project);
        guard.overrides.clear();
        guard.active_phase_id = None;
        guard.project = project;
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
        guard.base_states = crate::engine::default_base_states(&project);
        guard.overrides.clear();
        guard.project = project;
        guard.project_dir = dir.clone();
        guard.active_phase_id = None;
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
        let mut project = match template.as_str() {
            "empty" => Project::empty_stage(clean_name.clone()),
            "duplicate" => {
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
        project.ensure_builtin_fixtures();
        project.save_to_dir(&dir).map_err(|e| e.to_string())?;

        guard.base_states = crate::engine::default_base_states(&project);
        guard.overrides.clear();
        guard.active_phase_id = None;
        guard.project = project;
        guard.project_dir = dir.clone();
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

#[tauri::command]
pub fn export_project_json(engine: State<'_, EngineHandle>) -> Result<String, String> {
    let guard = engine.data.lock().expect("engine mutex poisoned");
    guard.project.export_bundle_json().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_project_json(
    engine: State<'_, EngineHandle>,
    json: String,
    name: Option<String>,
) -> Result<EngineSnapshot, String> {
    let mut project = Project::import_bundle_json(&json).map_err(|e| e.to_string())?;
    if let Some(custom_name) = name.filter(|n| !n.trim().is_empty()) {
        project.meta.name = custom_name.trim().to_string();
    }
    let dir = Project::allocate_project_dir(&project.meta.name);
    project.save_to_dir(&dir).map_err(|e| e.to_string())?;

    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.base_states = crate::engine::default_base_states(&project);
        guard.overrides.clear();
        guard.active_phase_id = None;
        guard.project = project;
        guard.project_dir = dir.clone();
    }
    Project::remember_last_project(&dir);
    Ok(engine.snapshot())
}
