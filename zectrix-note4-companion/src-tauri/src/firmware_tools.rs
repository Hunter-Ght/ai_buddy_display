use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::partition_table::{
    analyze_flash_image, build_otadata_for_slot, PartitionAnalysis,
};

const ESP32_S3_VID: u16 = 0x303A;
const FULL_FLASH_16MB: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UsbPortInfo {
    pub port: String,
    pub label: String,
    pub is_esp32s3: bool,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChipProbeResult {
    pub port: String,
    pub chip: String,
    pub mac: Option<String>,
    pub flash_size: Option<String>,
    pub raw_output: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupRecord {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at: i64,
    pub mac: Option<String>,
    pub analysis: Option<PartitionAnalysis>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FirmwareToolboxStatus {
    pub esptool_found: bool,
    pub esptool_cmd: Option<String>,
    pub esptool_version: Option<String>,
    pub bundled_app_bin: Option<String>,
    pub bundled_app_size: Option<u64>,
    pub bundled_merged_bin: Option<String>,
    pub bundled_merged_size: Option<u64>,
    pub usb_ports: Vec<UsbPortInfo>,
    pub backup_dir: String,
    pub backups: Vec<BackupRecord>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FirmwareProgressEvent {
    pub stage: String,
    pub percent: Option<u8>,
    pub line: String,
}

pub fn default_backup_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("NOTE4-Backups")
}

/// Locates a usable `esptool` invocation (standalone binary or `python3 -m esptool`).
pub fn resolve_esptool() -> Option<(String, Vec<String>, String)> {
    let candidates: Vec<(String, Vec<String>)> = vec![
        ("esptool".into(), vec![]),
        ("esptool.py".into(), vec![]),
        ("/opt/homebrew/bin/esptool".into(), vec![]),
        ("/opt/homebrew/bin/esptool.py".into(), vec![]),
        ("/usr/local/bin/esptool".into(), vec![]),
        ("/opt/miniconda3/bin/esptool".into(), vec![]),
        ("/opt/miniconda3/bin/esptool.py".into(), vec![]),
        ("/opt/miniconda3/bin/python3".into(), vec!["-m".into(), "esptool".into()]),
        ("/opt/homebrew/bin/python3".into(), vec!["-m".into(), "esptool".into()]),
        ("python3".into(), vec!["-m".into(), "esptool".into()]),
    ];

    for (prog, prefix) in candidates {
        let mut cmd = Command::new(&prog);
        cmd.args(&prefix).arg("version");
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let ver = text.lines().next().unwrap_or("esptool").to_string();
                return Some((prog, prefix, ver));
            }
        }
    }
    None
}

pub fn list_usb_serial_ports() -> Vec<UsbPortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in ports {
        if p.port_name.starts_with("/dev/tty.") {
            continue;
        }
        let (is_esp, vid, pid, label) = match &p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let esp = u.vid == ESP32_S3_VID;
                let prod = u.product.as_deref().unwrap_or("USB Serial");
                let lbl = if esp {
                    format!("ZECTRIX NOTE4 / ESP32-S3 ({prod})")
                } else {
                    format!("{prod} ({})", p.port_name)
                };
                (esp, Some(u.vid), Some(u.pid), lbl)
            }
            _ => (false, None, None, p.port_name.clone()),
        };
        if is_esp || p.port_name.contains("usbmodem") || p.port_name.contains("usbserial") {
            out.push(UsbPortInfo {
                port: p.port_name,
                label,
                is_esp32s3: is_esp,
                vid,
                pid,
            });
        }
    }
    out.sort_by_key(|p| (!p.is_esp32s3, p.port.clone()));
    out
}

pub fn find_bundled_firmware(resource_dir: Option<&Path>) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut search_dirs = Vec::new();
    if let Some(dir) = resource_dir {
        search_dirs.push(dir.join("assets/firmware"));
        search_dirs.push(dir.join("firmware"));
    }
    search_dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/firmware"));

    let mut app_bin = None;
    let mut merged_bin = None;
    for d in search_dirs {
        if app_bin.is_none() {
            let p = d.join("note4-link-app.bin");
            if p.is_file() {
                app_bin = Some(p);
            }
        }
        if merged_bin.is_none() {
            let p = d.join("note4-link-merged-0x0.bin");
            if p.is_file() {
                merged_bin = Some(p);
            }
        }
    }
    (app_bin, merged_bin)
}

