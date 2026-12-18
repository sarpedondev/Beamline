//! Turns raw MIDI bytes into engine changes according to the mapping.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::config::{MidiAction, MidiMapping, MidiTrigger};
use crate::engine::{EngineData, GroupUpdate, hsv_to_rgb};
use crate::model::state::EffectKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MidiKind {
    Note,
    Cc,
}

/// One parsed note or CC message (other MIDI messages are ignored).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiMessage {
    pub kind: MidiKind,
    /// 1–16
    pub channel: u8,
    pub number: u8,
    /// Velocity (0 = note off) or CC value.
    pub value: u8,
}

impl MidiMessage {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let (&status, rest) = bytes.split_first()?;
        let channel = (status & 0x0F) + 1;
        let number = *rest.first()? & 0x7F;
        let value = rest.get(1).copied().unwrap_or(0) & 0x7F;
        match status & 0xF0 {
            0x90 => Some(Self {
                kind: MidiKind::Note,
                channel,
                number,
                value,
            }),
            0x80 => Some(Self {
                kind: MidiKind::Note,
                channel,
                number,
                value: 0,
            }),
            0xB0 => Some(Self {
                kind: MidiKind::Cc,
                channel,
                number,
                value,
            }),
            _ => None,
        }
    }

    fn pressed(&self) -> bool {
        match self.kind {
            MidiKind::Note => self.value > 0,
            MidiKind::Cc => self.value >= 64,
        }
    }

    fn norm(&self) -> f32 {
        f32::from(self.value) / 127.0
    }
}

fn matches(trigger: &MidiTrigger, msg: &MidiMessage) -> bool {
    let (kind, channel, number) = match trigger {
        MidiTrigger::Note { channel, number } => (MidiKind::Note, channel, number),
        MidiTrigger::Cc { channel, number } => (MidiKind::Cc, channel, number),
    };
    kind == msg.kind && *number == msg.number && channel.is_none_or(|c| c == msg.channel)
}

/// Remembers button states (for press edges) and tap-tempo timing.
#[derive(Debug, Default)]
pub struct Dispatcher {
    pressed: HashMap<(MidiKind, u8, u8), bool>,
    taps: Vec<Instant>,
}

impl Dispatcher {
    /// Applies every mapping matching `msg`; returns whether the engine changed.
    pub fn handle(
        &mut self,
        engine: &mut EngineData,
        mappings: &[MidiMapping],
        msg: &MidiMessage,
        now: Instant,
    ) -> bool {
        let key = (msg.kind, msg.channel, msg.number);
        let pressed = msg.pressed();
        let was_pressed = self.pressed.insert(key, pressed).unwrap_or(false);
        let press_edge = pressed && !was_pressed;
        let release_edge = !pressed && was_pressed;

        let mut changed = false;
        for mapping in mappings.iter().filter(|m| matches(&m.trigger, msg)) {
            changed |= self.apply(engine, &mapping.action, msg, press_edge, release_edge, now);
        }
        changed
    }

