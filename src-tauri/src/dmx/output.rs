use std::net::UdpSocket;

use serde::{Deserialize, Serialize};

use super::open_dmx::OpenDmxOutput;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputProtocol {
    None,
    ArtNet,
    Sacn,
    /// Cheap FTDI USB-DMX cable driven directly via its (virtual) serial port.
    OpenDmx,
}

/// Missing keys fall back to `OutputConfig::default()`, so a hand-edited
/// `settings.json` only needs the values that differ.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutputConfig {
    pub protocol: OutputProtocol,
    /// Destination IP (e.g. "127.0.0.1" for local OLA daemon or LAN Art-Net/sACN node)
    pub target_host: String,
    /// Optional explicit port override (defaults: 6454 for Art-Net, 5568 for sACN)
    pub port: u16,
    pub enabled: bool,
    /// Serial port of an FTDI "Open DMX" cable (e.g. "COM3" or "/dev/ttyUSB0").
    #[serde(default)]
    pub serial_port: String,
    /// Universe sent to the Open DMX cable (single-universe device).
    #[serde(default = "default_universe")]
    pub universe: u16,
}

fn default_universe() -> u16 {
    1
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            protocol: OutputProtocol::Sacn,
            target_host: "127.0.0.1".to_string(),
            port: 5568,
            enabled: false,
            serial_port: String::new(),
            universe: 1,
        }
    }
}

pub trait DmxOutput: Send {
    fn send_universe(&mut self, universe: u16, data: &[u8; 512]) -> Result<(), String>;
}

pub struct NullOutput;

impl DmxOutput for NullOutput {
    fn send_universe(&mut self, _universe: u16, _data: &[u8; 512]) -> Result<(), String> {
        Ok(())
    }
}

pub struct ArtNetOutput {
    socket: UdpSocket,
    target: String,
    sequence: u8,
}

impl ArtNetOutput {
    pub fn new(host: &str, port: u16) -> Result<Self, String> {
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("Art-Net bind: {e}"))?;
        let _ = socket.set_broadcast(true);
        let _ = socket.set_nonblocking(true);
        Ok(Self {
            socket,
            target: format!("{}:{}", host, if port == 0 { 6454 } else { port }),
            sequence: 1,
        })
    }

    pub fn build_packet(universe_1_based: u16, sequence: u8, data: &[u8; 512]) -> [u8; 18 + 512] {
        let mut pkt = [0u8; 18 + 512];
        // "Art-Net\0"
        pkt[0..8].copy_from_slice(b"Art-Net\0");
        // OpCode ArtDmx = 0x5000 (little-endian)
        pkt[8] = 0x00;
        pkt[9] = 0x50;
        // ProtVer = 14 (big-endian)
        pkt[10] = 0x00;
        pkt[11] = 14;
        // Sequence (1..=255)
        pkt[12] = sequence;
        // Physical port
        pkt[13] = 0;
        // Port-Address (0-based 15-bit little-endian: SubUni + Net)
        let artnet_uni = universe_1_based.saturating_sub(1);
        pkt[14] = (artnet_uni & 0xFF) as u8;
        pkt[15] = ((artnet_uni >> 8) & 0x7F) as u8;
        // Data length = 512 (big-endian)
        pkt[16] = 0x02;
        pkt[17] = 0x00;
        pkt[18..530].copy_from_slice(data);
        pkt
    }
}

impl DmxOutput for ArtNetOutput {
    fn send_universe(&mut self, universe: u16, data: &[u8; 512]) -> Result<(), String> {
        let pkt = Self::build_packet(universe, self.sequence, data);
        self.sequence = self.sequence.wrapping_add(1).max(1);
        self.socket
            .send_to(&pkt, &self.target)
            .map_err(|e| format!("Art-Net send: {e}"))?;
        Ok(())
    }
}

pub struct SacnOutput {
    socket: UdpSocket,
    target: String,
    cid: [u8; 16],
    sequence: u8,
}

