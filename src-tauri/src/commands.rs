use std::path::PathBuf;

use tauri::State;
use tauri::ipc::Response;

use crate::dmx::output::OutputConfig;
use crate::engine::{EngineHandle, EngineSnapshot};
use crate::model::fixture::FixtureProfile;
use crate::model::ofl::import_ofl_json;
use crate::model::patch::PatchEntry;
use crate::model::project::Project;
use crate::model::state::{AbstractFixtureState, EffectLayer, FixtureOverride, MibConfig, StageConfig};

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
pub fn set_active_phase(engine: State<'_, EngineHandle>, phase_id: Option<String>) -> EngineSnapshot {
    {
        let mut guard = engine.data.lock().expect("engine mutex poisoned");
        guard.active_phase_id = phase_id;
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
        guard.base_states.clear();
        guard.overrides.clear();
        for p in &project.patch {
            guard
                .base_states
                .insert(p.id.clone(), AbstractFixtureState::default());
        }
        guard.project = project;
        guard.project_dir = dir;
        guard.active_phase_id = None;
    }
    Ok(engine.snapshot())
}
