use std::collections::HashMap;

use serde::Deserialize;
use thiserror::Error;

use super::fixture::{
    ChannelRole, ChannelSpec, ColorWheelSlot, FIXTURE_SCHEMA_VERSION, FixtureMode, FixtureProfile,
    FixtureType, PhysicalSpec, ShutterRange,
};

#[derive(Debug, Error)]
pub enum OflError {
    #[error("Ungültiges OFL-JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("OFL-Fixture enthält keine Modes")]
    NoModes,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflFixture {
    name: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    physical: Option<OflPhysical>,
    #[serde(default)]
    available_channels: HashMap<String, OflChannel>,
    #[serde(default)]
    modes: Vec<OflMode>,
    #[serde(default)]
    matrix: Option<serde_json::Value>,
    #[serde(default)]
    wheels: HashMap<String, OflWheel>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflPhysical {
    #[serde(default)]
    lens: Option<OflLens>,
    #[serde(default)]
    bulb: Option<OflBulb>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflLens {
    #[serde(default)]
    degrees_min_max: Option<[f32; 2]>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflBulb {
    #[serde(default)]
    lumens: Option<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflChannel {
    #[serde(default)]
    fine_channel_aliases: Vec<String>,
    #[serde(default)]
    default_value: Option<serde_json::Value>,
    #[serde(default)]
    capability: Option<OflCapability>,
    #[serde(default)]
    capabilities: Vec<OflCapability>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflCapability {
    #[serde(rename = "type")]
    cap_type: String,
    #[serde(default)]
    dmx_range: Option<[u8; 2]>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    colors: Option<Vec<String>>,
    #[serde(default)]
    shutter_effect: Option<String>,
    #[serde(default)]
    angle_start: Option<String>,
    #[serde(default)]
    angle_end: Option<String>,
    #[serde(default)]
    wheel: Option<String>,
    #[serde(default)]
    slot_number: Option<usize>,
    #[serde(default)]
    comment: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflWheel {
    #[serde(default)]
    slots: Vec<OflWheelSlot>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflWheelSlot {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    colors: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OflMode {
    name: String,
    channels: Vec<Option<serde_json::Value>>,
}

/// Import an Open Fixture Library (OFL) JSON string into a normalized Beamline `FixtureProfile`.
pub fn import_ofl_json(
    json_str: &str,
    manufacturer_hint: Option<&str>,
    source_key: Option<String>,
) -> Result<FixtureProfile, OflError> {
    let ofl: OflFixture = serde_json::from_str(json_str)?;
    if ofl.modes.is_empty() {
        return Err(OflError::NoModes);
    }

    let fixture_type = detect_fixture_type(&ofl.categories, ofl.matrix.is_some());
    let mut physical = PhysicalSpec::default();
    if let Some(p) = &ofl.physical {
        if let Some(lens) = &p.lens {
            if let Some([min_deg, max_deg]) = lens.degrees_min_max {
                physical.beam_angle_min_deg = min_deg.max(1.0);
                physical.beam_angle_max_deg = max_deg.max(physical.beam_angle_min_deg);
            }
        }
        if let Some(bulb) = &p.bulb {
            if let Some(lumens) = bulb.lumens {
                physical.max_lumens = lumens.max(100.0);
            }
        }
    }

    // Build reverse lookup: fine alias name -> parent coarse channel key
    let mut fine_to_coarse: HashMap<String, String> = HashMap::new();
    for (ch_name, ch_def) in &ofl.available_channels {
        for alias in &ch_def.fine_channel_aliases {
            fine_to_coarse.insert(alias.clone(), ch_name.clone());
        }
        // Extract Pan/Tilt angle spans from capabilities if provided
        let all_caps = collect_capabilities(ch_def);
        for cap in all_caps {
            if cap.cap_type == "Pan" {
                if let Some(span) = parse_angle_span(&cap.angle_start, &cap.angle_end) {
                    physical.pan_range_deg = span;
                }
            } else if cap.cap_type == "Tilt" {
                if let Some(span) = parse_angle_span(&cap.angle_start, &cap.angle_end) {
                    physical.tilt_range_deg = span;
                }
            }
        }
    }

    let mut modes = Vec::with_capacity(ofl.modes.len());
    for mode in &ofl.modes {
        let mut channel_specs: Vec<ChannelSpec> = Vec::new();
        let mut coarse_index_by_name: HashMap<String, usize> = HashMap::new();
        let mut pending_fines: Vec<(String, u16)> = Vec::new();

        for (idx, ch_entry) in mode.channels.iter().enumerate() {
            let offset = idx as u16;
            let Some(val) = ch_entry else {
                continue;
            };
            let Some(ch_name) = val.as_str() else {
                // Matrix insert blocks can be skipped or handled in future matrix expansion
                continue;
            };

            if let Some(parent_name) = fine_to_coarse.get(ch_name) {
                pending_fines.push((parent_name.clone(), offset));
                continue;
            }

            let spec = if let Some(ch_def) = ofl.available_channels.get(ch_name) {
                build_channel_spec(ch_name, offset, ch_def, &ofl.wheels)
            } else {
                ChannelSpec {
                    name: ch_name.to_string(),
                    role: infer_role_from_name(ch_name),
                    offset,
                    fine_offset: None,
                    segment: 0,
                    default_value: 0,
                    inverted: false,
                    fixed_value: None,
                    color_wheel_slots: vec![],
                    shutter_range: None,
                    dimmer_strobe: None,
                }
            };

            coarse_index_by_name.insert(ch_name.to_string(), channel_specs.len());
            channel_specs.push(spec);
        }

        // Attach 16-bit fine offsets onto their parent coarse channels
        for (parent_name, fine_offset) in pending_fines {
            if let Some(&spec_idx) = coarse_index_by_name.get(&parent_name) {
                channel_specs[spec_idx].fine_offset = Some(fine_offset);
            }
        }

        modes.push(FixtureMode {
            name: mode.name.clone(),
            channel_count: mode.channels.len() as u16,
            channels: channel_specs,
        });
    }

    let manufacturer = manufacturer_hint
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Imported (OFL)")
        .to_string();

    let slug = slugify(&format!("{}-{}", manufacturer, ofl.name));

    Ok(FixtureProfile {
        schema_version: FIXTURE_SCHEMA_VERSION,
        id: slug,
        name: ofl.name,
        manufacturer,
        fixture_type,
        segment_count: 1,
        physical,
        modes,
        ofl_source: source_key,
        notes: None,
    })
}

fn detect_fixture_type(categories: &[String], has_matrix: bool) -> FixtureType {
    for cat in categories {
        let lower = cat.to_lowercase();
        if lower.contains("moving head") || lower.contains("scanner") {
            return FixtureType::MovingHead;
        }
        if lower.contains("laser") {
            return FixtureType::Laser;
        }
        if lower.contains("pixel bar") || lower.contains("led bar") {
            return FixtureType::LightBar;
        }
    }
    if has_matrix {
        return FixtureType::LightBar;
    }
    FixtureType::StaticLight
}

fn collect_capabilities(ch: &OflChannel) -> Vec<&OflCapability> {
    let mut caps = Vec::new();
    if let Some(c) = &ch.capability {
        caps.push(c);
    }
    caps.extend(ch.capabilities.iter());
    caps
}

fn build_channel_spec(
    name: &str,
    offset: u16,
    ch: &OflChannel,
    wheels: &HashMap<String, OflWheel>,
) -> ChannelSpec {
    let caps = collect_capabilities(ch);
    let mut role = infer_role_from_capabilities(&caps).unwrap_or_else(|| infer_role_from_name(name));
    let mut color_wheel_slots = Vec::new();
    let mut shutter_range = None;

    if role == ChannelRole::ColorWheel {
        for cap in &caps {
            if let Some([start, end]) = cap.dmx_range {
                if let Some(rgb) = extract_cap_rgb(cap, wheels) {
                    let label = cap
                        .comment
                        .clone()
                        .or_else(|| {
                            cap.wheel
                                .as_deref()
                                .and_then(|w| wheels.get(w))
                                .and_then(|w| cap.slot_number.and_then(|n| w.slots.get(n.saturating_sub(1))))
                                .and_then(|s| s.name.clone())
                        })
                        .unwrap_or_else(|| format!("Slot {}", color_wheel_slots.len() + 1));
                    color_wheel_slots.push(ColorWheelSlot {
                        name: label,
                        dmx_start: start,
                        dmx_end: end,
                        rgb,
                    });
                }
            }
        }
    }

    if role == ChannelRole::ShutterStrobe {
        let mut sr = ShutterRange::default();
        let mut found_any = false;
        for cap in &caps {
            if cap.cap_type == "ShutterStrobe" {
                let [start, end] = cap.dmx_range.unwrap_or([0, 255]);
                match cap.shutter_effect.as_deref() {
                    Some("Closed") => {
                        sr.closed_value = start;
                        found_any = true;
                    }
                    Some("Open") => {
                        sr.open_value = start.saturating_add(end.saturating_sub(start) / 2);
                        found_any = true;
                    }
                    Some("Strobe") => {
                        sr.strobe_start = start;
                        sr.strobe_end = end;
                        found_any = true;
                    }
                    _ => {}
                }
            }
        }
        if found_any {
            shutter_range = Some(sr);
        }
    }

    // Parse default value (handles integer or percentage string like "50%")
    let default_value = parse_default_dmx(&ch.default_value, role);
    if role == ChannelRole::Generic && !color_wheel_slots.is_empty() {
        role = ChannelRole::ColorWheel;
    }

    ChannelSpec {
        name: name.to_string(),
        role,
        offset,
        fine_offset: None,
        segment: 0,
        default_value,
        inverted: false,
        fixed_value: None,
        color_wheel_slots,
        shutter_range,
        dimmer_strobe: None,
    }
}

fn infer_role_from_capabilities(caps: &[&OflCapability]) -> Option<ChannelRole> {
    for cap in caps {
        match cap.cap_type.as_str() {
            "Pan" => return Some(ChannelRole::Pan),
            "Tilt" => return Some(ChannelRole::Tilt),
            "Intensity" => return Some(ChannelRole::Dimmer),
            "ShutterStrobe" => return Some(ChannelRole::ShutterStrobe),
            "Zoom" => return Some(ChannelRole::Zoom),
            "Focus" => return Some(ChannelRole::Focus),
            "PanTiltSpeed" => return Some(ChannelRole::Speed),
            "WheelSlot" if cap.wheel.as_deref().map(|w| w.to_lowercase().contains("color")).unwrap_or(false) => {
                return Some(ChannelRole::ColorWheel);
            }
            "ColorPreset" => return Some(ChannelRole::ColorWheel),
            "WheelSlot" => return Some(ChannelRole::Gobo),
            "ColorIntensity" => {
                return match cap.color.as_deref() {
                    Some("Red") => Some(ChannelRole::Red),
                    Some("Green") => Some(ChannelRole::Green),
                    Some("Blue") => Some(ChannelRole::Blue),
                    Some("White") | Some("Warm White") | Some("Cold White") => Some(ChannelRole::White),
                    Some("Amber") => Some(ChannelRole::Amber),
                    Some("UV") => Some(ChannelRole::Uv),
                    _ => Some(ChannelRole::Generic),
                };
            }
            "Maintenance" => return Some(ChannelRole::Control),
            _ => {}
        }
    }
    None
}

fn infer_role_from_name(name: &str) -> ChannelRole {
    let lower = name.to_lowercase();
    if lower.contains("pan") && !lower.contains("speed") {
        ChannelRole::Pan
    } else if lower.contains("tilt") && !lower.contains("speed") {
        ChannelRole::Tilt
    } else if lower.contains("dimmer") || lower.contains("intensity") {
        ChannelRole::Dimmer
    } else if lower.contains("shutter") || lower.contains("strobe") {
        ChannelRole::ShutterStrobe
    } else if lower == "red" || lower.starts_with("red ") {
        ChannelRole::Red
    } else if lower == "green" || lower.starts_with("green ") {
        ChannelRole::Green
    } else if lower == "blue" || lower.starts_with("blue ") {
        ChannelRole::Blue
    } else if lower == "white" || lower.starts_with("white ") {
        ChannelRole::White
    } else if lower.contains("color") || lower.contains("colour") {
        ChannelRole::ColorWheel
    } else if lower.contains("zoom") {
        ChannelRole::Zoom
    } else if lower.contains("gobo") {
        ChannelRole::Gobo
    } else if lower.contains("speed") {
        ChannelRole::Speed
    } else {
        ChannelRole::Generic
    }
}

fn extract_cap_rgb(cap: &OflCapability, wheels: &HashMap<String, OflWheel>) -> Option<[u8; 3]> {
    if let Some(colors) = &cap.colors {
        if let Some(first) = colors.first() {
            if let Some(rgb) = parse_hex_rgb(first) {
                return Some(rgb);
            }
        }
    }
    if let (Some(wheel_name), Some(slot_num)) = (&cap.wheel, cap.slot_number) {
        if let Some(wheel) = wheels.get(wheel_name) {
            if let Some(slot) = wheel.slots.get(slot_num.saturating_sub(1)) {
                if let Some(colors) = &slot.colors {
                    if let Some(first) = colors.first() {
                        if let Some(rgb) = parse_hex_rgb(first) {
                            return Some(rgb);
                        }
                    }
                }
            }
        }
    }
    None
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}

fn parse_angle_span(start: &Option<String>, end: &Option<String>) -> Option<f32> {
    let a = parse_deg(start.as_deref()?)?;
    let b = parse_deg(end.as_deref()?)?;
    let span = (b - a).abs();
    if span > 1.0 { Some(span) } else { None }
}

fn parse_deg(s: &str) -> Option<f32> {
    s.trim().strip_suffix("deg").unwrap_or(s.trim()).parse::<f32>().ok()
}

fn parse_default_dmx(val: &Option<serde_json::Value>, role: ChannelRole) -> u8 {
    match val {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0).min(255) as u8,
        Some(serde_json::Value::String(s)) => {
            if let Some(pct) = s.trim().strip_suffix('%') {
                if let Ok(v) = pct.parse::<f32>() {
                    return ((v.clamp(0.0, 100.0) / 100.0) * 255.0).round() as u8;
                }
            }
            0
        }
        _ => match role {
            ChannelRole::Pan | ChannelRole::Tilt => 128,
            ChannelRole::ShutterStrobe => 255,
            _ => 0,
        },
    }
}

fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_ofl_moving_head_with_16bit_and_color_wheel() {
        let sample = r##"{
          "name": "MH-X25 LED",
          "categories": ["Moving Head"],
          "physical": {
            "lens": { "degreesMinMax": [14, 14] },
            "bulb": { "lumens": 4500 }
          },
          "wheels": {
            "Color Wheel": {
              "slots": [
                { "name": "Open", "colors": ["#ffffff"] },
                { "name": "Red", "colors": ["#ff0000"] },
                { "name": "Blue", "colors": ["#0000ff"] }
              ]
            }
          },
          "availableChannels": {
            "Pan": {
              "fineChannelAliases": ["Pan fine"],
              "defaultValue": "50%",
              "capability": { "type": "Pan", "angleStart": "0deg", "angleEnd": "540deg" }
            },
            "Tilt": {
              "fineChannelAliases": ["Tilt fine"],
              "defaultValue": "50%",
              "capability": { "type": "Tilt", "angleStart": "0deg", "angleEnd": "270deg" }
            },
            "Dimmer": {
              "capability": { "type": "Intensity" }
            },
            "Shutter": {
              "capabilities": [
                { "dmxRange": [0, 7], "type": "ShutterStrobe", "shutterEffect": "Closed" },
                { "dmxRange": [8, 15], "type": "ShutterStrobe", "shutterEffect": "Open" },
                { "dmxRange": [16, 131], "type": "ShutterStrobe", "shutterEffect": "Strobe" }
              ]
            },
            "Color": {
              "capabilities": [
                { "dmxRange": [0, 9], "type": "WheelSlot", "wheel": "Color Wheel", "slotNumber": 1 },
                { "dmxRange": [10, 19], "type": "WheelSlot", "wheel": "Color Wheel", "slotNumber": 2 },
                { "dmxRange": [20, 29], "type": "WheelSlot", "wheel": "Color Wheel", "slotNumber": 3 }
              ]
            }
          },
          "modes": [
            {
              "name": "7-channel",
              "channels": ["Pan", "Pan fine", "Tilt", "Tilt fine", "Dimmer", "Shutter", "Color"]
            }
          ]
        }"##;

        let profile = import_ofl_json(sample, Some("Stairville"), Some("stairville/mh-x25".into())).unwrap();
        assert_eq!(profile.fixture_type, FixtureType::MovingHead);
        assert_eq!(profile.physical.pan_range_deg, 540.0);
        assert_eq!(profile.physical.tilt_range_deg, 270.0);
        assert_eq!(profile.physical.beam_angle_min_deg, 14.0);
        assert_eq!(profile.modes.len(), 1);
        let mode = &profile.modes[0];
        assert_eq!(mode.channel_count, 7);

        let pan = mode.channels.iter().find(|c| c.role == ChannelRole::Pan).unwrap();
        assert_eq!(pan.offset, 0);
        assert_eq!(pan.fine_offset, Some(1));

        let color = mode.channels.iter().find(|c| c.role == ChannelRole::ColorWheel).unwrap();
        assert_eq!(color.color_wheel_slots.len(), 3);
        assert_eq!(color.color_wheel_slots[1].rgb, [255, 0, 0]);

        let shutter = mode.channels.iter().find(|c| c.role == ChannelRole::ShutterStrobe).unwrap();
        let sr = shutter.shutter_range.as_ref().unwrap();
        assert_eq!(sr.closed_value, 0);
        assert_eq!(sr.strobe_start, 16);
    }
}
