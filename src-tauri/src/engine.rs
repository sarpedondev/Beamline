use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::dmx::codec::{encode_fixture_to_dmx_with_options, tilt_limit_center_deg};
use crate::dmx::output::{DmxOutput, NullOutput, OutputConfig, create_output};
use crate::model::fixture::{FixtureProfile, FixtureType};
use crate::model::library::{FixtureLibrary, FixtureOrigin};
use crate::model::patch::{PatchConflict, PatchEntry, validate_patch};
use crate::model::project::Project;
use crate::model::settings::AppSettings;
use crate::model::state::{
    AbstractFixtureState, EffectKind, EffectLayer, FixtureOverride, LivePerformanceState,
};

const DMX_HZ: f64 = 44.0;
const TICK_DURATION: Duration = Duration::from_micros(22_727); // ~44 Hz

#[derive(Debug, Clone)]
struct MibTracker {
    physical_pan: f32,
    physical_tilt: f32,
    last_target_pan: f32,
    last_target_tilt: f32,
    dark_remaining_sec: f32,
    initialized: bool,
}

impl Default for MibTracker {
    fn default() -> Self {
        Self {
            physical_pan: 0.0,
            physical_tilt: -35.0,
            last_target_pan: 0.0,
            last_target_tilt: -35.0,
            dark_remaining_sec: 0.0,
            initialized: false,
        }
    }
}

/// Raw channel values from the DMX tester. They replace whatever the engine
/// computed for `start_address ..` so unknown fixtures can be probed channel
/// by channel, even during MEGA BLACKOUT. Blackout and laser kill still win.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DmxTestConfig {
    #[serde(default = "default_test_universe")]
    pub universe: u16,
    /// 1-based DMX address of `values[0]`.
    pub start_address: u16,
    pub values: Vec<u8>,
    /// Sends 0 on every other channel, so only the tested device reacts.
    #[serde(default)]
    pub blackout_others: bool,
}

fn default_test_universe() -> u16 {
    1
}

/// Attributes to set on every fixture of some groups (None = leave as is).
#[derive(Debug, Clone, Copy, Default)]
pub struct GroupUpdate {
    pub color: Option<[f32; 3]>,
    pub dimmer: Option<f32>,
    pub shutter_open: Option<bool>,
    pub strobe_hz: Option<f32>,
    pub gobo: Option<u8>,
}

pub struct EngineData {
    pub project: Project,
    pub project_dir: PathBuf,
    pub base_states: HashMap<String, AbstractFixtureState>,
    pub overrides: HashMap<String, FixtureOverride>,
    pub blackout: bool,
    /// Panic switch: every channel of every universe is sent as 0 (show,
    /// flashes, control channels). Only active DMX tester channels pass.
    pub mega_blackout: bool,
    pub grand_master: f32,
    pub active_phase_id: Option<String>,
    pub manual_pauses_effects: bool,
    pub live_performance: LivePerformanceState,
    pub output_config: OutputConfig,
    pub output_dirty: bool,
    pub last_output_error: Option<String>,
    pub beat: f64,
    pub fps: f32,
    /// Shared fixture library; `project.fixtures` mirrors `library.profiles()`.
    pub library: FixtureLibrary,
    /// Active DMX tester values (None = tester off).
    pub dmx_test: Option<DmxTestConfig>,
    mib_trackers: HashMap<String, MibTracker>,
}

impl EngineData {
    /// Makes `project` the active project: profiles it still carries (older
    /// project folders, imported bundles) are adopted into the library, then
    /// its fixture list is replaced by the library view.
    pub fn activate_project(&mut self, mut project: Project, project_dir: PathBuf) {
        self.library.adopt_missing(&project.fixtures);
        project.fixtures = self.library.profiles();
        self.base_states = default_base_states(&project);
        // Saved start looks win over the type-based defaults.
        for (patch_id, look) in &project.looks {
            if project.patch.iter().any(|p| &p.id == patch_id) {
                self.base_states.insert(patch_id.clone(), *look);
            }
        }
        self.overrides.clear();
        self.mib_trackers.clear();
        self.active_phase_id = None;
        self.project = project;
        self.project_dir = project_dir;
    }

