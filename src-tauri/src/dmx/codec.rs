use crate::model::fixture::{ChannelRole, ColorWheelSlot, FixtureProfile, ShutterRange};
use crate::model::patch::PatchEntry;
use crate::model::state::AbstractFixtureState;

/// Encode an abstract fixture state into a 512-byte DMX universe buffer using the fixture's channel layout.
pub fn encode_fixture_to_dmx(
    state: &AbstractFixtureState,
    patch: &PatchEntry,
    profile: &FixtureProfile,
    universe_buf: &mut [u8; 512],
) {
    let Some(mode) = profile.find_mode(&patch.mode_name) else {
        return;
    };
    let base = patch.address.saturating_sub(1) as usize;
    if base >= 512 {
        return;
    }

    let has_white = mode.channels.iter().any(|c| c.role == ChannelRole::White);
    let (r, g, b, w) = if has_white {
        let min_rgb = state.color[0].min(state.color[1]).min(state.color[2]);
        (
            (state.color[0] - min_rgb).clamp(0.0, 1.0),
            (state.color[1] - min_rgb).clamp(0.0, 1.0),
            (state.color[2] - min_rgb).clamp(0.0, 1.0),
            min_rgb.clamp(0.0, 1.0),
        )
    } else {
        (state.color[0], state.color[1], state.color[2], 0.0)
    };

    for ch in &mode.channels {
        let coarse_idx = base + ch.offset as usize;
        if coarse_idx >= 512 {
            continue;
        }
        let fine_idx = ch.fine_offset.map(|f| base + f as usize).filter(|&i| i < 512);

        match ch.role {
            ChannelRole::Pan => {
                let half = (profile.physical.pan_range_deg * 0.5).max(1.0);
                let mut deg = state.pan_deg + patch.pan_offset_deg;
                if patch.pan_invert {
                    deg = -deg;
                }
                let norm = ((deg / half) * 0.5 + 0.5).clamp(0.0, 1.0);
                write_value(universe_buf, coarse_idx, fine_idx, norm);
            }
            ChannelRole::Tilt => {
                let half = (profile.physical.tilt_range_deg * 0.5).max(1.0);
                let mut deg = state.tilt_deg + patch.tilt_offset_deg;
                if patch.tilt_invert {
                    deg = -deg;
                }
                let norm = ((deg / half) * 0.5 + 0.5).clamp(0.0, 1.0);
                write_value(universe_buf, coarse_idx, fine_idx, norm);
            }
            ChannelRole::Dimmer => {
                write_value(universe_buf, coarse_idx, fine_idx, state.dimmer.clamp(0.0, 1.0));
            }
            ChannelRole::ShutterStrobe => {
                let sr = ch.shutter_range.clone().unwrap_or_default();
                universe_buf[coarse_idx] = encode_shutter(state.shutter_open, state.strobe_hz, &sr);
            }
            ChannelRole::Red => {
                write_value(universe_buf, coarse_idx, fine_idx, r);
            }
            ChannelRole::Green => {
                write_value(universe_buf, coarse_idx, fine_idx, g);
            }
            ChannelRole::Blue => {
                write_value(universe_buf, coarse_idx, fine_idx, b);
            }
            ChannelRole::White => {
                write_value(universe_buf, coarse_idx, fine_idx, w);
            }
            ChannelRole::ColorWheel => {
                universe_buf[coarse_idx] = encode_color_wheel(state.color, &ch.color_wheel_slots);
            }
            ChannelRole::Zoom => {
                write_value(universe_buf, coarse_idx, fine_idx, state.zoom.clamp(0.0, 1.0));
            }
            _ => {
                universe_buf[coarse_idx] = ch.default_value;
            }
        }
    }
}

