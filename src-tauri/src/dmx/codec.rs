use crate::model::fixture::{
    ChannelRole, ColorWheelSlot, DimmerStrobeSpec, FixtureProfile, ShutterRange,
};
use crate::model::patch::PatchEntry;
use crate::model::state::AbstractFixtureState;

/// Encode an abstract fixture state into a 512-byte DMX universe buffer using the fixture's channel layout.
pub fn encode_fixture_to_dmx(
    state: &AbstractFixtureState,
    patch: &PatchEntry,
    profile: &FixtureProfile,
    universe_buf: &mut [u8; 512],
) {
    encode_fixture_to_dmx_with_options(state, patch, profile, universe_buf, true);
}

/// Encode an abstract fixture state into DMX, optionally suppressing built-in hardware auto-motion
/// (e.g. BC-6 prism motor & Laserworld dynamic mode) when manual-pause or freeze is active.
pub fn encode_fixture_to_dmx_with_options(
    state: &AbstractFixtureState,
    patch: &PatchEntry,
    profile: &FixtureProfile,
    universe_buf: &mut [u8; 512],
    allow_auto_motion: bool,
) {
    let Some(mode) = profile.find_mode(&patch.mode_name) else {
        return;
    };
    let base = patch.address.saturating_sub(1) as usize;
    if base >= 512 {
        return;
    }

    let has_dimmer_channel = mode.channels.iter().any(|c| {
        matches!(
            c.role,
            ChannelRole::Dimmer | ChannelRole::DimmerStrobeCombo | ChannelRole::LaserMode
        )
    });
    let has_white = mode.channels.iter().any(|c| c.role == ChannelRole::White);

    // For fixtures without a dedicated dimmer channel (e.g. Eurolite BC-6, 3ch/4ch PARs),
    // scale RGB(W) directly by dimmer and shutter state so Master & Blackout always work.
    let rgb_scale = if has_dimmer_channel {
        1.0
    } else if state.shutter_open {
        state.dimmer.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let (r, g, b, w) = if has_white {
        let min_rgb = state.color[0].min(state.color[1]).min(state.color[2]);
        (
            ((state.color[0] - min_rgb) * rgb_scale).clamp(0.0, 1.0),
            ((state.color[1] - min_rgb) * rgb_scale).clamp(0.0, 1.0),
            ((state.color[2] - min_rgb) * rgb_scale).clamp(0.0, 1.0),
            (min_rgb * rgb_scale).clamp(0.0, 1.0),
        )
    } else {
        (
            (state.color[0] * rgb_scale).clamp(0.0, 1.0),
            (state.color[1] * rgb_scale).clamp(0.0, 1.0),
            (state.color[2] * rgb_scale).clamp(0.0, 1.0),
            0.0,
        )
    };

    for ch in &mode.channels {
        let coarse_idx = base + ch.offset as usize;
        if coarse_idx >= 512 {
            continue;
        }
        let fine_idx = ch.fine_offset.map(|f| base + f as usize).filter(|&i| i < 512);

        if let Some(value) = ch.fixed_value {
            universe_buf[coarse_idx] = value;
            if let Some(f_idx) = fine_idx {
                universe_buf[f_idx] = 0;
            }
            continue;
        }

        match ch.role {
            ChannelRole::Pan => {
                let half = (profile.physical.pan_range_deg * 0.5).max(1.0);
                let mut deg = state.pan_deg;
                if patch.pan_invert {
                    deg = -deg;
                }
                deg += patch.pan_offset_deg;
                let norm = ((deg / half) * 0.5 + 0.5).clamp(0.0, 1.0);
                let norm = limit_norm(norm, patch.pan_limit_dmx, fine_idx.is_some());
                write_value(universe_buf, coarse_idx, fine_idx, norm);
            }
            ChannelRole::Tilt => {
                let half = (profile.physical.tilt_range_deg * 0.5).max(1.0);
                let mut deg = state.tilt_deg;
                if patch.tilt_invert {
                    deg = -deg;
                }
                deg += patch.tilt_offset_deg;
                let norm = ((deg / half) * 0.5 + 0.5).clamp(0.0, 1.0);
                let norm = limit_norm(norm, patch.tilt_limit_dmx, fine_idx.is_some());
                write_value(universe_buf, coarse_idx, fine_idx, norm);
            }
            ChannelRole::Dimmer => {
                let eff = if state.shutter_open {
                    state.dimmer.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                write_value(universe_buf, coarse_idx, fine_idx, eff);
            }
            ChannelRole::ShutterStrobe => {
                let sr = ch.shutter_range.clone().unwrap_or_default();
                universe_buf[coarse_idx] = encode_shutter(state.shutter_open, state.strobe_hz, &sr);
            }
            ChannelRole::DimmerStrobeCombo => {
                let spec = ch.dimmer_strobe.clone().unwrap_or(DimmerStrobeSpec {
                    closed_end: 7,
                    dimmer_start: 8,
                    dimmer_end: 134,
                    dimmer_inverted: true,
                    strobe_start: 135,
                    strobe_end: 239,
                    strobe_min_hz: 1.0,
                    strobe_max_hz: 10.0,
                    open_start: 240,
                });
                universe_buf[coarse_idx] =
                    encode_dimmer_strobe_combo(state.dimmer, state.shutter_open, state.strobe_hz, &spec);
            }
            ChannelRole::LaserMode => {
                // Laserworld EL-230RGB MK2: 0..49 Laser Off, 150..199 Static DMX, 200..255 Dynamic DMX.
                // Always static: the built-in dynamic patterns looked bad on the
                // real unit, the chosen static pattern (Ch 2) is used instead.
                universe_buf[coarse_idx] = if !state.shutter_open || state.dimmer <= 0.02 {
                    0
                } else {
                    175
                };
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
                let z = state.zoom.clamp(0.0, 1.0);
                write_value(
                    universe_buf,
                    coarse_idx,
                    fine_idx,
                    if ch.inverted { 1.0 - z } else { z },
                );
            }
            ChannelRole::Gobo => {
                universe_buf[coarse_idx] = state.gobo;
            }
            ChannelRole::Motor => {
                universe_buf[coarse_idx] =
                    if allow_auto_motion && state.shutter_open && state.dimmer > 0.02 {
                        ch.default_value
                    } else {
                        0
                    };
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
        gobo: 0,
    };

    let Some(mode) = profile.find_mode(&patch.mode_name) else {
        return state;
    };
    let base = patch.address.saturating_sub(1) as usize;
    if base >= 512 {
        return state;
    }

    let mut has_dimmer = false;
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
                let mut deg = (norm * 2.0 - 1.0) * half - patch.pan_offset_deg;
                if patch.pan_invert {
                    deg = -deg;
                }
                state.pan_deg = deg;
            }
            ChannelRole::Tilt => {
                let norm = read_value(universe_buf, coarse_idx, fine_idx);
                let half = (profile.physical.tilt_range_deg * 0.5).max(1.0);
                let mut deg = (norm * 2.0 - 1.0) * half - patch.tilt_offset_deg;
                if patch.tilt_invert {
                    deg = -deg;
                }
                state.tilt_deg = deg;
            }
            ChannelRole::Dimmer => {
                has_dimmer = true;
                state.dimmer = read_value(universe_buf, coarse_idx, fine_idx);
            }
            ChannelRole::ShutterStrobe => {
                let sr = ch.shutter_range.clone().unwrap_or_default();
                let val = universe_buf[coarse_idx];
                if sr.has_closed_state
                    && (val == sr.closed_value || (val < sr.strobe_start && val != sr.open_value))
                {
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
            ChannelRole::DimmerStrobeCombo => {
                has_dimmer = true;
                let spec = ch.dimmer_strobe.clone().unwrap_or(DimmerStrobeSpec {
                    closed_end: 7,
                    dimmer_start: 8,
                    dimmer_end: 134,
                    dimmer_inverted: true,
                    strobe_start: 135,
                    strobe_end: 239,
                    strobe_min_hz: 1.0,
                    strobe_max_hz: 10.0,
                    open_start: 240,
                });
                let val = universe_buf[coarse_idx];
                if val <= spec.closed_end {
                    state.dimmer = 0.0;
                    state.shutter_open = false;
                    state.strobe_hz = 0.0;
                } else if val >= spec.dimmer_start && val <= spec.dimmer_end {
                    let span = (spec.dimmer_end - spec.dimmer_start).max(1) as f32;
                    let t = (val - spec.dimmer_start) as f32 / span;
                    state.dimmer = if spec.dimmer_inverted { 1.0 - t } else { t };
                    state.shutter_open = true;
                    state.strobe_hz = 0.0;
                } else if val >= spec.strobe_start && val <= spec.strobe_end {
                    let span = (spec.strobe_end - spec.strobe_start).max(1) as f32;
                    let t = (val - spec.strobe_start) as f32 / span;
                    state.dimmer = 1.0;
                    state.shutter_open = true;
                    state.strobe_hz =
                        spec.strobe_min_hz + t * (spec.strobe_max_hz - spec.strobe_min_hz);
                } else {
                    state.dimmer = 1.0;
                    state.shutter_open = true;
                    state.strobe_hz = 0.0;
                }
            }
            ChannelRole::LaserMode => {
                has_dimmer = true;
                let val = universe_buf[coarse_idx];
                if val < 50 {
                    state.dimmer = 0.0;
                    state.shutter_open = false;
                } else {
                    state.dimmer = 1.0;
                    state.shutter_open = true;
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
                let z = read_value(universe_buf, coarse_idx, fine_idx);
                state.zoom = if ch.inverted { 1.0 - z } else { z };
            }
            ChannelRole::Gobo => {
                state.gobo = universe_buf[coarse_idx];
            }
            _ => {}
        }
    }

    if has_rgb {
        let cr = (rgb[0] + white).clamp(0.0, 1.0);
        let cg = (rgb[1] + white).clamp(0.0, 1.0);
        let cb = (rgb[2] + white).clamp(0.0, 1.0);
        if !has_dimmer {
            let max_c = cr.max(cg).max(cb);
            state.dimmer = max_c;
            if max_c > 0.001 {
                state.color = [cr / max_c, cg / max_c, cb / max_c];
            } else {
                state.color = [0.0, 0.0, 0.0];
            }
        } else {
            state.color = [cr, cg, cb];
        }
    }

    state
}

/// Keeps a normalized pan/tilt value inside a patch's DMX window (coarse
/// bytes, inclusive; with a fine byte the whole coarse step is allowed).
fn limit_norm(norm: f32, limit: Option<[u8; 2]>, sixteen_bit: bool) -> f32 {
    let Some([a, b]) = limit else {
        return norm;
    };
    let (lo, hi) = (f32::from(a.min(b)), f32::from(a.max(b)));
    if sixteen_bit {
        norm.clamp(lo * 256.0 / 65535.0, (hi * 256.0 + 255.0) / 65535.0)
    } else {
        norm.clamp(lo / 255.0, hi / 255.0)
    }
}

/// Tilt angle (fixture state, degrees) that lands in the middle of the
/// patch's tilt DMX window, if it has one.
pub fn tilt_limit_center_deg(patch: &PatchEntry, profile: &FixtureProfile) -> Option<f32> {
    let [a, b] = patch.tilt_limit_dmx?;
    let norm = (f32::from(a) + f32::from(b)) * 0.5 / 255.0;
    let half = (profile.physical.tilt_range_deg * 0.5).max(1.0);
    let deg = (norm - 0.5) * 2.0 * half - patch.tilt_offset_deg;
    Some(if patch.tilt_invert { -deg } else { deg })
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
    if !open && sr.has_closed_state {
        return sr.closed_value;
    }
    if strobe_hz > 0.05 && open {
        let t = ((strobe_hz - sr.strobe_min_hz) / (sr.strobe_max_hz - sr.strobe_min_hz).max(0.1))
            .clamp(0.0, 1.0);
        let span = sr.strobe_end.saturating_sub(sr.strobe_start) as f32;
        return sr.strobe_start.saturating_add((t * span).round() as u8);
    }
    sr.open_value
}

fn encode_dimmer_strobe_combo(
    dimmer: f32,
    open: bool,
    strobe_hz: f32,
    spec: &DimmerStrobeSpec,
) -> u8 {
    let d = dimmer.clamp(0.0, 1.0);
    if !open || d <= 0.005 {
        return 0;
    }
    if strobe_hz > 0.05 {
        let t = ((strobe_hz - spec.strobe_min_hz)
            / (spec.strobe_max_hz - spec.strobe_min_hz).max(0.1))
        .clamp(0.0, 1.0);
        let span = spec.strobe_end.saturating_sub(spec.strobe_start) as f32;
        return spec.strobe_start.saturating_add((t * span).round() as u8);
    }
    let span = spec.dimmer_end.saturating_sub(spec.dimmer_start) as f32;
    let pos = if spec.dimmer_inverted { 1.0 - d } else { d };
    spec.dimmer_start.saturating_add((pos * span).round() as u8)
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
    fn roundtrip_tmh6_inverted_dimmer_and_16bit_pan_tilt() {
        let project = Project::demo_rig();
        let patch = project.patch.iter().find(|p| p.id == "tmh6-1").unwrap();
        let profile = project.fixtures.iter().find(|f| f.id == patch.fixture_id).unwrap();

        let input = AbstractFixtureState {
            dimmer: 0.75,
            shutter_open: true,
            strobe_hz: 0.0,
            pan_deg: 112.5,
            tilt_deg: -48.25,
            color: [0.9, 0.4, 0.2],
            zoom: 0.5,
            gobo: 0,
        };

        let mut buf = [0u8; 512];
        encode_fixture_to_dmx(&input, patch, profile, &mut buf);
        // TMH-6 Ch 6 (index 5) is inverted 8..134: 75% dimmer -> ~40
        assert!(buf[5] >= 35 && buf[5] <= 45, "Expected inverted dimmer ~40, got {}", buf[5]);

        let decoded = decode_fixture_from_dmx(&buf, patch, profile);
        assert!((decoded.dimmer - input.dimmer).abs() < 0.02);
        assert!((decoded.pan_deg - input.pan_deg).abs() < 0.05);
        assert!((decoded.tilt_deg - input.tilt_deg).abs() < 0.05);
    }

    #[test]
    fn encodes_bc6_dmx_mode_and_laserworld_blackout() {
        let project = Project::demo_rig();

        // Eurolite BC-6 must set Ch 1 (offset 0) = 224 (DMX mode) and scale RGB by dimmer
        let bc6_patch = project.patch.iter().find(|p| p.id == "bc6-1").unwrap();
        let bc6_prof = project.fixtures.iter().find(|f| f.id == bc6_patch.fixture_id).unwrap();
        let mut buf = [0u8; 512];
        let st = AbstractFixtureState {
            dimmer: 0.5,
            shutter_open: true,
            strobe_hz: 0.0,
            pan_deg: 0.0,
            tilt_deg: 0.0,
            color: [1.0, 0.0, 0.0],
            zoom: 0.5,
            gobo: 64,
        };
        encode_fixture_to_dmx(&st, bc6_patch, bc6_prof, &mut buf);
        let bc6_base = (bc6_patch.address - 1) as usize;
        assert_eq!(buf[bc6_base], 224); // DMX mode active
        assert!((buf[bc6_base + 1] as i16 - 128).abs() <= 1); // Red scaled by 0.5 dimmer

        // Laserworld EL-230RGB MK2: Ch 1 = 0 on blackout, 175 (static) when active; Ch 2 = pattern (gobo);
        // Ch 7 (offset 6) = inverted Zoom / Size (DMX 0 = max 30°, DMX 255 = min 8°)
        let laser_patch = project.patch.iter().find(|p| p.id == "laser-1").unwrap();
        let laser_prof = project.fixtures.iter().find(|f| f.id == laser_patch.fixture_id).unwrap();
        let laser_base = (laser_patch.address - 1) as usize;
        let big = AbstractFixtureState { zoom: 1.0, ..st };
        encode_fixture_to_dmx(&big, laser_patch, laser_prof, &mut buf);
        assert_eq!(buf[laser_base], 175);
        assert_eq!(buf[laser_base + 1], 64);
        assert_eq!(buf[laser_base + 6], 0); // 100% size -> DMX 0
        let dec_big = decode_fixture_from_dmx(&buf, laser_patch, laser_prof);
        assert_eq!(dec_big.gobo, 64);
        assert!((dec_big.zoom - 1.0).abs() < 0.01);

        // Scan speed (Ch 5) and zoom (Ch 7) are pinned to DMX 0 in the profile,
        // whatever the state asks for.
        let small = AbstractFixtureState { zoom: 0.0, ..st };
        encode_fixture_to_dmx(&small, laser_patch, laser_prof, &mut buf);
        assert_eq!(buf[laser_base + 4], 0);
        assert_eq!(buf[laser_base + 6], 0);

        let dark = AbstractFixtureState { dimmer: 0.0, shutter_open: false, ..st };
        encode_fixture_to_dmx(&dark, laser_patch, laser_prof, &mut buf);
        assert_eq!(buf[laser_base], 0);
    }

    #[test]
    fn pan_offset_applies_after_invert_for_calibrated_home() {
        let project = Project::demo_rig();
        let profile = project
            .fixtures
            .iter()
            .find(|f| f.id == "purelight-muvy-spot-one")
            .unwrap();
        let mut left = project.patch.iter().find(|p| p.id == "muvy-1").unwrap().clone();
        let mut right = project.patch.iter().find(|p| p.id == "muvy-2").unwrap().clone();
        left.pan_invert = false;
        left.pan_offset_deg = 90.0;
        right.pan_invert = true;
        right.pan_offset_deg = 90.0;

        // At pan = 0°, both L and R must output the exact same calibrated DMX (+90°)
        let home = AbstractFixtureState {
            dimmer: 1.0,
            shutter_open: true,
            strobe_hz: 0.0,
            pan_deg: 0.0,
            tilt_deg: 0.0,
            color: [1.0, 1.0, 1.0],
            zoom: 0.5,
            gobo: 0,
        };
        let mut buf = [0u8; 512];
        encode_fixture_to_dmx(&home, &left, profile, &mut buf);
        encode_fixture_to_dmx(&home, &right, profile, &mut buf);
        let l_base = (left.address - 1) as usize;
        let r_base = (right.address - 1) as usize;
        assert_eq!(buf[l_base], buf[r_base]);
        assert_eq!(buf[l_base + 1], buf[r_base + 1]);

        // At pan = +30°, L goes to +120° while inverted R goes to +60° (symmetric around +90° home)
        let swept = AbstractFixtureState { pan_deg: 30.0, ..home };
        encode_fixture_to_dmx(&swept, &left, profile, &mut buf);
        encode_fixture_to_dmx(&swept, &right, profile, &mut buf);
        assert!(buf[l_base] > buf[r_base]);

        let dec_l = decode_fixture_from_dmx(&buf, &left, profile);
        let dec_r = decode_fixture_from_dmx(&buf, &right, profile);
        assert!((dec_l.pan_deg - 30.0).abs() < 0.05);
        assert!((dec_r.pan_deg - 30.0).abs() < 0.05);
    }
}
