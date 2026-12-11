use serde::{Deserialize, Serialize};

pub const FIXTURE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FixtureType {
    MovingHead,
    Laser,
    StaticLight,
    LightBar,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutterRange {
    pub closed_value: u8,
    pub open_value: u8,
    pub strobe_start: u8,
    pub strobe_end: u8,
    pub strobe_min_hz: f32,
    pub strobe_max_hz: f32,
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
        }
    }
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
    /// Optional color wheel slots when role == ColorWheel
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_wheel_slots: Vec<ColorWheelSlot>,
    /// Optional shutter/strobe mapping when role == ShutterStrobe
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_range: Option<ShutterRange>,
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
}

impl FixtureProfile {
    pub fn find_mode(&self, mode_name: &str) -> Option<&FixtureMode> {
        self.modes
            .iter()
            .find(|m| m.name == mode_name)
            .or_else(|| self.modes.first())
    }

    /// Built-in 16-bit Moving Head Spot/Beam profile for out-of-the-box MVP usage
    pub fn default_moving_head() -> Self {
        Self {
            schema_version: FIXTURE_SCHEMA_VERSION,
            id: "beamline-mh-spot-16ch".to_string(),
            name: "Beamline MH-Spot 160".to_string(),
            manufacturer: "Beamline".to_string(),
            fixture_type: FixtureType::MovingHead,
            segment_count: 1,
            physical: PhysicalSpec {
                pan_range_deg: 540.0,
                tilt_range_deg: 270.0,
                pan_speed_deg_per_sec: 320.0,
                tilt_speed_deg_per_sec: 240.0,
                beam_angle_min_deg: 10.0,
                beam_angle_max_deg: 28.0,
                max_lumens: 12000.0,
            },
            modes: vec![FixtureMode {
                name: "13ch 16-bit".to_string(),
                channel_count: 13,
                channels: vec![
                    ChannelSpec {
                        name: "Pan".to_string(),
                        role: ChannelRole::Pan,
                        offset: 0,
                        fine_offset: Some(1),
                        segment: 0,
                        default_value: 128,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Tilt".to_string(),
                        role: ChannelRole::Tilt,
                        offset: 2,
                        fine_offset: Some(3),
                        segment: 0,
                        default_value: 128,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Dimmer".to_string(),
                        role: ChannelRole::Dimmer,
                        offset: 4,
                        fine_offset: Some(5),
                        segment: 0,
                        default_value: 0,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Shutter / Strobe".to_string(),
                        role: ChannelRole::ShutterStrobe,
                        offset: 6,
                        fine_offset: None,
                        segment: 0,
                        default_value: 255,
                        color_wheel_slots: vec![],
                        shutter_range: Some(ShutterRange {
                            closed_value: 0,
                            open_value: 255,
                            strobe_start: 16,
                            strobe_end: 239,
                            strobe_min_hz: 1.0,
                            strobe_max_hz: 18.0,
                        }),
                    },
                    ChannelSpec {
                        name: "Red".to_string(),
                        role: ChannelRole::Red,
                        offset: 7,
                        fine_offset: None,
                        segment: 0,
                        default_value: 255,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Green".to_string(),
                        role: ChannelRole::Green,
                        offset: 8,
                        fine_offset: None,
                        segment: 0,
                        default_value: 255,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Blue".to_string(),
                        role: ChannelRole::Blue,
                        offset: 9,
                        fine_offset: None,
                        segment: 0,
                        default_value: 255,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "White".to_string(),
                        role: ChannelRole::White,
                        offset: 10,
                        fine_offset: None,
                        segment: 0,
                        default_value: 0,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Zoom".to_string(),
                        role: ChannelRole::Zoom,
                        offset: 11,
                        fine_offset: None,
                        segment: 0,
                        default_value: 96,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                    ChannelSpec {
                        name: "Gobo".to_string(),
                        role: ChannelRole::Gobo,
                        offset: 12,
                        fine_offset: None,
                        segment: 0,
                        default_value: 0,
                        color_wheel_slots: vec![],
                        shutter_range: None,
                    },
                ],
            }],
            ofl_source: None,
        }
    }
}