/// Decode a 512-byte DMX universe buffer back into an abstract fixture state (used for verification/visualizer parity).
pub fn decode_fixture_from_dmx(
    universe_buf: &[u8; 512],
    patch: &PatchEntry,
    profile: &FixtureProfile,
) -> AbstractFixtureState {
    let mut state = AbstractFixtureState {
        dimmer: 1.0,
        shutter_open: true,
        strobe_hz: 0.0,
        pan_deg: 0.0,
        tilt_deg: 0.0,
        color: [1.0, 1.0, 1.0],
        zoom: 0.5,
    };

    let Some(mode) = profile.find_mode(&patch.mode_name) else {
        return state;
    };
    let base = patch.address.saturating_sub(1) as usize;
    if base >= 512 {
        return state;
    }

    let mut has_rgb = false;
    let mut rgb = [0.0f32; 3];
    let mut white = 0.0f32;

    for ch in &mode.channels {
        let coarse_idx = base + ch.offset as usize;
        if coarse_idx >= 512 {
            continue;
        }
        let fine_idx = ch.fine_offset.map(|f| base + f as usize).filter(|&i| i < 512);

        match ch.role {
            ChannelRole::Pan => {
                let norm = read_value(universe_buf, coarse_idx, fine_idx);
                let half = (profile.physical.pan_range_deg * 0.5).max(1.0);
                let mut deg = (norm * 2.0 - 1.0) * half;
                if patch.pan_invert {
                    deg = -deg;
                }
                state.pan_deg = deg - patch.pan_offset_deg;
            }
            ChannelRole::Tilt => {
                let norm = read_value(universe_buf, coarse_idx, fine_idx);
                let half = (profile.physical.tilt_range_deg * 0.5).max(1.0);
                let mut deg = (norm * 2.0 - 1.0) * half;
                if patch.tilt_invert {
                    deg = -deg;
                }
                state.tilt_deg = deg - patch.tilt_offset_deg;
            }
            ChannelRole::Dimmer => {
                state.dimmer = read_value(universe_buf, coarse_idx, fine_idx);
            }
            ChannelRole::ShutterStrobe => {
                let sr = ch.shutter_range.clone().unwrap_or_default();
                let val = universe_buf[coarse_idx];
                if val == sr.closed_value || (val < sr.strobe_start && val != sr.open_value) {
                    state.shutter_open = false;
                    state.strobe_hz = 0.0;
                } else if val >= sr.strobe_start && val <= sr.strobe_end {
                    state.shutter_open = true;
                    let span = (sr.strobe_end.saturating_sub(sr.strobe_start)).max(1) as f32;
                    let t = (val - sr.strobe_start) as f32 / span;
                    state.strobe_hz = sr.strobe_min_hz + t * (sr.strobe_max_hz - sr.strobe_min_hz);
                } else {
                    state.shutter_open = true;
                    state.strobe_hz = 0.0;
                }
            }
            ChannelRole::Red => {
                has_rgb = true;
                rgb[0] = read_value(universe_buf, coarse_idx, fine_idx);
            }
            ChannelRole::Green => {
                has_rgb = true;
                rgb[1] = read_value(universe_buf, coarse_idx, fine_idx);
            }
            ChannelRole::Blue => {
                has_rgb = true;
                rgb[2] = read_value(universe_buf, coarse_idx, fine_idx);
            }
            ChannelRole::White => {
                white = read_value(universe_buf, coarse_idx, fine_idx);
            }
            ChannelRole::ColorWheel => {
                let val = universe_buf[coarse_idx];
                if let Some(slot) = ch
                    .color_wheel_slots
                    .iter()
                    .find(|s| val >= s.dmx_start && val <= s.dmx_end)
                {
                    state.color = [
                        slot.rgb[0] as f32 / 255.0,
                        slot.rgb[1] as f32 / 255.0,
                        slot.rgb[2] as f32 / 255.0,
                    ];
                }
            }
            ChannelRole::Zoom => {
                state.zoom = read_value(universe_buf, coarse_idx, fine_idx);
            }
            _ => {}
        }
    }

    if has_rgb {
        state.color = [
            (rgb[0] + white).clamp(0.0, 1.0),
            (rgb[1] + white).clamp(0.0, 1.0),
            (rgb[2] + white).clamp(0.0, 1.0),
        ];
    }

    state
}

