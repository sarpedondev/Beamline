//! Background thread that keeps a MIDI input open (reconnecting when the
//! controller is plugged in or out), applies the mapping and tells the UI.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use midir::{Ignore, MidiInput, MidiInputConnection};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::config::MidiConfig;
use super::dispatch::{Dispatcher, MidiMessage};
use crate::engine::EngineData;

/// Event with every received note/CC (for the monitor and "Lernen").
pub const MIDI_EVENT: &str = "midi-event";
/// Event after MIDI changed the engine, so the UI reloads its snapshot.
pub const ENGINE_CHANGED_EVENT: &str = "engine-changed";

const SCAN_INTERVAL: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiStatus {
    /// Name of the input that is open right now.
    pub connected_port: Option<String>,
    pub available_ports: Vec<String>,
    pub error: Option<String>,
    pub last_message: Option<MidiMessage>,
}

pub struct MidiShared {
    pub config: MidiConfig,
    pub status: MidiStatus,
    /// Bumped on every config change so the thread reconnects if needed.
    pub generation: u64,
}

/// Tauri-managed handle to the MIDI state.
pub struct MidiHandle {
    pub shared: Arc<Mutex<MidiShared>>,
}

impl MidiHandle {
    pub fn new(config: MidiConfig) -> Self {
        Self {
            shared: Arc::new(Mutex::new(MidiShared {
                config,
                status: MidiStatus::default(),
                generation: 0,
            })),
        }
    }

    pub fn start(&self, app: AppHandle, engine: Arc<Mutex<EngineData>>) {
        let shared = Arc::clone(&self.shared);
        let spawned = thread::Builder::new()
            .name("beamline-midi".to_string())
            .spawn(move || run(app, engine, shared));
        if let Err(err) = spawned {
            eprintln!("Beamline: MIDI thread could not start: {err}");
        }
    }
}

struct OpenInput {
    // Kept alive: dropping it closes the port.
    _connection: MidiInputConnection<()>,
    port_name: String,
    generation: u64,
}

fn run(app: AppHandle, engine: Arc<Mutex<EngineData>>, shared: Arc<Mutex<MidiShared>>) {
    let (tx, rx) = mpsc::channel::<MidiMessage>();
    let mut input: Option<OpenInput> = None;
    let mut dispatcher = Dispatcher::default();
    let mut last_scan: Option<Instant> = None;

    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(msg) => {
                let mappings = {
                    let mut guard = shared.lock().expect("midi mutex poisoned");
                    guard.status.last_message = Some(msg);
                    guard.config.mappings.clone()
                };
                let changed = {
                    let mut eng = engine.lock().expect("engine mutex poisoned");
                    dispatcher.handle(&mut eng, &mappings, &msg, Instant::now())
                };
                let _ = app.emit(MIDI_EVENT, msg);
                if changed {
                    let _ = app.emit(ENGINE_CHANGED_EVENT, ());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        if last_scan.is_none_or(|t| t.elapsed() >= SCAN_INTERVAL) {
            last_scan = Some(Instant::now());
            scan(&shared, &mut input, &tx, &app);
        }
    }
}

/// Lists inputs, closes the open one if it vanished or the config changed,
/// and opens the configured input if none is open.
fn scan(
    shared: &Arc<Mutex<MidiShared>>,
    input: &mut Option<OpenInput>,
    tx: &mpsc::Sender<MidiMessage>,
    app: &AppHandle,
) {
    let (enabled, wanted, generation) = {
        let guard = shared.lock().expect("midi mutex poisoned");
        (guard.config.enabled, guard.config.port.trim().to_lowercase(), guard.generation)
    };

    let mut midi_in = match MidiInput::new("Beamline") {
        Ok(m) => m,
        Err(err) => {
            set_status(shared, app, None, Vec::new(), Some(format!("MIDI nicht verfügbar: {err}")));
            return;
        }
    };
    midi_in.ignore(Ignore::All);
    let ports = midi_in.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|p| midi_in.port_name(p).unwrap_or_default())
        .collect();

    if let Some(open) = input
        && (!enabled || open.generation != generation || !names.contains(&open.port_name))
    {
        *input = None;
    }

    let mut error = None;
    if input.is_none() && enabled {
        let pick = names.iter().position(|n| wanted.is_empty() || n.to_lowercase().contains(&wanted));
        if let Some(idx) = pick {
            let port_name = names[idx].clone();
            let sender = tx.clone();
            match midi_in.connect(
                &ports[idx],
                "beamline-in",
                move |_stamp, bytes, _| {
                    if let Some(msg) = MidiMessage::parse(bytes) {
                        let _ = sender.send(msg);
                    }
                },
                (),
            ) {
                Ok(connection) => {
                    *input = Some(OpenInput {
                        _connection: connection,
                        port_name,
                        generation,
                    });
                }
                Err(err) => {
                    error = Some(format!(
                        "„{port_name}“ konnte nicht geöffnet werden ({err}). Unter Windows kann nur ein Programm den Controller öffnen: rekordbox/DAW kurz schließen, Beamline verbindet sich dann von selbst (danach kann das andere Programm wieder starten)."
                    ));
                }
            }
        }
    }

    let connected = input.as_ref().map(|i| i.port_name.clone());
    set_status(shared, app, connected, names, error);
}

fn set_status(
    shared: &Arc<Mutex<MidiShared>>,
    app: &AppHandle,
    connected: Option<String>,
    ports: Vec<String>,
    error: Option<String>,
) {
    let changed = {
        let mut guard = shared.lock().expect("midi mutex poisoned");
        let status = &mut guard.status;
        let changed =
            status.connected_port != connected || status.available_ports != ports || status.error != error;
        status.connected_port = connected;
        status.available_ports = ports;
        status.error = error;
        changed
    };
    if changed {
        let _ = app.emit("midi-status-changed", ());
    }
}