    fn apply(
        &mut self,
        engine: &mut EngineData,
        action: &MidiAction,
        msg: &MidiMessage,
        press: bool,
        release: bool,
        now: Instant,
    ) -> bool {
        let edge = press || release;
        // Knob actions follow the value; a pad mapped to one uses its velocity
        // on press and ignores the release.
        let knob = msg.kind == MidiKind::Cc || msg.value > 0;
        let v = msg.norm();
        match action {
            MidiAction::EffectToggle { effect_id } => {
                if !press {
                    return false;
                }
                let Some(fx) = engine.project.effects.iter_mut().find(|f| &f.id == effect_id) else {
                    return false;
                };
                fx.enabled = !fx.enabled;
                if fx.enabled {
                    // Switching an effect on by hand means: let it run.
                    engine.manual_pauses_effects = false;
                }
                true
            }
            MidiAction::EffectHold { effect_id } => {
                if !edge {
                    return false;
                }
                let Some(fx) = engine.project.effects.iter_mut().find(|f| &f.id == effect_id) else {
                    return false;
                };
                fx.enabled = press;
                if press {
                    engine.manual_pauses_effects = false;
                }
                true
            }
            MidiAction::ShowPhase { phase_id } => {
                if !press || !engine.project.shows.iter().any(|s| &s.id == phase_id) {
                    return false;
                }
                engine.active_phase_id = if engine.active_phase_id.as_deref() == Some(phase_id) {
                    None
                } else {
                    Some(phase_id.clone())
                };
                true
            }
            MidiAction::StopEffects => {
                if !press {
                    return false;
                }
                for fx in &mut engine.project.effects {
                    fx.enabled = false;
                }
                engine.active_phase_id = None;
                true
            }
            MidiAction::Color { rgb, groups } => {
                if !press {
                    return false;
                }
                engine.apply_group_state(
                    groups,
                    GroupUpdate {
                        color: Some(*rgb),
                        ..GroupUpdate::default()
                    },
                );
                true
            }
            MidiAction::Blackout => toggle(press, &mut engine.blackout),
            MidiAction::MegaBlackout => toggle(press, &mut engine.mega_blackout),
            MidiAction::LaserKill => toggle(press, &mut engine.live_performance.laser_kill),
            MidiAction::Freeze => toggle(press, &mut engine.live_performance.freeze),
            MidiAction::StrobeFlash => hold(edge, press, &mut engine.live_performance.strobe_flash),
            MidiAction::BlinderFlash => {
                hold(edge, press, &mut engine.live_performance.blinder_flash)
            }
            MidiAction::WhiteFlash => hold(edge, press, &mut engine.live_performance.white_flash),
            MidiAction::TapTempo => {
                if !press {
                    return false;
                }
                self.tap(engine, now)
            }
            MidiAction::GrandMaster => {
                if !knob {
                    return false;
                }
                engine.grand_master = v;
                true
            }
            MidiAction::Bpm { min, max } => {
                if !knob {
                    return false;
                }
                let bpm = lerp(*min, *max, v).clamp(20.0, 300.0);
                engine.project.meta.bpm = (bpm * 10.0).round() / 10.0;
                true
            }
            MidiAction::EffectSpeed { effect_id, min, max } => {
                if !knob {
                    return false;
                }
                let Some(fx) = engine.project.effects.iter_mut().find(|f| &f.id == effect_id) else {
                    return false;
                };
                fx.speed_cycles_per_beat = lerp(*min, *max, v).max(0.0);
                true
            }
            MidiAction::EffectSize { effect_id, min, max } => {
                if !knob {
                    return false;
                }
                let Some(fx) = engine.project.effects.iter_mut().find(|f| &f.id == effect_id) else {
                    return false;
                };
                let max = max.unwrap_or(match fx.kind {
                    EffectKind::PanTiltCircle
                    | EffectKind::PanTiltFigure8
                    | EffectKind::TiltSweep
                    | EffectKind::PanSweep => 90.0,
                    EffectKind::Strobe => 20.0,
                    EffectKind::DimmerPulse | EffectKind::ColorRainbow => 1.0,
                });
                fx.size = lerp(*min, max, v).max(0.0);
                true
            }
            MidiAction::EffectMix { effect_id } => {
                if !knob {
                    return false;
                }
                let Some(fx) = engine.project.effects.iter_mut().find(|f| &f.id == effect_id) else {
                    return false;
                };
                fx.mix = v;
                true
            }
            MidiAction::GroupDimmer { groups } => {
                if !knob {
                    return false;
                }
                engine.apply_group_state(
                    groups,
                    GroupUpdate {
                        dimmer: Some(v),
                        ..GroupUpdate::default()
                    },
                );
                true
            }
            MidiAction::Hue { groups } => {
                if !knob {
                    return false;
                }
                engine.apply_group_state(
                    groups,
                    GroupUpdate {
                        color: Some(hsv_to_rgb(v.min(0.999), 1.0, 1.0)),
                        ..GroupUpdate::default()
                    },
                );
                true
            }
        }
    }

