use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const PARTITION_TABLE_OFFSET: usize = 0x8000;
pub const PARTITION_ENTRY_SIZE: usize = 32;
pub const PARTITION_MAGIC: [u8; 2] = [0xAA, 0x50];
pub const PARTITION_MD5_MAGIC: [u8; 2] = [0xEB, 0xEB];
pub const OTA_SECTOR_SIZE: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionEntry {
    pub name: String,
    pub ptype: u8,
    pub subtype: u8,
    pub type_label: String,
    pub subtype_label: String,
    pub offset: u32,
    pub size: u32,
    pub flags: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionAnalysis {
    pub entries: Vec<PartitionEntry>,
    pub dual_ota_supported: bool,
    pub otadata_offset: Option<u32>,
    pub otadata_size: Option<u32>,
    pub active_stock_slot: Option<String>,
    pub active_ota_seq: u32,
    pub target_dual_slot: Option<PartitionEntry>,
    pub summary: String,
}

/// Exact ESP32-S3 ROM `esp_rom_crc32_le` implementation.
/// - `esp_rom_crc32_le(0, data)` equals standard IEEE CRC32.
/// - `esp_rom_crc32_le(0xFFFFFFFF, &ota_seq.to_le_bytes())` equals `bootloader_common_ota_select_crc`.
pub fn esp_rom_crc32_le(mut crc: u32, buf: &[u8]) -> u32 {
    crc = !crc;
    for &b in buf {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub fn ota_select_crc(ota_seq: u32) -> u32 {
    esp_rom_crc32_le(u32::MAX, &ota_seq.to_le_bytes())
}

fn format_type(ptype: u8) -> String {
    match ptype {
        0x00 => "app".into(),
        0x01 => "data".into(),
        other => format!("0x{other:02x}"),
    }
}

fn format_subtype(ptype: u8, subtype: u8) -> String {
    match (ptype, subtype) {
        (0x00, 0x00) => "factory".into(),
        (0x00, s) if (0x10..=0x1F).contains(&s) => format!("ota_{}", s - 0x10),
        (0x00, 0x20) => "test".into(),
        (0x01, 0x00) => "ota".into(),
        (0x01, 0x01) => "phy".into(),
        (0x01, 0x02) => "nvs".into(),
        (0x01, 0x03) => "coredump".into(),
        (0x01, 0x04) => "nvs_keys".into(),
        (0x01, 0x81) => "fat".into(),
        (0x01, 0x82) => "spiffs".into(),
        (0x01, 0x83) => "littlefs".into(),
        _ => format!("0x{subtype:02x}"),
    }
}

/// Parses an ESP32 binary partition table slice (starting at 0x8000, up to 3072 bytes).
pub fn parse_partition_table_bytes(table: &[u8]) -> Result<Vec<PartitionEntry>> {
    let mut entries = Vec::new();
    for chunk in table.chunks_exact(PARTITION_ENTRY_SIZE) {
        if chunk[0..2] == PARTITION_MD5_MAGIC || chunk.iter().all(|&b| b == 0xFF) {
            break;
        }
        if chunk[0..2] != PARTITION_MAGIC {
            if entries.is_empty() {
                bail!("未在 0x8000 检测到有效的 ESP32 分区表头（可能已加密或文件损坏）");
            }
            break;
        }
        let ptype = chunk[2];
        let subtype = chunk[3];
        let offset = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let size = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
        let name_raw = &chunk[12..28];
        let nul = name_raw.iter().position(|&b| b == 0).unwrap_or(name_raw.len());
        let name = String::from_utf8_lossy(&name_raw[..nul]).trim().to_string();
        let flags = u32::from_le_bytes([chunk[28], chunk[29], chunk[30], chunk[31]]);

        entries.push(PartitionEntry {
            name,
            ptype,
            subtype,
            type_label: format_type(ptype),
            subtype_label: format_subtype(ptype, subtype),
            offset,
            size,
            flags,
        });
    }
    if entries.is_empty() {
        bail!("未解析到任何有效分区条目");
    }
    Ok(entries)
}

/// Parses `otadata` (2x 4KB sectors) to find the currently active valid `ota_seq` (0 if virgin/erased).
pub fn read_active_ota_seq(otadata: &[u8]) -> u32 {
    let mut best_seq = 0u32;
    for sector_idx in 0..2 {
        let off = sector_idx * OTA_SECTOR_SIZE;
        if otadata.len() < off + 32 {
            continue;
        }
        let entry = &otadata[off..off + 32];
        let seq = u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]);
        let crc = u32::from_le_bytes([entry[28], entry[29], entry[30], entry[31]]);
        if seq != 0 && seq != u32::MAX && crc == ota_select_crc(seq) && seq > best_seq {
            best_seq = seq;
        }
    }
    best_seq
}

/// Analyzes a full 16MB (or partial >= 0x10000) Flash dump to report Dual-OTA compatibility
/// and pick the safe secondary OTA slot that leaves stock firmware untouched.
pub fn analyze_flash_image(flash: &[u8]) -> Result<PartitionAnalysis> {
    if flash.len() < PARTITION_TABLE_OFFSET + 0x1000 {
        bail!("固件备份体积过小（{} 字节），无法读取 0x8000 分区表", flash.len());
    }
    let table_slice = &flash[PARTITION_TABLE_OFFSET..PARTITION_TABLE_OFFSET + 0xC00];
    let entries = parse_partition_table_bytes(table_slice)?;

    let otadata_info = entries
        .iter()
        .find(|e| e.ptype == 0x01 && e.subtype == 0x00)
        .map(|e| (e.offset, e.size));
    let ota_apps: Vec<PartitionEntry> = entries
        .iter()
        .filter(|e| e.ptype == 0x00 && (0x10..=0x1F).contains(&e.subtype))
        .cloned()
        .collect();

    if let (Some((od_offset, od_size)), true) = (otadata_info, ota_apps.len() >= 2) {
        let active_seq = if (od_offset as usize + od_size as usize) <= flash.len() {
            read_active_ota_seq(&flash[od_offset as usize..od_offset as usize + od_size as usize])
        } else {
            0
        };
        let active_idx = if active_seq == 0 {
            0usize
        } else {
            ((active_seq - 1) as usize) % ota_apps.len()
        };
        let target_idx = (active_idx + 1) % ota_apps.len();
        let stock_slot = &ota_apps[active_idx];
        let target_slot = ota_apps[target_idx].clone();

        let summary = format!(
            "支持双系统无损刷入！原厂固件位于 {} (0x{:X})，可将 note4-link 写入空闲副槽 {} (0x{:X}, {:.1} MB)，原厂系统与 Wi-Fi 配网完整保留。",
            stock_slot.name,
            stock_slot.offset,
            target_slot.name,
            target_slot.offset,
            target_slot.size as f64 / (1024.0 * 1024.0)
        );
        Ok(PartitionAnalysis {
            entries,
            dual_ota_supported: true,
            otadata_offset: Some(od_offset),
            otadata_size: Some(od_size),
            active_stock_slot: Some(stock_slot.name.clone()),
            active_ota_seq: active_seq,
            target_dual_slot: Some(target_slot),
            summary,
        })
    } else {
        let summary = "当前备份为单应用分区布局（无双 OTA 槽位），刷入自研固件将采用完整镜像模式；随时可用此 16MB 备份一键完整还原原厂系统。".into();
        Ok(PartitionAnalysis {
            entries,
            dual_ota_supported: false,
            otadata_offset: otadata_info.map(|(o, _)| o),
            otadata_size: otadata_info.map(|(_, s)| s),
            active_stock_slot: None,
            active_ota_seq: 0,
            target_dual_slot: None,
            summary,
        })
    }
}

/// Builds a valid 8KB `otadata` image selecting `target_slot_index` (0 for ota_0, 1 for ota_1)
/// with a sequence counter strictly higher than `current_max_seq`.
pub fn build_otadata_for_slot(
    target_slot_index: usize,
    ota_count: usize,
    current_max_seq: u32,
) -> Result<Vec<u8>> {
    if ota_count < 2 || target_slot_index >= ota_count {
        bail!("invalid OTA slot target ({target_slot_index}/{ota_count})");
    }
    let mut next_seq = current_max_seq.saturating_add(1).max(1);
    while ((next_seq - 1) as usize) % ota_count != target_slot_index {
        next_seq = next_seq.saturating_add(1);
    }

    let mut image = vec![0xFFu8; OTA_SECTOR_SIZE * 2];
    let sector_offset = if (next_seq % 2) == 1 { 0 } else { OTA_SECTOR_SIZE };
    let entry = &mut image[sector_offset..sector_offset + 32];
    entry[0..4].copy_from_slice(&next_seq.to_le_bytes());
    entry[4..24].fill(0xFF); // seq_label
    entry[24..28].copy_from_slice(&u32::MAX.to_le_bytes()); // ESP_OTA_IMG_UNDEFINED
    let crc = ota_select_crc(next_seq);
    entry[28..32].copy_from_slice(&crc.to_le_bytes());
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(name: &str, ptype: u8, subtype: u8, offset: u32, size: u32) -> [u8; 32] {
        let mut e = [0u8; 32];
        e[0..2].copy_from_slice(&PARTITION_MAGIC);
        e[2] = ptype;
        e[3] = subtype;
        e[4..8].copy_from_slice(&offset.to_le_bytes());
        e[8..12].copy_from_slice(&size.to_le_bytes());
        let nb = name.as_bytes();
        let n = nb.len().min(15);
        e[12..12 + n].copy_from_slice(&nb[..n]);
        e
    }

    #[test]
    fn esp_rom_crc32_matches_ieee_standard() {
        assert_eq!(esp_rom_crc32_le(0, b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn analyzes_dual_ota_layout_and_picks_secondary_slot() {
        let mut flash = vec![0xFFu8; 0x20000];
        let entries = [
            make_entry("nvs", 0x01, 0x02, 0x9000, 0x6000),
            make_entry("otadata", 0x01, 0x00, 0xf000, 0x2000),
            make_entry("phy_init", 0x01, 0x01, 0x11000, 0x1000),
            make_entry("ota_0", 0x00, 0x10, 0x20000, 0x500000),
            make_entry("ota_1", 0x00, 0x11, 0x520000, 0x500000),
        ];
        for (i, e) in entries.iter().enumerate() {
            let off = PARTITION_TABLE_OFFSET + i * 32;
            flash[off..off + 32].copy_from_slice(e);
        }

        // Default virgin otadata => stock is on ota_0, so target dual slot must be ota_1
        let report = analyze_flash_image(&flash).unwrap();
        assert!(report.dual_ota_supported);
        assert_eq!(report.active_stock_slot.as_deref(), Some("ota_0"));
        assert_eq!(report.target_dual_slot.as_ref().unwrap().name, "ota_1");
        assert_eq!(report.target_dual_slot.as_ref().unwrap().offset, 0x520000);

        // Now build otadata selecting slot 1 (ota_1) and verify read_active_ota_seq detects it!
        let od = build_otadata_for_slot(1, 2, report.active_ota_seq).unwrap();
        assert_eq!(read_active_ota_seq(&od), 2);
        flash[0xf000..0x11000].copy_from_slice(&od);

        let report2 = analyze_flash_image(&flash).unwrap();
        assert_eq!(report2.active_stock_slot.as_deref(), Some("ota_1"));
        assert_eq!(report2.target_dual_slot.as_ref().unwrap().name, "ota_0");
    }
}
