use serde::{Deserialize, Serialize};

pub const FIXTURE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FixtureType {
    MovingHead,
    Laser,
    StaticLight,
    LightBar,
    BeamEffect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalSpec {
    /// Total pan travel range in degrees (e.g. 540.0 -> -270..+270)
    pub pan_range_deg: f32,
    /// Total tilt travel range in degrees (e.g. 270.0 -> -135..+135)
    pub tilt_range_deg: f32,
    /// Maximum mechanical pan speed in degrees/second
    pub pan_speed_deg_per_sec: f32,
    /// Maximum mechanical tilt speed in degrees/second
    pub tilt_speed_deg_per_sec: f32,
    /// Minimum beam angle in degrees (or fixed beam angle when min == max)
    pub beam_angle_min_deg: f32,
    /// Maximum beam angle in degrees (zoomed out)
    pub beam_angle_max_deg: f32,
    /// Approximate luminous output for visualizer scaling
    pub max_lumens: f32,
}

impl Default for PhysicalSpec {
    fn default() -> Self {
        Self {
            pan_range_deg: 540.0,
            tilt_range_deg: 270.0,
            pan_speed_deg_per_sec: 360.0,
            tilt_speed_deg_per_sec: 270.0,
            beam_angle_min_deg: 12.0,
            beam_angle_max_deg: 28.0,
            max_lumens: 10000.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChannelRole {
    Dimmer,
    ShutterStrobe,
    /// Combined dimmer + strobe channel (e.g. Eurolite TMH-6 Ch 6 with inverted 8..134 dimmer)
    DimmerStrobeCombo,
    /// Laser operating mode channel (0..49 off, 150..199 static DMX, 200..255 dynamic DMX)
    LaserMode,
    Pan,
    Tilt,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    ColorWheel,
    Zoom,
    Focus,
    Gobo,
    Speed,
    Motor,
    Control,
    Generic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorWheelSlot {
    pub name: String,
    pub dmx_start: u8,
    pub dmx_end: u8,
    pub rgb: [u8; 3],
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutterRange {
    pub closed_value: u8,
    pub open_value: u8,
    pub strobe_start: u8,
    pub strobe_end: u8,
    pub strobe_min_hz: f32,
    pub strobe_max_hz: f32,
    /// False for strobe-only channels where DMX 0 means "open / no strobe" (e.g. Purelight Muvy Spot One, Eurolite BC-6)
    #[serde(default = "default_true")]
    pub has_closed_state: bool,
}

impl Default for ShutterRange {
    fn default() -> Self {
        Self {
            closed_value: 0,
            open_value: 255,
            strobe_start: 16,
            strobe_end: 239,
            strobe_min_hz: 1.0,
            strobe_max_hz: 20.0,
            has_closed_state: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DimmerStrobeSpec {
    pub closed_end: u8,
    pub dimmer_start: u8,
    pub dimmer_end: u8,
    /// If true, dimmer_start = 100% and dimmer_end = 0% (Eurolite TMH-6 behavior)
    pub dimmer_inverted: bool,
    pub strobe_start: u8,
    pub strobe_end: u8,
    pub strobe_min_hz: f32,
    pub strobe_max_hz: f32,
    pub open_start: u8,
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelSpec {
    /// Human-readable channel label
    pub name: String,
    pub role: ChannelRole,
    /// 0-based channel offset within the mode for the coarse (or 8-bit) byte
    pub offset: u16,
    /// Optional 0-based channel offset for the 16-bit fine byte
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fine_offset: Option<u16>,
    /// Segment / pixel index (0 for main fixture or single-cell fixtures)
    #[serde(default)]
    pub segment: u16,
    /// Default DMX value when idle (0..255)
    #[serde(default)]
    pub default_value: u8,
    /// If true, DMX 0 maps to 100% / max physical value and DMX 255 to 0% / min (e.g. Laserworld Zoom/Size)
    #[serde(default, skip_serializing_if = "is_false")]
    pub inverted: bool,
    /// Always send this DMX value, whatever the fixture state says (e.g. a
    /// laser's scan speed or zoom pinned to one setting).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_value: Option<u8>,
    /// Optional color wheel slots when role == ColorWheel
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_wheel_slots: Vec<ColorWheelSlot>,
    /// Optional shutter/strobe mapping when role == ShutterStrobe
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_range: Option<ShutterRange>,
    /// Optional combined dimmer/strobe mapping when role == DimmerStrobeCombo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimmer_strobe: Option<DimmerStrobeSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureMode {
    pub name: String,
    pub channel_count: u16,
    pub channels: Vec<ChannelSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureProfile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub fixture_type: FixtureType,
    /// Number of independently controllable pixel segments (1 for regular fixtures, N for light bars)
    pub segment_count: u16,
    pub physical: PhysicalSpec,
    pub modes: Vec<FixtureMode>,
    /// Optional reference to OFL source key (e.g. "stairville/mh-x25")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ofl_source: Option<String>,
    /// Optional notes about estimated values or hardware DIP/menu settings
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl FixtureProfile {
    pub fn find_mode(&self, mode_name: &str) -> Option<&FixtureMode> {
        self.modes
            .iter()
            .find(|m| m.name == mode_name)
            .or_else(|| self.modes.first())
    }
}
