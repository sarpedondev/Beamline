use serde::{Deserialize, Serialize};

/// Abstract lighting attributes for a single fixture (independent of DMX channel layout).
/// Missing keys fall back to the defaults, so a hand-edited `looks.json` may be partial.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AbstractFixtureState {
    /// Master intensity 0.0..=1.0
    pub dimmer: f32,
    /// Shutter open/closed
    pub shutter_open: bool,
    /// Strobe frequency in Hz (0.0 = off / open)
    pub strobe_hz: f32,
    /// Target pan angle in degrees (-pan_range/2 .. +pan_range/2)
    pub pan_deg: f32,
    /// Target tilt angle in degrees (-tilt_range/2 .. +tilt_range/2)
    pub tilt_deg: f32,
    /// Normalized RGB color (0.0..=1.0)
    pub color: [f32; 3],
    /// Normalized zoom (0.0 = narrowest beam_angle_min, 1.0 = widest beam_angle_max)
    pub zoom: f32,
    /// Raw Gobo / Laser Pattern DMX value (0..=255)
    #[serde(default)]
    pub gobo: u8,
}

impl Default for AbstractFixtureState {
    fn default() -> Self {
        Self {
            dimmer: 0.8,
            shutter_open: true,
            strobe_hz: 0.0,
            pan_deg: 0.0,
            tilt_deg: -35.0,
            color: [0.35, 0.75, 1.0],
            zoom: 0.35,
            gobo: 0,
        }
    }
}

/// Optional manual override per attribute (None = inherit from base/effects).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureOverride {
    pub dimmer: Option<f32>,
    pub shutter_open: Option<bool>,
    pub strobe_hz: Option<f32>,
    pub pan_deg: Option<f32>,
    pub tilt_deg: Option<f32>,
    pub color: Option<[f32; 3]>,
    pub zoom: Option<f32>,
    #[serde(default)]
    pub gobo: Option<u8>,
}

impl FixtureOverride {
    pub fn apply_to(&self, state: &mut AbstractFixtureState) {
        if let Some(v) = self.dimmer {
            state.dimmer = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.shutter_open {
            state.shutter_open = v;
        }
        if let Some(v) = self.strobe_hz {
            state.strobe_hz = v.max(0.0);
        }
        if let Some(v) = self.pan_deg {
            state.pan_deg = v;
        }
        if let Some(v) = self.tilt_deg {
            state.tilt_deg = v;
        }
        if let Some(c) = self.color {
            state.color = [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)];
        }
        if let Some(v) = self.zoom {
            state.zoom = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.gobo {
            state.gobo = v;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    /// Relative circular pan/tilt movement around current base position
    PanTiltCircle,
    /// Relative figure-eight (Lissajous) pan/tilt movement
    PanTiltFigure8,
    /// Up/down sweep (tilt only) around the base position
    TiltSweep,
    /// Left/right sweep (pan only) around the base position
    PanSweep,
    /// Sinusoidal dimmer pulse modulated over current intensity
    DimmerPulse,
    /// Smooth HSV rainbow color cycle
    ColorRainbow,
    /// Strobe trigger layer
    Strobe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectLayer {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub kind: EffectKind,
    #[serde(default)]
    pub enabled: bool,
    /// Target group filter (empty = all fixtures)
    #[serde(default)]
    pub target_groups: Vec<String>,
    /// Cycles per beat (e.g. 0.25 = 1 cycle per 4-beat bar)
    #[serde(default = "default_effect_speed")]
    pub speed_cycles_per_beat: f32,
    /// Effect amplitude (degrees for Pan/Tilt, depth 0..1 for Dimmer, Hz for Strobe)
    pub size: f32,
    /// Blend strength 0.0..=1.0
    #[serde(default = "default_effect_mix")]
    pub mix: f32,
    /// Phase spread across fixtures in degrees (0..360)
    #[serde(default)]
    pub phase_spread_deg: f32,
    /// Priority order (higher applies later)
    #[serde(default)]
    pub priority: i32,
}

fn default_effect_speed() -> f32 {
    0.25
}

fn default_effect_mix() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MibConfig {
    pub enabled: bool,
    /// Extra safety lead time in seconds on top of mechanical travel time
    pub lead_time_sec: f32,
    /// Angular delta threshold in degrees before Move-in-Black activates on a sudden jump
    pub jump_threshold_deg: f32,
}

impl Default for MibConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            lead_time_sec: 0.15,
            jump_threshold_deg: 20.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageConfig {
    pub width_m: f32,
    pub depth_m: f32,
    pub height_m: f32,
    pub haze_density: f32,
}

impl Default for StageConfig {
    fn default() -> Self {
        Self {
            width_m: 10.0,
            depth_m: 8.0,
            height_m: 5.5,
            haze_density: 0.45,
        }
    }
}

/// Live performance overrides (momentary flashes & safety toggles) that sit above effects
/// without mutating base fixture states.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePerformanceState {
    /// Momentary full-rig white strobe burst
    pub strobe_flash: bool,
    /// Momentary warm-white audience blinder (100% intensity, no strobe)
    pub blinder_flash: bool,
    /// Momentary cold-white full punch
    pub white_flash: bool,
    /// Latching safety kill that forces all laser fixtures completely off (DMX 0)
    pub laser_kill: bool,
    /// Latching freeze that pauses beat clock & auto-motion
    pub freeze: bool,
}