pub fn list_backups() -> Vec<BackupRecord> {
    let dir = default_backup_dir();
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("bin") {
            continue;
        }
        let meta_path = path.with_extension("meta.json");
        if let Ok(raw) = fs::read_to_string(&meta_path) {
            if let Ok(mut rec) = serde_json::from_str::<BackupRecord>(&raw) {
                rec.path = path.to_string_lossy().to_string();
                items.push(rec);
                continue;
            }
        }
        // Fallback for manually created .bin backups in ~/Documents/NOTE4-Backups
        if let Ok(md) = fs::metadata(&path) {
            let analysis = fs::read(&path)
                .ok()
                .and_then(|bytes| analyze_flash_image(&bytes).ok());
            items.push(BackupRecord {
                filename: path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                path: path.to_string_lossy().to_string(),
                size_bytes: md.len(),
                sha256: String::new(),
                created_at: md
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
                mac: None,
                analysis,
            });
        }
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    items
}

pub fn inspect_toolbox_status(resource_dir: Option<&Path>) -> FirmwareToolboxStatus {
    let esptool = resolve_esptool();
    let (app_bin, merged_bin) = find_bundled_firmware(resource_dir);
    let app_size = app_bin
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len());
    let merged_size = merged_bin
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len());

    FirmwareToolboxStatus {
        esptool_found: esptool.is_some(),
        esptool_cmd: esptool.as_ref().map(|(p, a, _)| {
            if a.is_empty() {
                p.clone()
            } else {
                format!("{} {}", p, a.join(" "))
            }
        }),
        esptool_version: esptool.map(|(_, _, v)| v),
        bundled_app_bin: app_bin.map(|p| p.to_string_lossy().to_string()),
        bundled_app_size: app_size,
        bundled_merged_bin: merged_bin.map(|p| p.to_string_lossy().to_string()),
        bundled_merged_size: merged_size,
        usb_ports: list_usb_serial_ports(),
        backup_dir: default_backup_dir().to_string_lossy().to_string(),
        backups: list_backups(),
    }
}

fn sha256_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("读取文件失败: {}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("{:x}", hasher.finalize()))
}

fn extract_percent(line: &str) -> Option<u8> {
    // Matches esptool output like "(42 %)" or "(100 %)"
    let open = line.rfind('(')?;
    let rest = &line[open + 1..];
    let pct_pos = rest.find('%')?;
    rest[..pct_pos].trim().parse::<u8>().ok().map(|v| v.min(100))
}

