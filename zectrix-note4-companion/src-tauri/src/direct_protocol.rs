use std::io::Write;

use anyhow::{anyhow, bail, Context, Result};
use flate2::{write::ZlibEncoder, Compression};
use image::GenericImageView;
use uuid::Uuid;

use crate::models::EInkImageFormat;

pub const MAGIC: [u8; 2] = [0x4E, 0x34]; // "N4"
pub const PROTOCOL_VERSION: u8 = 1;
pub const OTA_SWITCH_CONFIRM_MAGIC: u32 = 0x5A45_4354; // "ZECT"
pub const HEADER_SIZE: usize = 7;
pub const CRC_SIZE: usize = 2;
pub const MAX_PAYLOAD_LEN: usize = 4096;

pub const PANEL_WIDTH: usize = 400;
pub const PANEL_HEIGHT: usize = 300;
pub const BYTES_1BPP: usize = PANEL_WIDTH * PANEL_HEIGHT / 8; // 15_000
pub const BYTES_4BPP: usize = PANEL_WIDTH * PANEL_HEIGHT / 2; // 60_000

// Custom 128-bit BLE GATT UUIDs matching note4-link-firmware/main/ble_transport.cc
pub const BLE_SERVICE_UUID: Uuid = Uuid::from_u128(0x7a656374_7269_7800_4e34_000000000001);
pub const BLE_RX_CHAR_UUID: Uuid = Uuid::from_u128(0x7a656374_7269_7800_4e34_000000000002);
pub const BLE_TX_CHAR_UUID: Uuid = Uuid::from_u128(0x7a656374_7269_7800_4e34_000000000003);
pub const BLE_NAME_PREFIX: &str = "NOTE4-Link-";

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgType {
    Hello = 0x01,
    StatusReq = 0x02,
    FrameBegin = 0x03,
    FrameChunk = 0x04,
    FrameCommit = 0x05,
    PlayChime = 0x06,
    PairAuth = 0x07,
    SleepCover = 0x08,
    SwitchOtaSlot = 0x09,

    HelloAck = 0x81,
    StatusAck = 0x82,
    FrameAck = 0x83,
    KeyEvent = 0x84,
    PairResult = 0x85,
    OtaSwitchAck = 0x86,
}

impl MsgType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0x01 => Some(Self::Hello),
            0x02 => Some(Self::StatusReq),
            0x03 => Some(Self::FrameBegin),
            0x04 => Some(Self::FrameChunk),
            0x05 => Some(Self::FrameCommit),
            0x06 => Some(Self::PlayChime),
            0x07 => Some(Self::PairAuth),
            0x08 => Some(Self::SleepCover),
            0x09 => Some(Self::SwitchOtaSlot),
            0x81 => Some(Self::HelloAck),
            0x82 => Some(Self::StatusAck),
            0x83 => Some(Self::FrameAck),
            0x84 => Some(Self::KeyEvent),
            0x85 => Some(Self::PairResult),
            0x86 => Some(Self::OtaSwitchAck),
            _ => None,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameAckStatus {
    OkDisplayed = 0,
    CrcErr = 1,
    Oom = 2,
    Busy = 3,
    BadFormat = 4,
    NeedRetransmit = 5,
    AuthRequired = 6,
}