    /// Averages the last few tap intervals; a pause of 2 s starts over.
    fn tap(&mut self, engine: &mut EngineData, now: Instant) -> bool {
        if self
            .taps
            .last()
            .is_some_and(|last| now.duration_since(*last) > Duration::from_secs(2))
        {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() < 2 {
            return false;
        }
        let span = now.duration_since(self.taps[0]).as_secs_f32();
        let interval = span / (self.taps.len() - 1) as f32;
        if interval <= 0.0 {
            return false;
        }
        let bpm = (60.0 / interval).clamp(40.0, 240.0);
        engine.project.meta.bpm = (bpm * 10.0).round() / 10.0;
        true
    }
}

fn toggle(press: bool, flag: &mut bool) -> bool {
    if press {
        *flag = !*flag;
    }
    press
}

fn hold(edge: bool, press: bool, flag: &mut bool) -> bool {
    if edge {
        *flag = press;
    }
    edge
}

fn lerp(min: f32, max: f32, t: f32) -> f32 {
    min + (max - min) * t.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::test_engine_data;
    use crate::midi::config::mpd218_preset;

    fn note_on(n: u8) -> [u8; 3] {
        [0x99, n, 100] // channel 10
    }
    fn note_off(n: u8) -> [u8; 3] {
        [0x89, n, 0]
    }
    fn cc(n: u8, v: u8) -> [u8; 3] {
        [0xB0, n, v]
    }

    fn send(d: &mut Dispatcher, e: &mut EngineData, m: &[MidiMapping], bytes: &[u8]) -> bool {
        let msg = MidiMessage::parse(bytes).expect("valid message");
        d.handle(e, m, &msg, Instant::now())
    }

    #[test]
    fn parses_note_cc_and_ignores_the_rest() {
        assert_eq!(
            MidiMessage::parse(&[0x99, 36, 90]),
            Some(MidiMessage {
                kind: MidiKind::Note,
                channel: 10,
                number: 36,
                value: 90
            })
        );
        assert_eq!(MidiMessage::parse(&[0x89, 36, 64]).unwrap().value, 0);
        assert_eq!(MidiMessage::parse(&[0xB0, 3, 127]).unwrap().kind, MidiKind::Cc);
        assert_eq!(MidiMessage::parse(&[0xF8]), None); // clock
        assert_eq!(MidiMessage::parse(&[0xD9, 40]), None); // aftertouch
        assert_eq!(MidiMessage::parse(&[]), None);
    }

    #[test]
    fn preset_pads_and_knobs_drive_the_engine() {
        let mut engine = test_engine_data();
        let mappings = mpd218_preset();
        let mut d = Dispatcher::default();
        // Independent of which effects the shipped rig starts with.
        for fx in &mut engine.project.effects {
            fx.enabled = false;
        }

        // Effect toggle on press only, and it un-pauses manual mode.
        engine.manual_pauses_effects = true;
        assert!(send(&mut d, &mut engine, &mappings, &note_on(44)));
        assert!(!send(&mut d, &mut engine, &mappings, &note_off(44)));
        let circle = engine.project.effects.iter().find(|f| f.id == "fx-circle").unwrap();
        assert!(circle.enabled);
        assert!(!engine.manual_pauses_effects);
        send(&mut d, &mut engine, &mappings, &note_on(44));
        send(&mut d, &mut engine, &mappings, &note_off(44));
        assert!(!engine.project.effects.iter().find(|f| f.id == "fx-circle").unwrap().enabled);

        // Momentary strobe flash.
        send(&mut d, &mut engine, &mappings, &note_on(48));
        assert!(engine.live_performance.strobe_flash);
        send(&mut d, &mut engine, &mappings, &note_off(48));
        assert!(!engine.live_performance.strobe_flash);

        // Color pad paints every fixture.
        send(&mut d, &mut engine, &mappings, &note_on(36));
        assert!(engine.base_states.values().all(|s| s.color == [1.0, 0.14, 0.14]));

        // Show phase toggles.
        send(&mut d, &mut engine, &mappings, &note_on(53));
        assert_eq!(engine.active_phase_id.as_deref(), Some("phase-drop"));
        send(&mut d, &mut engine, &mappings, &note_off(53));
        send(&mut d, &mut engine, &mappings, &note_on(53));
        assert_eq!(engine.active_phase_id, None);

        // Knobs: grand master and BPM range.
        send(&mut d, &mut engine, &mappings, &cc(3, 0));
        assert_eq!(engine.grand_master, 0.0);
        send(&mut d, &mut engine, &mappings, &cc(9, 127));
        assert_eq!(engine.project.meta.bpm, 180.0);
        send(&mut d, &mut engine, &mappings, &cc(13, 127));
        assert_eq!(
            engine.project.effects.iter().find(|f| f.id == "fx-circle").unwrap().size,
            90.0
        );

        // Unmapped controls do nothing.
        assert!(!send(&mut d, &mut engine, &mappings, &note_on(99)));
    }

    #[test]
    fn cc_buttons_toggle_once_per_press_and_channels_filter() {
        let mut engine = test_engine_data();
        let mappings = vec![MidiMapping {
            id: "x".into(),
            name: String::new(),
            trigger: MidiTrigger::Cc {
                channel: Some(2),
                number: 20,
            },
            action: MidiAction::Blackout,
        }];
        let mut d = Dispatcher::default();
        // Wrong channel (1) is ignored.
        assert!(!send(&mut d, &mut engine, &mappings, &[0xB0, 20, 127]));
        // Channel 2: rising edge toggles once, holding high does not re-toggle.
        send(&mut d, &mut engine, &mappings, &[0xB1, 20, 127]);
        send(&mut d, &mut engine, &mappings, &[0xB1, 20, 120]);
        assert!(engine.blackout);
        send(&mut d, &mut engine, &mappings, &[0xB1, 20, 0]);
        send(&mut d, &mut engine, &mappings, &[0xB1, 20, 127]);
        assert!(!engine.blackout);
    }

    #[test]
    fn tap_tempo_averages_taps_and_resets_after_a_pause() {
        let mut engine = test_engine_data();
        let mut d = Dispatcher::default();
        let t0 = Instant::now();
        for i in 0..4 {
            d.tap(&mut engine, t0 + Duration::from_millis(500 * i));
        }
        assert_eq!(engine.project.meta.bpm, 120.0);
        // After a long pause the first new tap alone changes nothing.
        assert!(!d.tap(&mut engine, t0 + Duration::from_secs(10)));
        assert_eq!(engine.project.meta.bpm, 120.0);
    }
}
