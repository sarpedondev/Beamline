//! Direct DMX512 output for cheap FTDI-based "Open DMX" USB cables.
//!
//! These cables have no microcontroller: the host has to generate the whole
//! DMX512 line protocol itself (BREAK, MARK-AFTER-BREAK, start code + 512 slots
//! at 250 kbit/s, 8N2). We drive the FTDI chip through its virtual COM port
//! (Windows: COMx via the FTDI VCP driver, Linux: /dev/ttyUSBx via ftdi_sio),
//! so no OLA daemon or libftdi is required.
//!
//! A dedicated writer thread owns the serial port and continuously refreshes
//! the line with the most recent frame; the engine thread only swaps in new
//! data and never blocks on USB I/O.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;
use serialport::{DataBits, FlowControl, Parity, SerialPort, SerialPortType, StopBits};

use super::output::DmxOutput;

const DMX_BAUD: u32 = 250_000;
/// Start code + 512 slots.
const FRAME_LEN: usize = 513;
/// 1 start bit + 8 data bits + 2 stop bits per slot at 250 kbit/s = 44 µs.
const FRAME_WIRE_TIME: Duration = Duration::from_micros(FRAME_LEN as u64 * 44);
/// Extra idle time after the last slot so the FTDI TX FIFO has fully drained
/// before the next BREAK (a BREAK would otherwise truncate the frame).
const DRAIN_MARGIN: Duration = Duration::from_micros(1_500);
/// DMX512 requires BREAK >= 92 µs and MAB >= 12 µs. The USB round trip of the
/// break requests is usually longer than this already; these are lower bounds.
const MIN_BREAK: Duration = Duration::from_micros(110);
const MIN_MAB: Duration = Duration::from_micros(16);
const RECONNECT_DELAY: Duration = Duration::from_millis(1_000);

/// FTDI's USB vendor id (FT232R / FT232RL are used in nearly all cheap cables).
const FTDI_VID: u16 = 0x0403;

struct Shared {
    frame: Mutex<[u8; 512]>,
    error: Mutex<Option<String>>,
    stop: AtomicBool,
}

pub struct OpenDmxOutput {
    universe: u16,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl OpenDmxOutput {
    pub fn new(port_name: &str, universe: u16) -> Result<Self, String> {
        let port_name = port_name.trim().to_string();
        if port_name.is_empty() {
            return Err("Open DMX: kein serieller Port ausgewählt".to_string());
        }

        let shared = Arc::new(Shared {
            frame: Mutex::new([0u8; 512]),
            error: Mutex::new(None),
            stop: AtomicBool::new(false),
        });

        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("beamline-open-dmx".to_string())
            .spawn(move || run_writer(&port_name, &worker_shared))
            .map_err(|e| format!("Open DMX: Thread konnte nicht gestartet werden: {e}"))?;

        Ok(Self {
            universe: universe.max(1),
            shared,
            worker: Some(worker),
        })
    }
}

impl DmxOutput for OpenDmxOutput {
    fn send_universe(&mut self, universe: u16, data: &[u8; 512]) -> Result<(), String> {
        if universe == self.universe
            && let Ok(mut frame) = self.shared.frame.lock()
        {
            *frame = *data;
        }
        match self.shared.error.lock() {
            Ok(err) => err.clone().map_or(Ok(()), Err),
            Err(_) => Ok(()),
        }
    }
}

impl Drop for OpenDmxOutput {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn set_error(shared: &Shared, err: Option<String>) {
    if let Ok(mut slot) = shared.error.lock() {
        *slot = err;
    }
}

/// Sleeps in small steps so a stop request is honoured quickly.
fn sleep_unless_stopped(shared: &Shared, total: Duration) {
    let deadline = Instant::now() + total;
    while !shared.stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(50)));
    }
}

/// Busy-waits for very short intervals where OS sleep granularity is too coarse.
fn spin_for(duration: Duration) {
    let start = Instant::now();
    while start.elapsed() < duration {
        std::hint::spin_loop();
    }
}