    /// Writes `update` into the start look of every fixture in `target_groups`
    /// (empty = all fixtures). Used by the UI palettes and MIDI.
    pub fn apply_group_state(&mut self, target_groups: &[String], update: GroupUpdate) {
        let target_ids: Vec<String> = self
            .project
            .patch
            .iter()
            .filter(|p| {
                target_groups.is_empty() || target_groups.iter().any(|g| p.groups.contains(g))
            })
            .map(|p| p.id.clone())
            .collect();

        for id in target_ids {
            let state = self.base_states.entry(id).or_default();
            if let Some(c) = update.color {
                state.color = [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)];
            }
            if let Some(d) = update.dimmer {
                state.dimmer = d.clamp(0.0, 1.0);
            }
            if let Some(open) = update.shutter_open {
                state.shutter_open = open;
            }
            if let Some(hz) = update.strobe_hz {
                state.strobe_hz = hz.max(0.0);
            }
            if let Some(g) = update.gobo {
                state.gobo = g;
            }
        }
    }

    /// Copies the current start looks into the project so they are saved
    /// and exported with it. Call before saving, duplicating or exporting.
    pub fn sync_looks(&mut self) {
        let looks = self
            .project
            .patch
            .iter()
            .filter_map(|p| self.base_states.get(&p.id).map(|s| (p.id.clone(), *s)))
            .collect();
        self.project.looks = looks;
    }

    /// Re-syncs the active project after the fixture library changed.
    pub fn refresh_fixtures(&mut self) {
        self.project.fixtures = self.library.profiles();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSnapshot {
    pub project: Project,
    pub project_dir: String,
    pub base_states: HashMap<String, AbstractFixtureState>,
    pub overrides: HashMap<String, FixtureOverride>,
    pub blackout: bool,
    pub mega_blackout: bool,
    pub grand_master: f32,
    pub active_phase_id: Option<String>,
    pub manual_pauses_effects: bool,
    pub live_performance: LivePerformanceState,
    pub output_config: OutputConfig,
    pub last_output_error: Option<String>,
    pub conflicts: Vec<PatchConflict>,
    pub beat: f64,
    pub fps: f32,
    /// Where each fixture profile comes from (built-in, customized, user).
    pub fixture_origins: BTreeMap<String, FixtureOrigin>,
}

pub struct EngineHandle {
    pub data: Arc<Mutex<EngineData>>,
    pub universes: Arc<RwLock<BTreeMap<u16, [u8; 512]>>>,
}

impl EngineHandle {
    pub fn start() -> Self {
        let project_dir = Project::last_project_dir();
        let project = match Project::load_from_dir(&project_dir) {
            Ok(p)
                if !(p.patch.len() == 1
                    && p.patch[0].fixture_id == "beamline-mh-spot-16ch") =>
            {
                p
            }
            _ => Project::default_mvp(),
        };

        let mut engine_data = EngineData {
            project: Project::default_mvp(),
            project_dir: project_dir.clone(),
            base_states: HashMap::new(),
            overrides: HashMap::new(),
            blackout: false,
            mega_blackout: false,
            grand_master: 1.0,
            active_phase_id: None,
            manual_pauses_effects: true,
            live_performance: LivePerformanceState::default(),
            // Output settings survive restarts (settings.json), so after a
            // crash the rig comes back on its own.
            output_config: AppSettings::load_from(&AppSettings::default_path()).output,
            output_dirty: true,
            last_output_error: None,
            beat: 0.0,
            fps: DMX_HZ as f32,
            library: FixtureLibrary::open(FixtureLibrary::default_dir()),
            dmx_test: None,
            mib_trackers: HashMap::new(),
        };
        engine_data.activate_project(project, project_dir);
        let data = Arc::new(Mutex::new(engine_data));

        let universes = Arc::new(RwLock::new(BTreeMap::new()));

        let thread_data = Arc::clone(&data);
        let thread_universes = Arc::clone(&universes);

        thread::Builder::new()
            .name("beamline-dmx-engine".to_string())
            .spawn(move || {
                run_engine_loop(thread_data, thread_universes);
            })
            .expect("failed to spawn DMX engine thread");

        Self { data, universes }
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        let guard = self.data.lock().expect("engine mutex poisoned");
        let conflicts = validate_patch(&guard.project.patch, &guard.project.fixtures);
        EngineSnapshot {
            project: guard.project.clone(),
            project_dir: guard.project_dir.to_string_lossy().to_string(),
            base_states: guard.base_states.clone(),
            overrides: guard.overrides.clone(),
            blackout: guard.blackout,
            mega_blackout: guard.mega_blackout,
            grand_master: guard.grand_master,
            active_phase_id: guard.active_phase_id.clone(),
            manual_pauses_effects: guard.manual_pauses_effects,
            live_performance: guard.live_performance,
            output_config: guard.output_config.clone(),
            last_output_error: guard.last_output_error.clone(),
            conflicts,
            beat: guard.beat,
            fps: guard.fps,
            fixture_origins: guard.library.origins(),
        }
    }

    /// Serialize all active DMX universes into a compact binary frame:
    /// [u16 LE count] + count * ([u16 LE universe_id] + [512 bytes dmx])
    pub fn serialize_binary_dmx_frame(&self) -> Vec<u8> {
        let guard = self.universes.read().expect("universes rwlock poisoned");
        let count = guard.len() as u16;
        let mut out = Vec::with_capacity(2 + guard.len() * 514);
        out.extend_from_slice(&count.to_le_bytes());
        for (&uni, buf) in guard.iter() {
            out.extend_from_slice(&uni.to_le_bytes());
            out.extend_from_slice(buf);
        }
        out
    }
}

fn run_engine_loop(
    data: Arc<Mutex<EngineData>>,
    universes: Arc<RwLock<BTreeMap<u16, [u8; 512]>>>,
) {
    let mut output: Box<dyn DmxOutput> = Box::new(NullOutput);
    let mut last_tick = Instant::now();
    // Whether `last_output_error` currently holds a send error (as opposed to a
    // driver creation error), so it can be cleared once sending recovers.
    let mut send_error_shown = false;

    loop {
        let tick_start = Instant::now();
        let dt = tick_start.duration_since(last_tick).as_secs_f64().clamp(0.001, 0.2);
        last_tick = tick_start;

        let next_universes = {
            let mut guard = data.lock().expect("engine mutex poisoned");

            // Reinitialize output driver if config changed
            if guard.output_dirty {
                guard.output_dirty = false;
                send_error_shown = false;
                // Release the old driver (e.g. close its serial port) before
                // opening a new one that may target the same device.
                drop(std::mem::replace(&mut output, Box::new(NullOutput)));
                match create_output(&guard.output_config) {
                    Ok(drv) => {
                        output = drv;
                        guard.last_output_error = None;
                    }
                    Err(err) => {
                        output = Box::new(NullOutput);
                        guard.last_output_error = Some(err);
                    }
                }
            }

            // Advance continuous beat clock unless Frozen
            if !guard.live_performance.freeze {
                let bpm = guard.project.meta.bpm.clamp(20.0, 300.0) as f64;
                guard.beat += (bpm / 60.0) * dt;
            }
            guard.fps = guard.fps * 0.9 + (1.0 / dt as f32) * 0.1;

            evaluate_frame(&mut guard, dt as f32)
        };

        // Dispatch DMX to active output driver (Art-Net / sACN / Null)
        let mut send_err: Option<String> = None;
        for (&uni, buf) in &next_universes {
            if let Err(e) = output.send_universe(uni, buf) {
                send_err = Some(e);
            }
        }
        if (send_err.is_some() || send_error_shown)
            && let Ok(mut guard) = data.lock()
            && !guard.output_dirty
        {
            send_error_shown = send_err.is_some();
            guard.last_output_error = send_err;
        }

        // Publish read-only DMX snapshot for frontend visualizer / monitor
        if let Ok(mut u_guard) = universes.write() {
            *u_guard = next_universes;
        }

        let elapsed = tick_start.elapsed();
        if elapsed < TICK_DURATION {
            thread::sleep(TICK_DURATION - elapsed);
        }
    }
}

pub fn evaluate_frame(engine: &mut EngineData, dt: f32) -> BTreeMap<u16, [u8; 512]> {
    let mut frames: BTreeMap<u16, [u8; 512]> = BTreeMap::new();
    // Always publish at least universe 1 so the monitor & visualizer have a live buffer
    frames.insert(1, [0u8; 512]);

    let perf = engine.live_performance;
    let manual_paused = engine.active_phase_id.is_none() && engine.manual_pauses_effects;
    let allow_auto_motion = !manual_paused && !perf.freeze;

    // Determine active effects sorted by priority
    let phase_effect_ids: Option<Vec<String>> = engine.active_phase_id.as_ref().and_then(|pid| {
        engine
            .project
            .shows
            .iter()
            .find(|s| &s.id == pid)
            .map(|s| s.effect_ids.clone())
    });

    let mut active_effects: Vec<EffectLayer> = if manual_paused {
        Vec::new()
    } else {
        engine
            .project
            .effects
            .iter()
            .filter(|fx| {
                fx.enabled
                    || phase_effect_ids
                        .as_ref()
                        .map(|ids| ids.contains(&fx.id))
                        .unwrap_or(false)
            })
            .cloned()
            .collect()
    };
    active_effects.sort_by_key(|fx| fx.priority);

    let fixture_count = engine.project.patch.len().max(1);
    let beat = engine.beat;
    let mib_cfg = engine.project.meta.mib.clone();
    let blackout = engine.blackout;
    let grand_master = engine.grand_master.clamp(0.0, 1.0);

    // Clone patch & fixture lookup to avoid borrow conflicts with mib_trackers
    let patches: Vec<PatchEntry> = engine.project.patch.clone();
    let fixtures: Vec<FixtureProfile> = engine.project.fixtures.clone();

    for (idx, patch) in patches.iter().enumerate() {
        let Some(profile) = fixtures.iter().find(|f| f.id == patch.fixture_id) else {
            continue;
        };

        let mut state = engine
            .base_states
            .get(&patch.id)
            .copied()
            .unwrap_or_default();

        // 1. Apply composable effect layers (abstract attributes)
        let norm_index = if fixture_count > 1 {
            idx as f32 / (fixture_count - 1) as f32
        } else {
            0.0
        };
        for fx in &active_effects {
            if !fx.target_groups.is_empty()
                && !fx.target_groups.iter().any(|g| patch.groups.contains(g))
            {
                continue;
            }
            apply_effect(&mut state, fx, beat, norm_index);
        }

        // 2. Apply manual override layer (always wins over effects)
        if let Some(ov) = engine.overrides.get(&patch.id) {
            ov.apply_to(&mut state);
        }

        // Clamp angles to fixture physical limits
        let half_pan = profile.physical.pan_range_deg * 0.5;
        let half_tilt = profile.physical.tilt_range_deg * 0.5;
        state.pan_deg = state.pan_deg.clamp(-half_pan, half_pan);
        state.tilt_deg = state.tilt_deg.clamp(-half_tilt, half_tilt);

        // 3. Move in Black (MiB) state machine
        let tracker = engine.mib_trackers.entry(patch.id.clone()).or_default();
        if !tracker.initialized {
            tracker.physical_pan = state.pan_deg;
            tracker.physical_tilt = state.tilt_deg;
            tracker.last_target_pan = state.pan_deg;
            tracker.last_target_tilt = state.tilt_deg;
            tracker.initialized = true;
        } else {
            let jump_pan = (state.pan_deg - tracker.last_target_pan).abs();
            let jump_tilt = (state.tilt_deg - tracker.last_target_tilt).abs();
            let jump_dist = jump_pan.hypot(jump_tilt);

            if mib_cfg.enabled && jump_dist >= mib_cfg.jump_threshold_deg {
                let pan_time =
                    (state.pan_deg - tracker.physical_pan).abs() / profile.physical.pan_speed_deg_per_sec.max(1.0);
                let tilt_time =
                    (state.tilt_deg - tracker.physical_tilt).abs() / profile.physical.tilt_speed_deg_per_sec.max(1.0);
                let travel_sec = pan_time.max(tilt_time) + mib_cfg.lead_time_sec.max(0.0);
                tracker.dark_remaining_sec = tracker.dark_remaining_sec.max(travel_sec);
            }

            tracker.last_target_pan = state.pan_deg;
            tracker.last_target_tilt = state.tilt_deg;

            // Advance estimated physical head position
            let max_pan_step = profile.physical.pan_speed_deg_per_sec.max(1.0) * dt;
            let max_tilt_step = profile.physical.tilt_speed_deg_per_sec.max(1.0) * dt;
            tracker.physical_pan = step_towards(tracker.physical_pan, state.pan_deg, max_pan_step);
            tracker.physical_tilt = step_towards(tracker.physical_tilt, state.tilt_deg, max_tilt_step);

            if tracker.dark_remaining_sec > 0.0 {
                tracker.dark_remaining_sec = (tracker.dark_remaining_sec - dt).max(0.0);
                if mib_cfg.enabled {
                    state.dimmer = 0.0;
                }
            }
        }

        // 4. Live performance momentary flashes & Laser safety kill
        if perf.blinder_flash {
            state.dimmer = 1.0;
            state.shutter_open = true;
            state.strobe_hz = 0.0;
            state.color = [1.0, 0.84, 0.56];
        }
        if perf.white_flash {
            state.dimmer = 1.0;
            state.shutter_open = true;
            state.strobe_hz = 0.0;
            state.color = [0.95, 0.98, 1.0];
        }
        if perf.strobe_flash {
            state.dimmer = 1.0;
            state.shutter_open = true;
            state.strobe_hz = 14.0;
            state.color = [1.0, 1.0, 1.0];
        }
        if perf.laser_kill
            && (profile.fixture_type == FixtureType::Laser
                || patch.groups.iter().any(|g| g == "laser"))
        {
            state.dimmer = 0.0;
            state.shutter_open = false;
            state.strobe_hz = 0.0;
        }

        // 5. Grand Master & Blackout (always highest priority on intensity/shutter)
        if blackout {
            state.dimmer = 0.0;
            state.shutter_open = false;
            state.strobe_hz = 0.0;
        } else {
            state.dimmer = (state.dimmer * grand_master).clamp(0.0, 1.0);
        }

        // 6. Encode final abstract state into DMX universe buffer
        let buf = frames.entry(patch.universe.max(1)).or_insert([0u8; 512]);
        encode_fixture_to_dmx_with_options(&state, patch, profile, buf, allow_auto_motion);
    }

    // MEGA BLACKOUT: nothing but zeros leaves the console, except the DMX
    // tester's channels on top, so single devices can be probed in the dark.
    if engine.mega_blackout {
        for buf in frames.values_mut() {
            buf.fill(0);
        }
    }

    if let Some(test) = &engine.dmx_test
        && !blackout
    {
        apply_dmx_test(test, &patches, &fixtures, perf.laser_kill, &mut frames);
    }

    frames
}

/// Writes the tester's raw values over the computed frame. With laser kill
/// active, channels of laser fixtures are forced back to 0.
fn apply_dmx_test(
    test: &DmxTestConfig,
    patches: &[PatchEntry],
    fixtures: &[FixtureProfile],
    laser_kill: bool,
    frames: &mut BTreeMap<u16, [u8; 512]>,
) {
    let universe = test.universe.max(1);
    if test.blackout_others {
        for buf in frames.values_mut() {
            buf.fill(0);
        }
    }
    let buf = frames.entry(universe).or_insert([0u8; 512]);
    let start = usize::from(test.start_address.max(1)) - 1;
    for (i, &value) in test.values.iter().enumerate() {
        if let Some(slot) = buf.get_mut(start + i) {
            *slot = value;
        }
    }

    if laser_kill {
        for patch in patches.iter().filter(|p| p.universe.max(1) == universe) {
            let Some(profile) = fixtures.iter().find(|f| f.id == patch.fixture_id) else {
                continue;
            };
            let is_laser = profile.fixture_type == FixtureType::Laser
                || patch.groups.iter().any(|g| g == "laser");
            if !is_laser {
                continue;
            }
            let Some(mode) = profile.modes.iter().find(|m| m.name == patch.mode_name) else {
                continue;
            };
            let first = usize::from(patch.address.max(1)) - 1;
            buf.iter_mut()
                .skip(first)
                .take(usize::from(mode.channel_count))
                .for_each(|v| *v = 0);
        }
    }
}

fn apply_effect(state: &mut AbstractFixtureState, fx: &EffectLayer, beat: f64, norm_index: f32) {
    let mix = fx.mix.clamp(0.0, 1.0);
    if mix <= 0.0001 {
        return;
    }

    let phase_rad = (beat * fx.speed_cycles_per_beat as f64 * std::f64::consts::TAU) as f32
        + (norm_index * fx.phase_spread_deg).to_radians();

    match fx.kind {
        EffectKind::PanTiltCircle => {
            // Relative additive offset around base Pan/Tilt
            state.pan_deg += phase_rad.cos() * fx.size * mix;
            state.tilt_deg += phase_rad.sin() * (fx.size * 0.65) * mix;
        }
        EffectKind::PanTiltFigure8 => {
            state.pan_deg += phase_rad.sin() * fx.size * mix;
            state.tilt_deg += (phase_rad * 2.0).sin() * (fx.size * 0.45) * mix;
        }
        EffectKind::TiltSweep => {
            state.tilt_deg += phase_rad.sin() * fx.size * mix;
        }
        EffectKind::PanSweep => {
            state.pan_deg += phase_rad.sin() * fx.size * mix;
        }
        EffectKind::DimmerPulse => {
            let wave = 0.5 + 0.5 * phase_rad.sin(); // 0..1
            let depth = fx.size.clamp(0.0, 1.0) * mix;
            let modulated = state.dimmer * (1.0 - depth + depth * wave);
            state.dimmer = modulated.clamp(0.0, 1.0);
        }
        EffectKind::ColorRainbow => {
            let hue = (phase_rad / std::f32::consts::TAU).rem_euclid(1.0);
            let rgb = hsv_to_rgb(hue, 0.95, 1.0);
            state.color = [
                lerp(state.color[0], rgb[0], mix),
                lerp(state.color[1], rgb[1], mix),
                lerp(state.color[2], rgb[2], mix),
            ];
        }
        EffectKind::Strobe => {
            let hz = fx.size.max(0.0) * mix;
            if hz > state.strobe_hz {
                state.strobe_hz = hz;
                state.shutter_open = true;
            }
        }
    }
}

fn step_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = target - current;
    if diff.abs() <= max_delta {
        target
    } else {
        current + diff.signum() * max_delta
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(crate) fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = h * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Engine state for unit tests: the default rig with its default look.
#[cfg(test)]
pub fn test_engine_data() -> EngineData {
    let project = Project::default_mvp();
    let base_states = default_base_states(&project);
    EngineData {
        project,
        project_dir: PathBuf::from("."),
        base_states,
        overrides: HashMap::new(),
        blackout: false,
        mega_blackout: false,
        grand_master: 1.0,
        active_phase_id: None,
        manual_pauses_effects: true,
        live_performance: LivePerformanceState::default(),
        output_config: OutputConfig::default(),
        output_dirty: false,
        last_output_error: None,
        beat: 0.0,
        fps: 44.0,
        library: FixtureLibrary::in_memory(),
        dmx_test: None,
        mib_trackers: HashMap::new(),
    }
}

/// Whether a fixture hangs upside down, from its patch rotation (degrees,
/// Three.js XYZ Euler order like the visualizer): its "up" axis points down.
pub fn is_hanging_mount(rotation: [f32; 3]) -> bool {
    let [x, y, z] = rotation.map(f32::to_radians);
    let up_y = z.cos() * x.cos() - z.sin() * y.sin() * x.sin();
    up_y < 0.0
}

/// Initial "look" after loading a project, chosen by fixture type so it works
/// for any profile. Moving heads alternate between two colors and fan their
/// pan; tilt aims forward at the audience for hanging and standing heads.
pub fn default_base_states(project: &Project) -> HashMap<String, AbstractFixtureState> {
    let mut base_states = HashMap::new();
    let mut moving_head_idx = 0usize;
    for p in &project.patch {
        let profile = project.fixtures.iter().find(|f| f.id == p.fixture_id);
        let fixture_type = profile.map(|f| f.fixture_type);
        let base = AbstractFixtureState {
            shutter_open: true,
            strobe_hz: 0.0,
            pan_deg: 0.0,
            tilt_deg: 0.0,
            zoom: 0.5,
            gobo: 0,
            ..AbstractFixtureState::default()
        };
        let state = match fixture_type {
            Some(FixtureType::MovingHead) => {
                let even = moving_head_idx.is_multiple_of(2);
                moving_head_idx += 1;
                AbstractFixtureState {
                    dimmer: 0.85,
                    pan_deg: if even { 16.0 } else { -16.0 },
                    tilt_deg: if is_hanging_mount(p.rotation) { -34.0 } else { 34.0 },
                    color: if even { [0.15, 0.78, 1.0] } else { [1.0, 0.72, 0.2] },
                    ..base
                }
            }
            Some(FixtureType::Laser) => AbstractFixtureState {
                dimmer: 0.8,
                color: [0.0, 1.0, 0.3],
                zoom: 1.0,
                // Middle of the allowed tilt window (laser above the crowd).
                tilt_deg: profile
                    .and_then(|f| tilt_limit_center_deg(p, f))
                    .unwrap_or(0.0),
                // Static pattern 60 = straight line (picked on the real EL-230RGB MK2).
                gobo: 60,
                ..base
            },
            Some(FixtureType::BeamEffect) => AbstractFixtureState {
                dimmer: 0.7,
                color: [0.95, 0.25, 0.75],
                ..base
            },
            Some(FixtureType::StaticLight) | Some(FixtureType::LightBar) => AbstractFixtureState {
                dimmer: 0.75,
                color: [0.2, 0.45, 1.0],
                ..base
            },
            None => AbstractFixtureState {
                dimmer: 0.65,
                color: [0.65, 0.2, 1.0],
                ..base
            },
        };
        base_states.insert(p.id.clone(), state);
    }
    base_states
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dmx::codec::decode_fixture_from_dmx;

    #[test]
    fn engine_applies_effects_blackout_and_mib() {
        let project = Project::demo_rig();
        let patch_id = project.patch[0].id.clone();
        let mut base_states = HashMap::new();
        base_states.insert(patch_id.clone(), AbstractFixtureState::default());

        let mut data = EngineData {
            project,
            project_dir: PathBuf::from("."),
            base_states,
            overrides: HashMap::new(),
            blackout: false,
            mega_blackout: false,
            grand_master: 1.0,
            active_phase_id: None,
            manual_pauses_effects: false,
            live_performance: LivePerformanceState::default(),
            output_config: OutputConfig::default(),
            output_dirty: false,
            last_output_error: None,
            beat: 0.0,
            fps: 44.0,
            library: FixtureLibrary::in_memory(),
            dmx_test: None,
            mib_trackers: HashMap::new(),
        };

        // Initial frame: dimmer should be ~0.8
        let frames = evaluate_frame(&mut data, 0.023);
        let decoded = decode_fixture_from_dmx(&frames[&1], &data.project.patch[0], &data.project.fixtures[0]);
        assert!((decoded.dimmer - 0.8).abs() < 0.02);

        // Sudden large pan jump triggers Move-in-Black (dims output while moving)
        data.base_states.get_mut(&patch_id).unwrap().pan_deg = 120.0;
        let frames_mib = evaluate_frame(&mut data, 0.023);
        let decoded_mib = decode_fixture_from_dmx(&frames_mib[&1], &data.project.patch[0], &data.project.fixtures[0]);
        assert_eq!(decoded_mib.dimmer, 0.0);

        // Blackout forces dimmer = 0 and shutter closed
        data.blackout = true;
        let frames_bo = evaluate_frame(&mut data, 0.023);
        let decoded_bo = decode_fixture_from_dmx(&frames_bo[&1], &data.project.patch[0], &data.project.fixtures[0]);
        assert_eq!(decoded_bo.dimmer, 0.0);
        assert!(!decoded_bo.shutter_open);
    }

    #[test]
    fn manual_pause_stops_effects_and_hardware_auto_motion_and_laser_kill_wins() {
        let mut project = Project::demo_rig();
        // Enable an effect manually
        project.effects[0].enabled = true;
        let base_states = default_base_states(&project);

        let mut data = EngineData {
            project,
            project_dir: PathBuf::from("."),
            base_states,
            overrides: HashMap::new(),
            blackout: false,
            mega_blackout: false,
            grand_master: 1.0,
            active_phase_id: None,
            manual_pauses_effects: true,
            live_performance: LivePerformanceState::default(),
            output_config: OutputConfig::default(),
            output_dirty: false,
            last_output_error: None,
            beat: 1.5,
            fps: 44.0,
            library: FixtureLibrary::in_memory(),
            dmx_test: None,
            mib_trackers: HashMap::new(),
        };

        // In manual pause mode: Laser Mode Ch 51 (index 50) must be Static DMX (175),
        // and BC-6 Motor On/Off Ch 67 (address 60 + offset 7 -> index 66) must be 0 (stopped)
        let frames_paused = evaluate_frame(&mut data, 0.023);
        assert_eq!(frames_paused[&1][50], 175); // EL-230RGB Ch 1 = Static DMX
        assert_eq!(frames_paused[&1][66], 0); // BC-6 Ch 8 Motor = 0

        // When a show phase is active the laser stays on its static pattern
        // (dynamic patterns are never used) and the BC-6 motor runs
        data.active_phase_id = Some("phase-drop".to_string());
        let frames_active = evaluate_frame(&mut data, 0.023);
        assert_eq!(frames_active[&1][50], 175);
        assert!(frames_active[&1][66] > 0);

        // Laser Kill safety overrides even active drop + blinder flash
        data.live_performance.blinder_flash = true;
        data.live_performance.laser_kill = true;
        let frames_killed = evaluate_frame(&mut data, 0.023);
        assert_eq!(frames_killed[&1][50], 0);
    }

    #[test]
    fn laser_sweep_stays_inside_the_tilt_window() {
        let mut data = test_engine_data();
        let laser = data.project.patch.iter().find(|p| p.id == "laser-1").unwrap().clone();
        assert_eq!(laser.tilt_limit_dmx, Some([86, 116]));
        let tilt_idx = usize::from(laser.address) - 1 + 3;
        let speed_idx = usize::from(laser.address) - 1 + 4;
        let zoom_idx = usize::from(laser.address) - 1 + 6;

        // Default look sits in the middle of the window.
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        assert!((100..=102).contains(&frame[tilt_idx]), "got {}", frame[tilt_idx]);
        assert_eq!(frame[speed_idx], 0);
        assert_eq!(frame[zoom_idx], 0);

        // The up/down effect covers the window but never leaves it.
        data.manual_pauses_effects = false;
        for fx in &mut data.project.effects {
            fx.enabled = fx.id == "fx-laser-sweep";
        }
        let (mut lo, mut hi) = (255u8, 0u8);
        for _ in 0..800 {
            data.beat += 0.01; // advanced by the engine thread in the app
            let v = evaluate_frame(&mut data, 0.01)[&1][tilt_idx];
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(lo >= 86 && hi <= 116, "left the window: {lo}..{hi}");
        assert!(lo <= 88 && hi >= 114, "should use the window: {lo}..{hi}");

        // Even a base position far outside is clamped to the window edges.
        for (tilt, edge) in [(-15.0, 86u8), (15.0, 116u8)] {
            data.base_states.get_mut("laser-1").unwrap().tilt_deg = tilt;
            for fx in &mut data.project.effects {
                fx.enabled = false;
            }
            let mut v = 0;
            for _ in 0..50 {
                v = evaluate_frame(&mut data, 0.02)[&1][tilt_idx];
            }
            assert_eq!(v, edge);
        }
    }

    #[test]
    fn dmx_tester_overrides_channels_but_blackout_and_laser_kill_win() {
        let project = Project::demo_rig();
        let laser = project.patch.iter().find(|p| p.id == "laser-1").unwrap().clone();
        let base_states = default_base_states(&project);
        let mut data = EngineData {
            project,
            project_dir: PathBuf::from("."),
            base_states,
            overrides: HashMap::new(),
            blackout: false,
            mega_blackout: false,
            grand_master: 1.0,
            active_phase_id: None,
            manual_pauses_effects: true,
            live_performance: LivePerformanceState::default(),
            output_config: OutputConfig::default(),
            output_dirty: false,
            last_output_error: None,
            beat: 0.0,
            fps: 44.0,
            library: FixtureLibrary::in_memory(),
            dmx_test: None,
            mib_trackers: HashMap::new(),
        };
        let untouched = evaluate_frame(&mut data, 0.023)[&1];

        data.dmx_test = Some(DmxTestConfig {
            universe: 1,
            start_address: 1,
            values: vec![10, 20, 30],
            blackout_others: false,
        });
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        assert_eq!(&frame[0..3], &[10, 20, 30]);
        assert_eq!(frame[200..], untouched[200..], "other channels keep engine output");

        // Values past channel 512 are ignored instead of panicking.
        data.dmx_test = Some(DmxTestConfig {
            universe: 1,
            start_address: 511,
            values: vec![1, 2, 3, 4],
            blackout_others: true,
        });
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        assert_eq!(&frame[510..512], &[1, 2]);
        assert!(frame[..510].iter().all(|&v| v == 0), "blackout_others darkens the rest");

        // Laser kill keeps the laser dark even if the tester writes to it.
        let laser_base = usize::from(laser.address) - 1;
        data.dmx_test = Some(DmxTestConfig {
            universe: 1,
            start_address: laser.address,
            values: vec![200; 9],
            blackout_others: false,
        });
        data.live_performance.laser_kill = true;
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        assert!(frame[laser_base..laser_base + 9].iter().all(|&v| v == 0));
        data.live_performance.laser_kill = false;

        // MEGA BLACKOUT zeroes everything except the tester's channels.
        data.mega_blackout = true;
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        let tested = laser_base..laser_base + 9;
        assert!(frame[tested.clone()].iter().all(|&v| v == 200));
        assert!(
            frame.iter().enumerate().all(|(i, &v)| tested.contains(&i) || v == 0),
            "everything outside the tester window is 0"
        );
        data.dmx_test = None;
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        assert!(frame.iter().all(|&v| v == 0), "without tester: all 0");
        data.mega_blackout = false;

        // Blackout wins over the tester.
        data.blackout = true;
        data.dmx_test = Some(DmxTestConfig {
            universe: 1,
            start_address: 1,
            values: vec![255; 16],
            blackout_others: false,
        });
        let frame = evaluate_frame(&mut data, 0.023)[&1];
        assert_ne!(&frame[0..3], &[255, 255, 255]);
    }

    #[test]
    fn mounting_decides_forward_tilt() {
        assert!(is_hanging_mount([180.0, 0.0, 0.0]));
        assert!(!is_hanging_mount([0.0, 0.0, 0.0]));
        assert!(!is_hanging_mount([18.0, 0.0, 0.0]));
        assert!(is_hanging_mount([155.0, 0.0, -10.0]));

        let project = Project::default_mvp();
        let looks = default_base_states(&project);
        assert!(looks["muvy-1"].tilt_deg < 0.0, "hanging Muvy tilts forward with negative tilt");
        assert!(looks["tmh6-1"].tilt_deg > 0.0, "standing TMH tilts forward with positive tilt");
    }

    #[test]
    fn activating_project_ignores_stale_builtin_copies() {
        let mut data = EngineData {
            project: Project::default_mvp(),
            project_dir: PathBuf::from("."),
            base_states: HashMap::new(),
            overrides: HashMap::new(),
            blackout: false,
            mega_blackout: false,
            grand_master: 1.0,
            active_phase_id: None,
            manual_pauses_effects: true,
            live_performance: LivePerformanceState::default(),
            output_config: OutputConfig::default(),
            output_dirty: false,
            last_output_error: None,
            beat: 0.0,
            fps: 44.0,
            library: FixtureLibrary::in_memory(),
            dmx_test: None,
            mib_trackers: HashMap::new(),
        };

        // A project folder from before the library still carries an old copy
        // of a built-in profile plus one profile of its own.
        let mut legacy = Project::default_mvp();
        let laser_id = "laserworld-el-230rgb-mk2";
        for f in legacy.fixtures.iter_mut().filter(|f| f.id == laser_id) {
            f.modes[0].channels.iter_mut().for_each(|c| c.inverted = false);
        }
        let mut own = legacy.fixtures[0].clone();
        own.id = "acme-wash".into();
        legacy.fixtures.push(own);

        data.activate_project(legacy, PathBuf::from("."));

        let builtin = crate::model::library::builtin_fixtures()
            .into_iter()
            .find(|f| f.id == laser_id)
            .unwrap();
        let active = data.project.fixtures.iter().find(|f| f.id == laser_id).unwrap();
        assert_eq!(
            serde_json::to_value(active).unwrap(),
            serde_json::to_value(&builtin).unwrap()
        );
        assert!(data.project.fixtures.iter().any(|f| f.id == "acme-wash"));
        assert_eq!(data.base_states.len(), data.project.patch.len());

        // Saved looks are applied on activation and written back by sync_looks.
        let mut with_look = Project::default_mvp();
        let id = with_look.patch[0].id.clone();
        with_look.looks.insert(
            id.clone(),
            AbstractFixtureState { pan_deg: 33.0, ..AbstractFixtureState::default() },
        );
        with_look
            .looks
            .insert("gone".into(), AbstractFixtureState::default());
        data.activate_project(with_look, PathBuf::from("."));
        assert_eq!(data.base_states[&id].pan_deg, 33.0);
        assert!(!data.base_states.contains_key("gone"));
        data.base_states.get_mut(&id).unwrap().pan_deg = -12.0;
        data.sync_looks();
        assert_eq!(data.project.looks[&id].pan_deg, -12.0);
        assert_eq!(data.project.looks.len(), data.project.patch.len());
    }

}
