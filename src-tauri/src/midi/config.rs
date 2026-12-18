//! MIDI controller mapping, stored as `<data dir>/beamline/midi.json`.
//! Every entry maps one trigger (a note or CC on a channel) to one action;
//! the file can be edited by hand or through the MIDI dialog ("Lernen").

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::fsutil::write_atomic;
use crate::model::project::Project;

pub const MIDI_SCHEMA_VERSION: u32 = 1;
const MIDI_FILE: &str = "midi.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MidiConfig {
    pub schema_version: u32,
    /// Listen to MIDI input at all.
    pub enabled: bool,
    /// Part of the input port name to use (case-insensitive), e.g. "MPD218".
    /// Empty: the first available input.
    pub port: String,
    pub mappings: Vec<MidiMapping>,
}

impl Default for MidiConfig {
    fn default() -> Self {
        Self {
            schema_version: MIDI_SCHEMA_VERSION,
            enabled: true,
            port: "MPD218".to_string(),
            mappings: mpd218_preset(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiMapping {
    #[serde(default)]
    pub id: String,
    /// Optional label shown in the dialog, e.g. "Pad 1".
    #[serde(default)]
    pub name: String,
    pub trigger: MidiTrigger,
    pub action: MidiAction,
}

/// What the controller sends. `channel` is 1–16; `null`/missing = any channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MidiTrigger {
    /// A pad / key (note on = press, note off = release).
    Note {
        #[serde(default)]
        channel: Option<u8>,
        number: u8,
    },
    /// A knob / fader (value 0–127); as a button: ≥ 64 counts as pressed.
    Cc {
        #[serde(default)]
        channel: Option<u8>,
        number: u8,
    },
}

/// What Beamline does. Button actions react to press (and release for the
/// momentary ones); knob actions map the value 0–127 onto `min`..`max`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MidiAction {
    // ---- buttons ----
    /// Switch an effect on/off.
    EffectToggle { effect_id: String },
    /// Effect runs only while the pad is held.
    EffectHold { effect_id: String },
    /// Start a show phase (press again to stop it).
    ShowPhase { phase_id: String },
    /// All effects off and no show phase.
    StopEffects,
    /// Set a color (0–1 RGB) on some groups (empty = all fixtures).
    Color {
        rgb: [f32; 3],
        #[serde(default)]
        groups: Vec<String>,
    },
    Blackout,
    MegaBlackout,
    LaserKill,
    Freeze,
    /// Momentary while held.
    StrobeFlash,
    BlinderFlash,
    WhiteFlash,
    /// Tap a few times in the beat to set the BPM.
    TapTempo,
    // ---- knobs ----
    GrandMaster,
    Bpm {
        #[serde(default = "default_bpm_min")]
        min: f32,
        #[serde(default = "default_bpm_max")]
        max: f32,
    },
    /// Effect speed in cycles per beat.
    EffectSpeed {
        effect_id: String,
        #[serde(default = "default_speed_min")]
        min: f32,
        #[serde(default = "default_speed_max")]
        max: f32,
    },
    /// Effect size (degrees for movement, 0–1 for dimmer/color, Hz for strobe).
    /// Without `max` the range depends on the effect kind.
    EffectSize {
        effect_id: String,
        #[serde(default)]
        min: f32,
        #[serde(default)]
        max: Option<f32>,
    },
    /// Effect blend 0–1.
    EffectMix { effect_id: String },
    /// Dimmer of some groups (empty = all).
    GroupDimmer {
        #[serde(default)]
        groups: Vec<String>,
    },
    /// Sweep the color wheel (full saturation) on some groups (empty = all).
    Hue {
        #[serde(default)]
        groups: Vec<String>,
    },
}

fn default_bpm_min() -> f32 {
    60.0
}
fn default_bpm_max() -> f32 {
    180.0
}
fn default_speed_min() -> f32 {
    0.03
}
fn default_speed_max() -> f32 {
    2.0
}

impl MidiConfig {
    pub fn default_path() -> PathBuf {
        Project::data_root().join(MIDI_FILE)
    }

    /// Reads `midi.json`. Missing file: the MPD218 preset. Broken file: kept
    /// as `midi.json.broken`, preset used, so a typo never blocks startup.
    pub fn load_from(path: &Path) -> Self {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(_) => return Self::default(),
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(mut config) => {
                config.normalize();
                config
            }
            Err(err) => {
                eprintln!("Beamline: {} is invalid ({err}), using defaults", path.display());
                let mut backup = path.as_os_str().to_owned();
                backup.push(".broken");
                let _ = fs::rename(path, PathBuf::from(backup));
                Self::default()
            }
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(path, (json + "\n").as_bytes()).map_err(|e| format!("MIDI-Mapping speichern: {e}"))
    }

    /// Fills in ids and clamps channels so the rest of the code can rely on them.
    pub fn normalize(&mut self) {
        self.schema_version = MIDI_SCHEMA_VERSION;
        for m in &mut self.mappings {
            if m.id.trim().is_empty() {
                m.id = uuid::Uuid::new_v4().to_string();
            }
            match &mut m.trigger {
                MidiTrigger::Note { channel, number } | MidiTrigger::Cc { channel, number } => {
                    *channel = channel.filter(|c| (1..=16).contains(c));
                    *number = (*number).min(127);
                }
            }
        }
    }
}

/// Starting point for an AKAI MPD218 (factory preset: pads send notes from
/// 36 upwards, the knobs CC 3, 9, 12, 13, 14, 15). Any channel is accepted.
/// Adjust with "Lernen" if the controller sends something else.
pub fn mpd218_preset() -> Vec<MidiMapping> {
    fn note(n: u8, name: &str, action: MidiAction) -> MidiMapping {
        MidiMapping {
            id: format!("mpd218-note-{n}"),
            name: name.to_string(),
            trigger: MidiTrigger::Note {
                channel: None,
                number: n,
            },
            action,
        }
    }
    fn cc(n: u8, name: &str, action: MidiAction) -> MidiMapping {
        MidiMapping {
            id: format!("mpd218-cc-{n}"),
            name: name.to_string(),
            trigger: MidiTrigger::Cc {
                channel: None,
                number: n,
            },
            action,
        }
    }
    let color = |rgb: [f32; 3]| MidiAction::Color {
        rgb,
        groups: Vec::new(),
    };
    let toggle = |id: &str| MidiAction::EffectToggle {
        effect_id: id.to_string(),
    };

    vec![
        // Pad bank A, bottom two rows: colors for the whole rig.
        note(36, "Pad A1 · Rot", color([1.0, 0.14, 0.14])),
        note(37, "Pad A2 · Amber", color([1.0, 0.7, 0.28])),
        note(38, "Pad A3 · Cyan", color([0.13, 0.83, 0.93])),
        note(39, "Pad A4 · Blau", color([0.15, 0.39, 0.98])),
        note(40, "Pad A5 · Magenta", color([0.98, 0.18, 0.62])),
        note(41, "Pad A6 · Violett", color([0.58, 0.2, 0.95])),
        note(42, "Pad A7 · Grün", color([0.22, 1.0, 0.35])),
        note(43, "Pad A8 · Weiß", color([1.0, 1.0, 1.0])),
        // Third row: effects on/off.
        note(44, "Pad A9 · Kreis", toggle("fx-circle")),
        note(45, "Pad A10 · Achter", toggle("fx-fig8")),
        note(46, "Pad A11 · Dimmer-Puls", toggle("fx-pulse")),
        note(47, "Pad A12 · Regenbogen", toggle("fx-rainbow")),
        // Top row: flashes, tap tempo, blackout.
        note(48, "Pad A13 · Strobe-Flash", MidiAction::StrobeFlash),
        note(49, "Pad A14 · Blinder", MidiAction::BlinderFlash),
        note(50, "Pad A15 · Tap Tempo", MidiAction::TapTempo),
        note(51, "Pad A16 · Blackout", MidiAction::Blackout),
        // Pad bank B: show phases and safety.
        note(
            52,
            "Pad B1 · Intro",
            MidiAction::ShowPhase {
                phase_id: "phase-chill".into(),
            },
        ),
        note(
            53,
            "Pad B2 · Drop",
            MidiAction::ShowPhase {
                phase_id: "phase-drop".into(),
            },
        ),
        note(54, "Pad B3 · Effekte stopp", MidiAction::StopEffects),
        note(55, "Pad B4 · Strobe-Effekt", toggle("fx-strobe")),
        note(64, "Pad B13 · White-Flash", MidiAction::WhiteFlash),
        note(65, "Pad B14 · Freeze", MidiAction::Freeze),
        note(66, "Pad B15 · Laser-Kill", MidiAction::LaserKill),
        note(67, "Pad B16 · MEGA BLACKOUT", MidiAction::MegaBlackout),
        // Knob bank A.
        cc(3, "Knob 1 · Grand Master", MidiAction::GrandMaster),
        cc(
            9,
            "Knob 2 · BPM",
            MidiAction::Bpm {
                min: default_bpm_min(),
                max: default_bpm_max(),
            },
        ),
        cc(
            12,
            "Knob 3 · Tempo Kreis",
            MidiAction::EffectSpeed {
                effect_id: "fx-circle".into(),
                min: 0.03,
                max: 1.0,
            },
        ),
        cc(
            13,
            "Knob 4 · Größe Kreis",
            MidiAction::EffectSize {
                effect_id: "fx-circle".into(),
                min: 0.0,
                max: Some(90.0),
            },
        ),
        cc(14, "Knob 5 · Farbe (Hue)", MidiAction::Hue { groups: Vec::new() }),
        cc(
            15,
            "Knob 6 · Dimmer PARs",
            MidiAction::GroupDimmer {
                groups: vec!["pars".into()],
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrips_and_tolerates_partial_or_broken_files() {
        let dir = std::env::temp_dir().join(format!("beamline-midi-{}", uuid::Uuid::new_v4()));
        let path = dir.join(MIDI_FILE);

        let preset = MidiConfig::load_from(&path);
        assert!(!preset.mappings.is_empty(), "missing file gives the preset");

        preset.save_to(&path).unwrap();
        let loaded = MidiConfig::load_from(&path);
        assert_eq!(loaded.mappings.len(), preset.mappings.len());
        assert_eq!(loaded.mappings[0].action, preset.mappings[0].action);

        // Hand-written file: only the essentials, defaults fill the rest.
        fs::write(
            &path,
            r#"{ "mappings": [
                { "trigger": { "type": "note", "number": 40 }, "action": { "type": "blackout" } },
                { "trigger": { "type": "cc", "channel": 99, "number": 7 },
                  "action": { "type": "effectSpeed", "effectId": "fx-circle" } }
            ] }"#,
        )
        .unwrap();
        let partial = MidiConfig::load_from(&path);
        assert!(partial.enabled);
        assert_eq!(partial.mappings.len(), 2);
        assert!(!partial.mappings[0].id.is_empty(), "ids are filled in");
        assert_eq!(
            partial.mappings[1].trigger,
            MidiTrigger::Cc {
                channel: None,
                number: 7
            },
            "invalid channel means any channel"
        );
        assert_eq!(
            partial.mappings[1].action,
            MidiAction::EffectSpeed {
                effect_id: "fx-circle".into(),
                min: 0.03,
                max: 2.0
            }
        );

        fs::write(&path, "{ kaputt").unwrap();
        assert!(!MidiConfig::load_from(&path).mappings.is_empty());
        assert!(dir.join("midi.json.broken").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preset_triggers_are_unique() {
        let preset = mpd218_preset();
        for (i, a) in preset.iter().enumerate() {
            assert!(
                preset[i + 1..].iter().all(|b| b.trigger != a.trigger),
                "duplicate trigger {:?}",
                a.trigger
            );
        }
    }
}