fn run_esptool_streaming<F>(
    args: &[String],
    stage: &str,
    mut on_progress: F,
) -> Result<String>
where
    F: FnMut(FirmwareProgressEvent),
{
    let (prog, prefix, _) = resolve_esptool().ok_or_else(|| {
        anyhow!("未检测到 esptool。请在终端运行 `pip3 install esptool`（或 `brew install esptool`）后再试。")
    })?;

    let mut cmd = Command::new(&prog);
    cmd.args(&prefix)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .with_context(|| format!("启动 esptool ({prog}) 失败"))?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    let stderr_handle = std::thread::spawn(move || {
        let mut s = String::new();
        let mut r = BufReader::new(stderr);
        let mut line = String::new();
        while r.read_line(&mut line).unwrap_or(0) > 0 {
            s.push_str(&line);
            line.clear();
        }
        s
    });

    let mut full_out = String::new();
    let reader = BufReader::new(stdout);
    for line_res in reader.lines() {
        let Ok(line) = line_res else { break };
        let pct = extract_percent(&line);
        on_progress(FirmwareProgressEvent {
            stage: stage.into(),
            percent: pct,
            line: line.clone(),
        });
        full_out.push_str(&line);
        full_out.push('\n');
    }

    let status = child.wait()?;
    let err_text = stderr_handle.join().unwrap_or_default();
    if !err_text.is_empty() {
        full_out.push_str(&err_text);
    }
    if !status.success() {
        bail!(
            "esptool 执行失败（退出码 {:?}）：\n{}",
            status.code(),
            full_out
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    Ok(full_out)
}

/// Read-only hardware check: reads chip ID, MAC, and flash size without writing anything.
pub fn probe_esp32_chip(port: &str) -> Result<ChipProbeResult> {
    let args = vec![
        "--chip".into(),
        "esp32s3".into(),
        "-p".into(),
        port.to_string(),
        "flash_id".into(),
    ];
    let raw = run_esptool_streaming(&args, "probe", |_| {})?;
    let mut chip = "ESP32-S3".to_string();
    let mut mac = None;
    let mut flash_size = None;
    for line in raw.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("Chip is ") {
            chip = v.to_string();
        } else if let Some(v) = l.strip_prefix("MAC: ") {
            mac = Some(v.to_string());
        } else if let Some(v) = l.strip_prefix("Detected flash size: ") {
            flash_size = Some(v.to_string());
        }
    }
    Ok(ChipProbeResult {
        port: port.to_string(),
        chip,
        mac,
        flash_size,
        raw_output: raw,
    })
}

/// Performs a full 16MB factory flash backup, computes SHA-256, and analyzes Dual-OTA readiness.
pub fn backup_factory_flash<F>(port: &str, mut on_progress: F) -> Result<BackupRecord>
where
    F: FnMut(FirmwareProgressEvent),
{
    let dir = default_backup_dir();
    fs::create_dir_all(&dir)?;

    on_progress(FirmwareProgressEvent {
        stage: "backup".into(),
        percent: Some(0),
        line: format!("正在检测 {port} 上的 ESP32-S3 芯片信息..."),
    });
    let probe = probe_esp32_chip(port).ok();
    let mac_tag = probe
        .as_ref()
        .and_then(|p| p.mac.as_ref())
        .map(|m| m.replace(':', "").to_uppercase())
        .unwrap_or_else(|| "NOTE4".into());
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    let filename = format!("note4_factory_16mb_{mac_tag}_{ts}.bin");
    let dest = dir.join(&filename);

    let args = vec![
        "--chip".into(),
        "esp32s3".into(),
        "-p".into(),
        port.to_string(),
        "--baud".into(),
        "460800".into(),
        "read_flash".into(),
        "0x0".into(),
        "0x1000000".into(),
        dest.to_string_lossy().to_string(),
    ];
    run_esptool_streaming(&args, "backup", &mut on_progress)?;

    on_progress(FirmwareProgressEvent {
        stage: "backup".into(),
        percent: Some(98),
        line: "正在校验 SHA-256 并解析原厂分区表（检测双系统 OTA 兼容性）...".into(),
    });

    let bytes = fs::read(&dest)?;
    if bytes.len() as u64 != FULL_FLASH_16MB {
        bail!(
            "备份文件体积异常（期望 16 MB，实际 {} 字节），已中止",
            bytes.len()
        );
    }
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = format!("{:x}", hasher.finalize());
    let analysis = analyze_flash_image(&bytes).ok();

    let rec = BackupRecord {
        filename,
        path: dest.to_string_lossy().to_string(),
        size_bytes: bytes.len() as u64,
        sha256,
        created_at: Utc::now().timestamp(),
        mac: probe.and_then(|p| p.mac),
        analysis,
    };
    let meta_path = dest.with_extension("meta.json");
    fs::write(&meta_path, serde_json::to_string_pretty(&rec)?)?;

    on_progress(FirmwareProgressEvent {
        stage: "backup".into(),
        percent: Some(100),
        line: format!("✅ 16 MB 原厂固件备份完成：{}", dest.display()),
    });
    Ok(rec)
}

/// Safely flashes `note4-link-app.bin` into the INACTIVE secondary OTA slot,
/// leaving factory stock firmware (e.g. ota_0) and NVS Wi-Fi credentials 100% intact!
pub fn flash_dual_ota<F>(
    port: &str,
    backup_path: &Path,
    app_bin_path: &Path,
    mut on_progress: F,
) -> Result<String>
where
    F: FnMut(FirmwareProgressEvent),
{
    if !app_bin_path.is_file() {
        bail!("未找到自研固件文件：{}", app_bin_path.display());
    }
    let backup_bytes = fs::read(backup_path)
        .with_context(|| format!("读取原厂备份失败：{}", backup_path.display()))?;
    let analysis = analyze_flash_image(&backup_bytes)?;
    if !analysis.dual_ota_supported {
        bail!("该原厂备份不支持双 OTA 槽位，请改用「完整镜像刷写」模式");
    }
    let target_slot = analysis
        .target_dual_slot
        .ok_or_else(|| anyhow!("无法确定空闲副 OTA 分区"))?;
    let od_offset = analysis
        .otadata_offset
        .ok_or_else(|| anyhow!("分区表缺少 otadata"))?;

    let app_size = fs::metadata(app_bin_path)?.len();
    if app_size > target_slot.size as u64 {
        bail!(
            "自研固件体积（{} 字节）超过副槽 {} 容量（{} 字节）",
            app_size,
            target_slot.name,
            target_slot.size
        );
    }

    let ota_count = analysis
        .entries
        .iter()
        .filter(|e| e.ptype == 0x00 && (0x10..=0x1F).contains(&e.subtype))
        .count();
    let target_slot_index = (target_slot.subtype - 0x10) as usize;
    let otadata_bytes =
        build_otadata_for_slot(target_slot_index, ota_count, analysis.active_ota_seq)?;

    let tmp_od = std::env::temp_dir().join(format!(
        "note4_otadata_{}.bin",
        Utc::now().timestamp_millis()
    ));
    fs::write(&tmp_od, &otadata_bytes)?;

    on_progress(FirmwareProgressEvent {
        stage: "flash_dual".into(),
        percent: Some(5),
        line: format!(
            "双系统无损写入：保留 {} 原厂固件，将 note4-link 写入 {} (0x{:X}) 并更新 otadata (0x{:X})...",
            analysis.active_stock_slot.as_deref().unwrap_or("ota_0"),
            target_slot.name,
            target_slot.offset,
            od_offset
        ),
    });

    let args = vec![
        "--chip".into(),
        "esp32s3".into(),
        "-p".into(),
        port.to_string(),
        "--baud".into(),
        "460800".into(),
        "write_flash".into(),
        format!("0x{:x}", target_slot.offset),
        app_bin_path.to_string_lossy().to_string(),
        format!("0x{:x}", od_offset),
        tmp_od.to_string_lossy().to_string(),
    ];
    let res = run_esptool_streaming(&args, "flash_dual", &mut on_progress);
    let _ = fs::remove_file(&tmp_od);
    res?;

    Ok(format!(
        "双系统写入成功！已将 note4-link 写入 {}（原厂固件完整保留）。开机同时按住【上+下键】或在本 App 内可随时切回原厂系统。",
        target_slot.name
    ))
}

/// Full 0x0 flash (requires a verified 16MB factory backup on disk as a hard safety guard).
pub fn flash_full_firmware<F>(
    port: &str,
    merged_bin_path: &Path,
    verified_backup_path: &Path,
    mut on_progress: F,
) -> Result<String>
where
    F: FnMut(FirmwareProgressEvent),
{
    if !merged_bin_path.is_file() {
        bail!("未找到完整合并固件：{}", merged_bin_path.display());
    }
    let bmeta = fs::metadata(verified_backup_path)
        .with_context(|| "安全保护：必须先完成并选中一份有效的 16 MB 原厂固件备份后才能执行全片刷写")?;
    if bmeta.len() != FULL_FLASH_16MB {
        bail!("安全保护：所选备份文件不是完整的 16 MB Flash 备份，已拦截刷写");
    }

    let args = vec![
        "--chip".into(),
        "esp32s3".into(),
        "-p".into(),
        port.to_string(),
        "--baud".into(),
        "460800".into(),
        "write_flash".into(),
        "0x0".into(),
        merged_bin_path.to_string_lossy().to_string(),
    ];
    run_esptool_streaming(&args, "flash_full", &mut on_progress)?;
    Ok("完整镜像刷入完成！设备重启后将显示 NOTE4-Link 蓝牙名称与 6 位配对码。".into())
}

/// Restores a verified 16MB factory backup back to 0x0.
pub fn restore_factory_backup<F>(
    port: &str,
    backup_path: &Path,
    mut on_progress: F,
) -> Result<String>
where
    F: FnMut(FirmwareProgressEvent),
{
    let md = fs::metadata(backup_path)
        .with_context(|| format!("未找到原厂备份文件：{}", backup_path.display()))?;
    if md.len() != FULL_FLASH_16MB {
        bail!("备份文件体积不是 16 MB（实际 {} 字节），拒绝写入", md.len());
    }

    let meta_path = backup_path.with_extension("meta.json");
    if let Ok(raw) = fs::read_to_string(&meta_path) {
        if let Ok(rec) = serde_json::from_str::<BackupRecord>(&raw) {
            if !rec.sha256.is_empty() {
                on_progress(FirmwareProgressEvent {
                    stage: "restore".into(),
                    percent: Some(2),
                    line: "正在校验原厂备份 SHA-256 完整性...".into(),
                });
                let actual = sha256_file(backup_path)?;
                if actual != rec.sha256 {
                    bail!("原厂备份文件 SHA-256 校验不匹配，文件可能已损坏，已中止恢复");
                }
            }
        }
    }

    let args = vec![
        "--chip".into(),
        "esp32s3".into(),
        "-p".into(),
        port.to_string(),
        "--baud".into(),
        "460800".into(),
        "write_flash".into(),
        "0x0".into(),
        backup_path.to_string_lossy().to_string(),
    ];
    run_esptool_streaming(&args, "restore", &mut on_progress)?;
    Ok("16 MB 原厂固件已完整恢复！设备正在重启回原厂系统。".into())
}