impl FrameAckStatus {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::OkDisplayed,
            1 => Self::CrcErr,
            2 => Self::Oom,
            3 => Self::Busy,
            4 => Self::BadFormat,
            5 => Self::NeedRetransmit,
            _ => Self::AuthRequired,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub version: u8,
    pub flags: u8,
    pub msg_type: MsgType,
    pub seq: u8,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelloAck {
    pub fw_version: String,
    pub dual_boot_available: bool,
    pub active_ota_slot: u8,
    pub battery_percent: u8,
    pub charging: bool,
    pub paired: bool,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusAck {
    pub battery_percent: u8,
    pub charging: bool,
    pub battery_mv: u16,
    pub rssi_dbm: i8,
    pub transport_code: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameAck {
    pub frame_id: u16,
    pub status: FrameAckStatus,
    pub next_offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedDirectFrame {
    pub width: u16,
    pub height: u16,
    pub bpp: u8,
    pub compression: u8,
    pub payload: Vec<u8>,
    pub crc32: u32,
}

pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn encode_packet(msg_type: MsgType, seq: u8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u16;
    let mut out = Vec::with_capacity(HEADER_SIZE + payload.len() + CRC_SIZE);
    out.extend_from_slice(&MAGIC);
    out.push((PROTOCOL_VERSION << 4) & 0xF0);
    out.push(msg_type as u8);
    out.push(seq);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(payload);
    let crc = crc16_ccitt(&out[2..]);
    out.extend_from_slice(&crc.to_le_bytes());
    out
}

pub fn build_hello_payload(unix_ts: u64, client_name: &str) -> Vec<u8> {
    let name_bytes = client_name.as_bytes();
    let trimmed = &name_bytes[..name_bytes.len().min(64)];
    let mut buf = Vec::with_capacity(9 + trimmed.len());
    buf.extend_from_slice(&unix_ts.to_le_bytes());
    buf.push(trimmed.len() as u8);
    buf.extend_from_slice(trimmed);
    buf
}

pub fn build_pair_auth_payload(pin: &str) -> Vec<u8> {
    let b = pin.trim().as_bytes();
    let trimmed = &b[..b.len().min(16)];
    let mut buf = Vec::with_capacity(1 + trimmed.len());
    buf.push(trimmed.len() as u8);
    buf.extend_from_slice(trimmed);
    buf
}

pub fn build_frame_begin_payload(frame_id: u16, encoded: &EncodedDirectFrame) -> Vec<u8> {
    let mut buf = Vec::with_capacity(25);
    buf.extend_from_slice(&frame_id.to_le_bytes());
    buf.extend_from_slice(&encoded.width.to_le_bytes());
    buf.extend_from_slice(&encoded.height.to_le_bytes());
    buf.push(encoded.bpp);
    buf.push(encoded.compression);
    buf.push(0); // refresh_mode: 0 = full
    buf.extend_from_slice(&0u16.to_le_bytes()); // rect_x
    buf.extend_from_slice(&0u16.to_le_bytes()); // rect_y
    buf.extend_from_slice(&encoded.width.to_le_bytes());
    buf.extend_from_slice(&encoded.height.to_le_bytes());
    buf.extend_from_slice(&(encoded.payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(&encoded.crc32.to_le_bytes());
    buf
}

pub fn build_frame_chunk_payload(frame_id: u16, offset: u32, chunk: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(6 + chunk.len());
    buf.extend_from_slice(&frame_id.to_le_bytes());
    buf.extend_from_slice(&offset.to_le_bytes());
    buf.extend_from_slice(chunk);
    buf
}

pub fn build_frame_commit_payload(frame_id: u16) -> Vec<u8> {
    frame_id.to_le_bytes().to_vec()
}

pub fn build_switch_ota_payload() -> Vec<u8> {
    OTA_SWITCH_CONFIRM_MAGIC.to_le_bytes().to_vec()
}

pub fn parse_hello_ack(payload: &[u8]) -> Result<HelloAck> {
    if payload.len() < 24 {
        bail!("HELLO_ACK too short ({} bytes)", payload.len());
    }
    let id_slice = &payload[8..24];
    let nul = id_slice.iter().position(|&b| b == 0).unwrap_or(id_slice.len());
    let device_id = String::from_utf8_lossy(&id_slice[..nul]).to_string();
    Ok(HelloAck {
        fw_version: format!("{}.{}.{}", payload[0], payload[1], payload[2]),
        dual_boot_available: payload[3] != 0,
        active_ota_slot: payload[4],
        battery_percent: payload[5],
        charging: payload[6] != 0,
        paired: payload[7] != 0,
        device_id,
    })
}

pub fn parse_status_ack(payload: &[u8]) -> Result<StatusAck> {
    if payload.len() < 6 {
        bail!("STATUS_ACK too short ({} bytes)", payload.len());
    }
    Ok(StatusAck {
        battery_percent: payload[0],
        charging: payload[1] != 0,
        battery_mv: u16::from_le_bytes([payload[2], payload[3]]),
        rssi_dbm: payload[4] as i8,
        transport_code: payload[5],
    })
}

pub fn parse_frame_ack(payload: &[u8]) -> Result<FrameAck> {
    if payload.len() < 7 {
        bail!("FRAME_ACK too short ({} bytes)", payload.len());
    }
    Ok(FrameAck {
        frame_id: u16::from_le_bytes([payload[0], payload[1]]),
        status: FrameAckStatus::from_u8(payload[2]),
        next_offset: u32::from_le_bytes([payload[3], payload[4], payload[5], payload[6]]),
    })
}

#[derive(Default)]
pub struct StreamParser {
    buf: Vec<u8>,
}

impl StreamParser {
    pub fn feed(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();

        loop {
            let Some(pos) = self.buf.windows(2).position(|w| w == MAGIC) else {
                // Keep trailing 'N' in case magic spans two chunks
                if self.buf.last() == Some(&MAGIC[0]) {
                    self.buf = vec![MAGIC[0]];
                } else {
                    self.buf.clear();
                }
                break;
            };
            if pos > 0 {
                self.buf.drain(0..pos);
            }
            if self.buf.len() < HEADER_SIZE {
                break;
            }
            let payload_len = u16::from_le_bytes([self.buf[5], self.buf[6]]) as usize;
            if payload_len > MAX_PAYLOAD_LEN {
                self.buf.drain(0..2);
                continue;
            }
            let total = HEADER_SIZE + payload_len + CRC_SIZE;
            if self.buf.len() < total {
                break;
            }
            let computed = crc16_ccitt(&self.buf[2..HEADER_SIZE + payload_len]);
            let received = u16::from_le_bytes([
                self.buf[HEADER_SIZE + payload_len],
                self.buf[HEADER_SIZE + payload_len + 1],
            ]);
            if computed == received {
                if let Some(msg_type) = MsgType::from_u8(self.buf[3]) {
                    out.push(Packet {
                        version: (self.buf[2] >> 4) & 0x0F,
                        flags: self.buf[2] & 0x0F,
                        msg_type,
                        seq: self.buf[4],
                        payload: self.buf[HEADER_SIZE..HEADER_SIZE + payload_len].to_vec(),
                    });
                }
                self.buf.drain(0..total);
            } else {
                // Bad CRC: advance past magic and resync
                self.buf.drain(0..2);
            }
        }
        out
    }
}

/// Converts a 400x300 PNG into SSD2683 `zectrix_epd` packed pixels + zlib compression.
/// - `Mono`: 1bpp, MSB-first, 1 = white, 0 = black (15,000 raw bytes)
/// - `Gray4` / `Gray16`: 4bpp, high nibble = left pixel, 0 = black .. 15 = white (60,000 raw bytes)
pub fn encode_png_to_direct_frame(png: &[u8], format: EInkImageFormat) -> Result<EncodedDirectFrame> {
    let img = image::load_from_memory(png).context("decode PNG for direct frame")?;
    let (w, h) = img.dimensions();
    if w as usize != PANEL_WIDTH || h as usize != PANEL_HEIGHT {
        return Err(anyhow!(
            "expected {}x{} PNG for NOTE4, got {}x{}",
            PANEL_WIDTH,
            PANEL_HEIGHT,
            w,
            h
        ));
    }

    let gray = img.to_luma8();
    // Convert sRGB luma to linear-light (gamma 2.2) for cleaner Floyd-Steinberg E-Ink dithering.
    let mut lum = vec![0.0f32; PANEL_WIDTH * PANEL_HEIGHT];
    for (i, p) in gray.pixels().enumerate() {
        let s = (p.0[0] as f32) / 255.0;
        lum[i] = s.powf(2.2);
    }

    let (bpp, raw_bytes) = match format {
        EInkImageFormat::Mono => {
            let mut out = vec![0u8; BYTES_1BPP];
            for y in 0..PANEL_HEIGHT {
                for x in 0..PANEL_WIDTH {
                    let idx = y * PANEL_WIDTH + x;
                    let old = lum[idx].clamp(0.0, 1.0);
                    let white = old >= 0.5;
                    let new_val = if white { 1.0 } else { 0.0 };
                    let err = old - new_val;
                    diffuse_error(&mut lum, x, y, err);
                    if white {
                        out[y * (PANEL_WIDTH / 8) + (x >> 3)] |= 1u8 << (7 - (x & 7));
                    }
                }
            }
            (1u8, out)
        }
        EInkImageFormat::Gray4 | EInkImageFormat::Gray16 => {
            let levels: f32 = match format {
                EInkImageFormat::Gray4 => 3.0,  // maps cleanly to {0, 5, 10, 15}
                _ => 15.0,                      // full 0..=15 16-gray
            };
            let mut out = vec![0u8; BYTES_4BPP];
            for y in 0..PANEL_HEIGHT {
                for x in 0..PANEL_WIDTH {
                    let idx = y * PANEL_WIDTH + x;
                    let old = lum[idx].clamp(0.0, 1.0);
                    let q = (old * levels).round().clamp(0.0, levels);
                    let new_val = q / levels;
                    let err = old - new_val;
                    diffuse_error(&mut lum, x, y, err);
                    let nibble: u8 = if format == EInkImageFormat::Gray4 {
                        ((q as u8) * 5).min(15)
                    } else {
                        (q as u8).min(15)
                    };
                    let byte_idx = y * (PANEL_WIDTH / 2) + (x >> 1);
                    if (x & 1) == 0 {
                        out[byte_idx] |= nibble << 4;
                    } else {
                        out[byte_idx] |= nibble & 0x0F;
                    }
                }
            }
            (4u8, out)
        }
    };

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw_bytes)?;
    let compressed = encoder.finish()?;

    // Use zlib unless raw is somehow smaller
    let (compression, payload) = if compressed.len() < raw_bytes.len() {
        (1u8, compressed)
    } else {
        (0u8, raw_bytes)
    };
    let crc32 = crc32fast::hash(&payload);

    Ok(EncodedDirectFrame {
        width: PANEL_WIDTH as u16,
        height: PANEL_HEIGHT as u16,
        bpp,
        compression,
        payload,
        crc32,
    })
}

#[inline]
fn diffuse_error(lum: &mut [f32], x: usize, y: usize, err: f32) {
    if x + 1 < PANEL_WIDTH {
        lum[y * PANEL_WIDTH + (x + 1)] += err * (7.0 / 16.0);
    }
    if y + 1 < PANEL_HEIGHT {
        if x > 0 {
            lum[(y + 1) * PANEL_WIDTH + (x - 1)] += err * (3.0 / 16.0);
        }
        lum[(y + 1) * PANEL_WIDTH + x] += err * (5.0 / 16.0);
        if x + 1 < PANEL_WIDTH {
            lum[(y + 1) * PANEL_WIDTH + (x + 1)] += err * (1.0 / 16.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    #[test]
    fn packet_roundtrip_and_fragmentation() {
        let payload = build_hello_payload(1_795_900_000, "NOTE4 Direct");
        let wire = encode_packet(MsgType::Hello, 7, &payload);
        let mut parser = StreamParser::default();

        // Feed leading noise + split packet across arbitrary byte boundaries
        let mut stream = vec![0x00, 0xFF, 0x4E, 0x99];
        stream.extend_from_slice(&wire);

        let mut received = Vec::new();
        for chunk in stream.chunks(5) {
            received.extend(parser.feed(chunk));
        }
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].msg_type, MsgType::Hello);
        assert_eq!(received[0].seq, 7);
        assert_eq!(received[0].payload, payload);
    }

    #[test]
    fn corrupted_crc_is_rejected() {
        let mut wire = encode_packet(MsgType::StatusReq, 1, &[1, 2, 3]);
        let last = wire.len() - 1;
        wire[last] ^= 0xFF;
        let mut parser = StreamParser::default();
        assert!(parser.feed(&wire).is_empty());
    }

    #[test]
    fn encode_png_1bpp_and_4bpp_match_ssd2683_layout() {
        // Build a synthetic 400x300 PNG: top half black, bottom half white
        let mut img = image::GrayImage::new(PANEL_WIDTH as u32, PANEL_HEIGHT as u32);
        for y in 0..PANEL_HEIGHT as u32 {
            let v = if y < 150 { 0u8 } else { 255u8 };
            for x in 0..PANEL_WIDTH as u32 {
                img.put_pixel(x, y, image::Luma([v]));
            }
        }
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let f1 = encode_png_to_direct_frame(&png, EInkImageFormat::Mono).unwrap();
        assert_eq!(f1.bpp, 1);
        assert_eq!(f1.compression, 1);
        let mut dec1 = Vec::new();
        ZlibDecoder::new(&f1.payload[..])
            .read_to_end(&mut dec1)
            .unwrap();
        assert_eq!(dec1.len(), BYTES_1BPP);
        assert_eq!(dec1[0], 0x00); // top row black
        assert_eq!(dec1[BYTES_1BPP - 1], 0xFF); // bottom row white

        let f4 = encode_png_to_direct_frame(&png, EInkImageFormat::Gray16).unwrap();
        assert_eq!(f4.bpp, 4);
        assert_eq!(f4.compression, 1);
        let mut dec4 = Vec::new();
        ZlibDecoder::new(&f4.payload[..])
            .read_to_end(&mut dec4)
            .unwrap();
        assert_eq!(dec4.len(), BYTES_4BPP);
        assert_eq!(dec4[0], 0x00); // black = 0
        assert_eq!(dec4[BYTES_4BPP - 1], 0xFF); // white = 15 in both nibbles
    }
}