fn open_port(port_name: &str) -> Result<Box<dyn SerialPort>, String> {
    let mut port = serialport::new(port_name, DMX_BAUD)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::Two)
        .flow_control(FlowControl::None)
        .timeout(Duration::from_millis(500))
        .open()
        .map_err(|e| format!("Open DMX: {port_name} konnte nicht geöffnet werden: {e}"))?;
    // Same as OLA's FTDI plugin / the Enttec Open DMX reference code: RTS low.
    let _ = port.write_request_to_send(false);
    let _ = port.clear(serialport::ClearBuffer::All);
    Ok(port)
}

fn write_frame(port: &mut dyn SerialPort, packet: &[u8; FRAME_LEN]) -> Result<(), String> {
    port.set_break().map_err(|e| format!("Open DMX break: {e}"))?;
    spin_for(MIN_BREAK);
    port.clear_break().map_err(|e| format!("Open DMX break: {e}"))?;
    spin_for(MIN_MAB);

    let started = Instant::now();
    port.write_all(packet).map_err(|e| format!("Open DMX write: {e}"))?;
    port.flush().map_err(|e| format!("Open DMX write: {e}"))?;

    // write()/flush() return once the driver has the data, not once it is on
    // the wire. Wait for the frame to be physically transmitted.
    let on_wire = FRAME_WIRE_TIME + DRAIN_MARGIN;
    let elapsed = started.elapsed();
    if elapsed < on_wire {
        thread::sleep(on_wire - elapsed);
    }
    Ok(())
}

fn run_writer(port_name: &str, shared: &Shared) {
    let mut packet = [0u8; FRAME_LEN]; // packet[0] = DMX start code 0x00

    while !shared.stop.load(Ordering::Relaxed) {
        let mut port = match open_port(port_name) {
            Ok(port) => {
                set_error(shared, None);
                port
            }
            Err(err) => {
                set_error(shared, Some(err));
                sleep_unless_stopped(shared, RECONNECT_DELAY);
                continue;
            }
        };

        while !shared.stop.load(Ordering::Relaxed) {
            if let Ok(frame) = shared.frame.lock() {
                packet[1..].copy_from_slice(&*frame);
            }
            if let Err(err) = write_frame(port.as_mut(), &packet) {
                set_error(shared, Some(format!("{err} (Kabel getrennt?)")));
                break;
            }
        }

        drop(port);
        if !shared.stop.load(Ordering::Relaxed) {
            sleep_unless_stopped(shared, RECONNECT_DELAY);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialPortSummary {
    pub name: String,
    pub description: String,
    pub is_ftdi: bool,
}

/// Lists serial ports, FTDI devices (likely DMX cables) first.
pub fn list_serial_ports() -> Vec<SerialPortSummary> {
    let mut ports: Vec<SerialPortSummary> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let (description, is_ftdi) = match &p.port_type {
                SerialPortType::UsbPort(info) => {
                    let label = [info.manufacturer.as_deref(), info.product.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let label = if label.is_empty() {
                        format!("USB {:04x}:{:04x}", info.vid, info.pid)
                    } else {
                        label
                    };
                    (label, info.vid == FTDI_VID)
                }
                SerialPortType::BluetoothPort => ("Bluetooth".to_string(), false),
                SerialPortType::PciPort => ("PCI".to_string(), false),
                SerialPortType::Unknown => (String::new(), false),
            };
            SerialPortSummary {
                name: p.port_name,
                description,
                is_ftdi,
            }
        })
        .collect();

    let is_usb_tty = |name: &str| name.contains("ttyUSB") || name.contains("ttyACM");
    ports.sort_by(|a, b| {
        b.is_ftdi
            .cmp(&a.is_ftdi)
            .then(is_usb_tty(&b.name).cmp(&is_usb_tty(&a.name)))
            .then(a.name.cmp(&b.name))
    });
    ports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_timing_fits_dmx_refresh() {
        // 513 slots * 44 µs ≈ 22.6 ms → ~40 Hz with break, MAB and drain margin.
        assert_eq!(FRAME_WIRE_TIME, Duration::from_micros(22_572));
        assert!(FRAME_WIRE_TIME + DRAIN_MARGIN < Duration::from_millis(25));
    }

    #[test]
    fn empty_port_name_is_rejected() {
        assert!(OpenDmxOutput::new("  ", 1).is_err());
    }
}