impl SacnOutput {
    pub fn new(host: &str, port: u16) -> Result<Self, String> {
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("sACN bind: {e}"))?;
        let _ = socket.set_nonblocking(true);
        let cid = *uuid::Uuid::new_v4().as_bytes();
        Ok(Self {
            socket,
            target: format!("{}:{}", host, if port == 0 { 5568 } else { port }),
            cid,
            sequence: 0,
        })
    }

    /// Build a standard ANSI E1.31-2018 (sACN) Data Packet (638 bytes total).
    pub fn build_packet(
        universe_1_based: u16,
        sequence: u8,
        cid: &[u8; 16],
        data: &[u8; 512],
    ) -> [u8; 638] {
        let mut pkt = [0u8; 638];

        // --- Root Layer (38 bytes: 0..38) ---
        pkt[0..2].copy_from_slice(&0x0010u16.to_be_bytes()); // Preamble Size
        pkt[2..4].copy_from_slice(&0x0000u16.to_be_bytes()); // Post-amble Size
        pkt[4..16].copy_from_slice(b"ASC-E1.17\0\0\0"); // ACN Packet Identifier
        // Flags (0x7) + Length (638 - 16 = 622 = 0x026E)
        pkt[16..18].copy_from_slice(&(0x7000u16 | 622).to_be_bytes());
        pkt[18..22].copy_from_slice(&0x0000_0004u32.to_be_bytes()); // VECTOR_ROOT_E131_DATA
        pkt[22..38].copy_from_slice(cid);

        // --- Framing Layer (77 bytes: 38..115) ---
        // Flags (0x7) + Length (638 - 38 = 600 = 0x0258)
        pkt[38..40].copy_from_slice(&(0x7000u16 | 600).to_be_bytes());
        pkt[40..44].copy_from_slice(&0x0000_0002u32.to_be_bytes()); // VECTOR_E131_DATA_PACKET
        let source_name = b"Beamline";
        pkt[44..44 + source_name.len()].copy_from_slice(source_name); // Source Name (64 bytes UTF-8)
        pkt[108] = 100; // Priority (0..200, default 100)
        pkt[109..111].copy_from_slice(&0u16.to_be_bytes()); // Sync Address
        pkt[111] = sequence;
        pkt[112] = 0; // Options
        pkt[113..115].copy_from_slice(&universe_1_based.max(1).to_be_bytes());

        // --- DMP Layer (523 bytes: 115..638) ---
        // Flags (0x7) + Length (638 - 115 = 523 = 0x020B)
        pkt[115..117].copy_from_slice(&(0x7000u16 | 523).to_be_bytes());
        pkt[117] = 0x02; // VECTOR_DMP_SET_PROPERTY
        pkt[118] = 0xA1; // Address Type & Data Type
        pkt[119..121].copy_from_slice(&0x0000u16.to_be_bytes()); // First Property Address
        pkt[121..123].copy_from_slice(&0x0001u16.to_be_bytes()); // Address Increment
        pkt[123..125].copy_from_slice(&513u16.to_be_bytes()); // Property Value Count (start code + 512)
        pkt[125] = 0x00; // DMX512 Start Code
        pkt[126..638].copy_from_slice(data);

        pkt
    }
}

impl DmxOutput for SacnOutput {
    fn send_universe(&mut self, universe: u16, data: &[u8; 512]) -> Result<(), String> {
        let pkt = Self::build_packet(universe, self.sequence, &self.cid, data);
        self.sequence = self.sequence.wrapping_add(1);
        self.socket
            .send_to(&pkt, &self.target)
            .map_err(|e| format!("sACN send: {e}"))?;
        Ok(())
    }
}

pub fn create_output(cfg: &OutputConfig) -> Result<Box<dyn DmxOutput>, String> {
    if !cfg.enabled || cfg.protocol == OutputProtocol::None {
        return Ok(Box::new(NullOutput));
    }
    match cfg.protocol {
        OutputProtocol::None => Ok(Box::new(NullOutput)),
        OutputProtocol::ArtNet => Ok(Box::new(ArtNetOutput::new(&cfg.target_host, cfg.port)?)),
        OutputProtocol::Sacn => Ok(Box::new(SacnOutput::new(&cfg.target_host, cfg.port)?)),
        OutputProtocol::OpenDmx => Ok(Box::new(OpenDmxOutput::new(&cfg.serial_port, cfg.universe)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_artnet_and_sacn_packets() {
        let mut dmx = [0u8; 512];
        dmx[0] = 255;
        dmx[511] = 42;

        let artnet = ArtNetOutput::build_packet(1, 7, &dmx);
        assert_eq!(&artnet[0..8], b"Art-Net\0");
        assert_eq!(artnet[8], 0x00);
        assert_eq!(artnet[9], 0x50);
        assert_eq!(artnet[14], 0); // universe 1 -> Art-Net 0
        assert_eq!(artnet[18], 255);
        assert_eq!(artnet[529], 42);

        let sacn = SacnOutput::build_packet(1, 3, &[1u8; 16], &dmx);
        assert_eq!(&sacn[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(u16::from_be_bytes([sacn[113], sacn[114]]), 1);
        assert_eq!(sacn[125], 0); // DMX start code
        assert_eq!(sacn[126], 255);
        assert_eq!(sacn[637], 42);
    }
}
