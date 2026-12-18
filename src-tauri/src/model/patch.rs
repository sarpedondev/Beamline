use serde::{Deserialize, Serialize};

use super::fixture::FixtureProfile;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchEntry {
    pub id: String,
    pub name: String,
    pub fixture_id: String,
    pub mode_name: String,
    /// 1-based DMX universe index (1..=63999)
    pub universe: u16,
    /// 1-based DMX start address (1..=512)
    pub address: u16,
    /// Position in 3D stage space in meters [x (right), y (up), z (toward audience)]
    pub position: [f32; 3],
    /// Euler rotation in degrees [rx, ry, rz] (e.g. [180, 0, 0] for hanging on truss)
    pub rotation: [f32; 3],
    #[serde(default)]
    pub pan_invert: bool,
    #[serde(default)]
    pub tilt_invert: bool,
    #[serde(default)]
    pub pan_offset_deg: f32,
    #[serde(default)]
    pub tilt_offset_deg: f32,
    /// Hard DMX window [min, max] for the pan channel (coarse byte); nothing
    /// (base position, effects, MIDI) can move the fixture outside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan_limit_dmx: Option<[u8; 2]>,
    /// Hard DMX window [min, max] for the tilt channel, e.g. to keep a laser
    /// above the audience.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_limit_dmx: Option<[u8; 2]>,
    #[serde(default)]
    pub groups: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchConflict {
    pub patch_id: String,
    pub message: String,
}

pub fn validate_patch(entries: &[PatchEntry], fixtures: &[FixtureProfile]) -> Vec<PatchConflict> {
    let mut conflicts = Vec::new();
    let mut ranges: Vec<(&PatchEntry, u16, u16)> = Vec::new();

    for entry in entries {
        if entry.universe == 0 {
            conflicts.push(PatchConflict {
                patch_id: entry.id.clone(),
                message: format!("{}: Universe muss >= 1 sein", entry.name),
            });
            continue;
        }
        let Some(profile) = fixtures.iter().find(|f| f.id == entry.fixture_id) else {
            conflicts.push(PatchConflict {
                patch_id: entry.id.clone(),
                message: format!("{}: Fixture-Profil '{}' nicht gefunden", entry.name, entry.fixture_id),
            });
            continue;
        };
        let Some(mode) = profile.find_mode(&entry.mode_name) else {
            conflicts.push(PatchConflict {
                patch_id: entry.id.clone(),
                message: format!("{}: Mode '{}' nicht gefunden", entry.name, entry.mode_name),
            });
            continue;
        };

        let end_addr = entry.address.saturating_add(mode.channel_count.saturating_sub(1));
        if entry.address == 0 || end_addr > 512 {
            conflicts.push(PatchConflict {
                patch_id: entry.id.clone(),
                message: format!(
                    "{}: DMX-Bereich {}..{} überschreitet 512 Kanäle",
                    entry.name, entry.address, end_addr
                ),
            });
            continue;
        }

        for (other, other_start, other_end) in &ranges {
            if other.universe == entry.universe && entry.address <= *other_end && end_addr >= *other_start {
                conflicts.push(PatchConflict {
                    patch_id: entry.id.clone(),
                    message: format!(
                        "{} (U{} {}..{}) überlappt mit {} ({}..{})",
                        entry.name, entry.universe, entry.address, end_addr, other.name, other_start, other_end
                    ),
                });
            }
        }
        ranges.push((entry, entry.address, end_addr));
    }

    conflicts
}