fn write_value(buf: &mut [u8; 512], coarse_idx: usize, fine_idx: Option<usize>, norm: f32) {
    let clamped = norm.clamp(0.0, 1.0);
    if let Some(f_idx) = fine_idx {
        let v16 = (clamped * 65535.0).round() as u16;
        buf[coarse_idx] = (v16 >> 8) as u8;
        buf[f_idx] = (v16 & 0xFF) as u8;
    } else {
        buf[coarse_idx] = (clamped * 255.0).round() as u8;
    }
}

fn read_value(buf: &[u8; 512], coarse_idx: usize, fine_idx: Option<usize>) -> f32 {
    if let Some(f_idx) = fine_idx {
        let v16 = ((buf[coarse_idx] as u16) << 8) | (buf[f_idx] as u16);
        v16 as f32 / 65535.0
    } else {
        buf[coarse_idx] as f32 / 255.0
    }
}

fn encode_shutter(open: bool, strobe_hz: f32, sr: &ShutterRange) -> u8 {
    if !open {
        return sr.closed_value;
    }
    if strobe_hz > 0.05 {
        let t = ((strobe_hz - sr.strobe_min_hz) / (sr.strobe_max_hz - sr.strobe_min_hz).max(0.1))
            .clamp(0.0, 1.0);
        let span = sr.strobe_end.saturating_sub(sr.strobe_start) as f32;
        return sr.strobe_start.saturating_add((t * span).round() as u8);
    }
    sr.open_value
}

fn encode_color_wheel(rgb: [f32; 3], slots: &[ColorWheelSlot]) -> u8 {
    if slots.is_empty() {
        return 0;
    }
    let tr = rgb[0] * 255.0;
    let tg = rgb[1] * 255.0;
    let tb = rgb[2] * 255.0;
    let mut best_dist = f32::MAX;
    let mut best_dmx = slots[0].dmx_start;
    for slot in slots {
        let dr = tr - slot.rgb[0] as f32;
        let dg = tg - slot.rgb[1] as f32;
        let db = tb - slot.rgb[2] as f32;
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_dist {
            best_dist = dist;
            best_dmx = slot.dmx_start + (slot.dmx_end.saturating_sub(slot.dmx_start) / 2);
        }
    }
    best_dmx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::project::Project;

    #[test]
    fn roundtrip_16bit_moving_head_dmx() {
        let project = Project::default_mvp();
        let profile = &project.fixtures[0];
        let patch = &project.patch[0];

        let input = AbstractFixtureState {
            dimmer: 0.72,
            shutter_open: true,
            strobe_hz: 6.5,
            pan_deg: 112.5,
            tilt_deg: -48.25,
            color: [0.9, 0.4, 0.2],
            zoom: 0.65,
        };

        let mut buf = [0u8; 512];
        encode_fixture_to_dmx(&input, patch, profile, &mut buf);
        let decoded = decode_fixture_from_dmx(&buf, patch, profile);

        assert!((decoded.dimmer - input.dimmer).abs() < 0.002);
        assert!((decoded.pan_deg - input.pan_deg).abs() < 0.05);
        assert!((decoded.tilt_deg - input.tilt_deg).abs() < 0.05);
        assert!((decoded.strobe_hz - input.strobe_hz).abs() < 0.2);
        assert!((decoded.color[0] - input.color[0]).abs() < 0.02);
        assert!((decoded.color[1] - input.color[1]).abs() < 0.02);
        assert!((decoded.color[2] - input.color[2]).abs() < 0.02);
        assert!((decoded.zoom - input.zoom).abs() < 0.02);
    }
}
