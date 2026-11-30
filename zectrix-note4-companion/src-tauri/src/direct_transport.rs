use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Manager, Peripheral};
use chrono::Utc;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot, Mutex};
use zectrix_sdk::{Key, KeyAction};

use crate::direct_protocol::{
    build_frame_begin_payload, build_frame_chunk_payload, build_frame_commit_payload,
    build_hello_payload, build_pair_auth_payload, build_switch_ota_payload,
    encode_packet, encode_png_to_direct_frame, parse_frame_ack, parse_hello_ack,
    parse_status_ack, FrameAck, FrameAckStatus, HelloAck, MsgType, Packet, StatusAck,
    StreamParser, BLE_NAME_PREFIX, BLE_RX_CHAR_UUID, BLE_SERVICE_UUID, BLE_TX_CHAR_UUID,
};
use crate::models::EInkImageFormat;

const ESP32_S3_VID: u16 = 0x303A;
const BLE_CHUNK_BYTES: usize = 460;
const USB_CHUNK_BYTES: usize = 2048;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectDiscoveredDevice {
    pub id: String,
    pub name: String,
    pub transport: String, // "ble" | "usb"
    pub address: String,
    pub rssi: Option<i16>,
}

#[derive(Clone, Debug)]
pub enum DirectEvent {
    KeyPressed { key: Key, action: KeyAction },
    Disconnected(String),
}

enum PendingWaiter {
    Hello(oneshot::Sender<Result<HelloAck>>),
    Pair(oneshot::Sender<bool>),
    Status(oneshot::Sender<Result<StatusAck>>),
    Frame {
        frame_id: u16,
        tx: oneshot::Sender<Result<FrameAck>>,
    },
    OtaSwitch(oneshot::Sender<Result<u8>>),
}

enum RawWriter {
    Ble {
        peripheral: Peripheral,
        rx_char: Characteristic,
    },
    Usb {
        tx: mpsc::UnboundedSender<Vec<u8>>,
        stop: Arc<AtomicBool>,
    },
}

pub struct DirectClient {
    transport: String,
    name: String,
    address: String,
    writer: Arc<Mutex<RawWriter>>,
    waiter: Arc<Mutex<Option<PendingWaiter>>>,
    seq: AtomicU8,
    frame_id: AtomicU16,
    reader_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl DirectClient {
    pub fn transport_label(&self) -> &str {
        &self.transport
    }

    pub fn display_name(&self) -> &str {
        &self.name
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    fn next_seq(&self) -> u8 {
        self.seq.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    fn next_frame_id(&self) -> u16 {
        self.frame_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    async fn write_bytes(&self, bytes: &[u8], reliable: bool) -> Result<()> {
        let guard = self.writer.lock().await;
        match &*guard {
            RawWriter::Ble { peripheral, rx_char } => {
                let write_type = if reliable {
                    WriteType::WithResponse
                } else {
                    WriteType::WithoutResponse
                };
                // Fragment wire packet to <= 480 bytes per GATT write (fits MTU 517)
                for chunk in bytes.chunks(480) {
                    peripheral
                        .write(rx_char, chunk, write_type)
                        .await
                        .context("BLE GATT write failed")?;
                    if !reliable {
                        tokio::time::sleep(Duration::from_millis(8)).await;
                    }
                }
                Ok(())
            }
            RawWriter::Usb { tx, .. } => {
                tx.send(bytes.to_vec())
                    .map_err(|_| anyhow!("USB serial writer closed"))?;
                Ok(())
            }
        }
    }

    pub async fn hello(&self, client_name: &str) -> Result<HelloAck> {
        let (tx, rx) = oneshot::channel();
        *self.waiter.lock().await = Some(PendingWaiter::Hello(tx));
        let payload = build_hello_payload(Utc::now().timestamp().max(0) as u64, client_name);
        let wire = encode_packet(MsgType::Hello, self.next_seq(), &payload);
        self.write_bytes(&wire, true).await?;
        tokio::time::timeout(Duration::from_secs(4), rx)
            .await
            .map_err(|_| anyhow!("设备握手超时，请确认已刷入 note4-link 固件"))?
            .map_err(|_| anyhow!("握手通道关闭"))?
    }

    pub async fn pair_auth(&self, pin: &str) -> Result<bool> {
        let (tx, rx) = oneshot::channel();
        *self.waiter.lock().await = Some(PendingWaiter::Pair(tx));
        let payload = build_pair_auth_payload(pin);
        let wire = encode_packet(MsgType::PairAuth, self.next_seq(), &payload);
        self.write_bytes(&wire, true).await?;
        tokio::time::timeout(Duration::from_secs(4), rx)
            .await
            .map_err(|_| anyhow!("配对码验证超时"))?
            .map_err(|_| anyhow!("配对通道关闭"))
    }

    pub async fn query_status(&self) -> Result<StatusAck> {
        let (tx, rx) = oneshot::channel();
        *self.waiter.lock().await = Some(PendingWaiter::Status(tx));
        let wire = encode_packet(MsgType::StatusReq, self.next_seq(), &[]);
        self.write_bytes(&wire, true).await?;
        tokio::time::timeout(Duration::from_secs(4), rx)
            .await
            .map_err(|_| anyhow!("状态查询超时"))?
            .map_err(|_| anyhow!("状态通道关闭"))?
    }

    pub async fn push_frame(&self, png: &[u8], format: EInkImageFormat) -> Result<()> {
        let png_owned = png.to_vec();
        let encoded = tokio::task::spawn_blocking(move || {
            encode_png_to_direct_frame(&png_owned, format)
        })
        .await??;

        let fid = self.next_frame_id();
        let begin = encode_packet(
            MsgType::FrameBegin,
            self.next_seq(),
            &build_frame_begin_payload(fid, &encoded),
        );
        self.write_bytes(&begin, true).await?;

        let chunk_size = if self.transport == "ble" {
            BLE_CHUNK_BYTES
        } else {
            USB_CHUNK_BYTES
        };

        let mut offset = 0usize;
        for chunk in encoded.payload.chunks(chunk_size) {
            let pkt = encode_packet(
                MsgType::FrameChunk,
                self.next_seq(),
                &build_frame_chunk_payload(fid, offset as u32, chunk),
            );
            self.write_bytes(&pkt, false).await?;
            offset += chunk.len();
        }

        let (tx, rx) = oneshot::channel();
        *self.waiter.lock().await = Some(PendingWaiter::Frame { frame_id: fid, tx });
        let commit = encode_packet(
            MsgType::FrameCommit,
            self.next_seq(),
            &build_frame_commit_payload(fid),
        );
        self.write_bytes(&commit, true).await?;

        let ack = tokio::time::timeout(Duration::from_secs(12), rx)
            .await
            .map_err(|_| anyhow!("等待墨水屏刷新回执超时"))?
            .map_err(|_| anyhow!("回执通道关闭"))??;

        match ack.status {
            FrameAckStatus::OkDisplayed => Ok(()),
            FrameAckStatus::AuthRequired => bail!("蓝牙未通过 6 位配对码验证，请先输入屏幕上的配对码"),
            FrameAckStatus::Busy => bail!("设备正在刷新中，请稍候"),
            FrameAckStatus::CrcErr => bail!("图像传输校验失败（CRC 不一致）"),
            FrameAckStatus::NeedRetransmit => bail!("图像分片不完整（已收到 {}B）", ack.next_offset),
            other => bail!("设备拒绝刷图：{:?}", other),
        }
    }

    pub async fn play_chime(&self, chime_code: u8, volume: u8) -> Result<()> {
        let wire = encode_packet(
            MsgType::PlayChime,
            self.next_seq(),
            &[chime_code, volume.min(100)],
        );
        self.write_bytes(&wire, false).await
    }

    pub async fn send_sleep_cover(&self) -> Result<()> {
        let wire = encode_packet(MsgType::SleepCover, self.next_seq(), &[1]);
        self.write_bytes(&wire, false).await
    }

    pub async fn switch_ota_slot(&self) -> Result<u8> {
        let (tx, rx) = oneshot::channel();
        *self.waiter.lock().await = Some(PendingWaiter::OtaSwitch(tx));
        let wire = encode_packet(
            MsgType::SwitchOtaSlot,
            self.next_seq(),
            &build_switch_ota_payload(),
        );
        self.write_bytes(&wire, true).await?;
        tokio::time::timeout(Duration::from_secs(5), rx)
            .await
            .map_err(|_| anyhow!("切换双系统指令超时"))?
            .map_err(|_| anyhow!("通道关闭"))?
    }

    pub async fn close(&self) {
        if let Some(handle) = self.reader_task.lock().await.take() {
            handle.abort();
        }
        let guard = self.writer.lock().await;
        match &*guard {
            RawWriter::Ble { peripheral, .. } => {
                let _ = peripheral.disconnect().await;
            }
            RawWriter::Usb { stop, .. } => {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }
}

fn dispatch_incoming_packet(
    pkt: Packet,
    waiter: &Arc<Mutex<Option<PendingWaiter>>>,
    event_tx: &mpsc::UnboundedSender<DirectEvent>,
) {
    match pkt.msg_type {
        MsgType::KeyEvent => {
            if pkt.payload.len() >= 2 {
                let key = match pkt.payload[0] {
                    1 => Some(Key::Up),
                    2 => Some(Key::Down),
                    3 => Some(Key::Confirm),
                    _ => None,
                };
                let action = match pkt.payload[1] {
                    2 => KeyAction::Long,
                    _ => KeyAction::Short,
                };
                if let Some(k) = key {
                    let _ = event_tx.send(DirectEvent::KeyPressed { key: k, action });
                }
            }
        }
        MsgType::HelloAck => {
            if let Ok(mut guard) = waiter.try_lock() {
                if matches!(&*guard, Some(PendingWaiter::Hello(_))) {
                    if let Some(PendingWaiter::Hello(tx)) = guard.take() {
                        let _ = tx.send(parse_hello_ack(&pkt.payload));
                    }
                }
            }
        }
        MsgType::PairResult => {
            if let Ok(mut guard) = waiter.try_lock() {
                if matches!(&*guard, Some(PendingWaiter::Pair(_))) {
                    if let Some(PendingWaiter::Pair(tx)) = guard.take() {
                        let ok = pkt.payload.first().copied().unwrap_or(0) != 0;
                        let _ = tx.send(ok);
                    }
                }
            }
        }
        MsgType::StatusAck => {
            if let Ok(mut guard) = waiter.try_lock() {
                if matches!(&*guard, Some(PendingWaiter::Status(_))) {
                    if let Some(PendingWaiter::Status(tx)) = guard.take() {
                        let _ = tx.send(parse_status_ack(&pkt.payload));
                    }
                }
            }
        }
        MsgType::FrameAck => {
            if let Ok(mut guard) = waiter.try_lock() {
                if let Ok(ack) = parse_frame_ack(&pkt.payload) {
                    let matches_fid = matches!(
                        &*guard,
                        Some(PendingWaiter::Frame { frame_id, .. }) if *frame_id == ack.frame_id
                    );
                    if matches_fid {
                        if let Some(PendingWaiter::Frame { tx, .. }) = guard.take() {
                            let _ = tx.send(Ok(ack));
                        }
                    }
                }
            }
        }
        MsgType::OtaSwitchAck => {
            if let Ok(mut guard) = waiter.try_lock() {
                if matches!(&*guard, Some(PendingWaiter::OtaSwitch(_))) {
                    if let Some(PendingWaiter::OtaSwitch(tx)) = guard.take() {
                        let ok = pkt.payload.first().copied().unwrap_or(0) != 0;
                        let slot = pkt.payload.get(1).copied().unwrap_or(0xFF);
                        let _ = tx.send(if ok {
                            Ok(slot)
                        } else {
                            Err(anyhow!("设备端未找到另一个可启动的 OTA 系统分区"))
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

/// Scans nearby BLE 5.0 NOTE4-Link peripherals via macOS CoreBluetooth.
pub async fn scan_ble_devices(duration_ms: u64) -> Result<Vec<DirectDiscoveredDevice>> {
    let manager = Manager::new()
        .await
        .context("初始化 macOS 蓝牙管理器失败，请确认已授予蓝牙权限")?;
    let adapters = manager.adapters().await?;
    let adapter = adapters
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("未检测到可用的蓝牙适配器"))?;

    adapter
        .start_scan(ScanFilter {
            services: vec![],
        })
        .await
        .context("启动 BLE 扫描失败")?;
    tokio::time::sleep(Duration::from_millis(duration_ms.clamp(1200, 8000))).await;
    let _ = adapter.stop_scan().await;

    let peripherals = adapter.peripherals().await?;
    let mut found = Vec::new();
    for p in peripherals {
        let Ok(Some(props)) = p.properties().await else {
            continue;
        };
        let name = props.local_name.unwrap_or_default();
        let has_service = props.services.contains(&BLE_SERVICE_UUID);
        if has_service || name.starts_with(BLE_NAME_PREFIX) {
            let id = p.id().to_string();
            found.push(DirectDiscoveredDevice {
                id: id.clone(),
                name: if name.is_empty() {
                    "NOTE4-Link".into()
                } else {
                    name
                },
                transport: "ble".into(),
                address: id,
                rssi: props.rssi,
            });
        }
    }
    found.sort_by(|a, b| b.rssi.cmp(&a.rssi));
    Ok(found)
}

/// Lists connected macOS USB-C serial ports that match ESP32-S3 / NOTE4.
pub fn list_usb_direct_devices() -> Vec<DirectDiscoveredDevice> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in ports {
        // On macOS prefer /dev/cu.* (callout) over /dev/tty.*
        if p.port_name.starts_with("/dev/tty.") {
            continue;
        }
        let mut is_esp = false;
        let mut label = p.port_name.clone();
        if let serialport::SerialPortType::UsbPort(info) = &p.port_type {
            if info.vid == ESP32_S3_VID {
                is_esp = true;
                label = format!(
                    "NOTE4 USB-C ({})",
                    info.product.as_deref().unwrap_or("ESP32-S3")
                );
            }
        }
        if is_esp || p.port_name.contains("usbmodem") {
            out.push(DirectDiscoveredDevice {
                id: p.port_name.clone(),
                name: label,
                transport: "usb".into(),
                address: p.port_name,
                rssi: None,
            });
        }
    }
    out
}

pub async fn connect_ble(
    target_id: Option<&str>,
    pin: Option<&str>,
    client_name: &str,
    event_tx: mpsc::UnboundedSender<DirectEvent>,
) -> Result<(Arc<DirectClient>, HelloAck)> {
    let manager = Manager::new()
        .await
        .context("初始化 macOS 蓝牙管理器失败")?;
    let adapter = manager
        .adapters()
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("未找到可用蓝牙适配器"))?;

    adapter.start_scan(ScanFilter::default()).await?;
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let _ = adapter.stop_scan().await;

    let peripherals = adapter.peripherals().await?;
    let mut chosen: Option<(Peripheral, String)> = None;
    for p in peripherals {
        let Ok(Some(props)) = p.properties().await else {
            continue;
        };
        let name = props.local_name.unwrap_or_default();
        let pid = p.id().to_string();
        let is_note4 = props.services.contains(&BLE_SERVICE_UUID) || name.starts_with(BLE_NAME_PREFIX);
        if !is_note4 {
            continue;
        }
        if let Some(want) = target_id.filter(|s| !s.trim().is_empty()) {
            if pid == want || name == want {
                chosen = Some((p, if name.is_empty() { pid } else { name }));
                break;
            }
        } else {
            chosen = Some((p, if name.is_empty() { pid } else { name }));
            break;
        }
    }

    let (peripheral, dev_name) =
        chosen.ok_or_else(|| anyhow!("未扫描到 NOTE4-Link 蓝牙设备，请确认已刷入自研固件并开机"))?;

    if !peripheral.is_connected().await.unwrap_or(false) {
        peripheral
            .connect()
            .await
            .context("连接 NOTE4-Link 蓝牙失败")?;
    }
    peripheral
        .discover_services()
        .await
        .context("发现 BLE GATT 服务失败")?;

    let chars = peripheral.characteristics();
    let rx_char = chars
        .iter()
        .find(|c| c.uuid == BLE_RX_CHAR_UUID)
        .cloned()
        .ok_or_else(|| anyhow!("目标蓝牙设备缺少 NOTE4-Link RX 特征值"))?;
    let tx_char = chars
        .iter()
        .find(|c| c.uuid == BLE_TX_CHAR_UUID)
        .cloned()
        .ok_or_else(|| anyhow!("目标蓝牙设备缺少 NOTE4-Link TX Notify 特征值"))?;

    peripheral
        .subscribe(&tx_char)
        .await
        .context("订阅 BLE Notify 失败")?;

    let mut notif_stream = peripheral.notifications().await?;
    let waiter: Arc<Mutex<Option<PendingWaiter>>> = Arc::new(Mutex::new(None));
    let waiter_clone = waiter.clone();
    let ev_clone = event_tx.clone();
    let addr = peripheral.id().to_string();

    let reader_task = tokio::spawn(async move {
        let mut parser = StreamParser::default();
        while let Some(item) = notif_stream.next().await {
            if item.uuid == BLE_TX_CHAR_UUID {
                for pkt in parser.feed(&item.value) {
                    dispatch_incoming_packet(pkt, &waiter_clone, &ev_clone);
                }
            }
        }
        let _ = ev_clone.send(DirectEvent::Disconnected("蓝牙连接已断开".into()));
    });

    let client = Arc::new(DirectClient {
        transport: "ble".into(),
        name: dev_name,
        address: addr,
        writer: Arc::new(Mutex::new(RawWriter::Ble { peripheral, rx_char })),
        waiter,
        seq: AtomicU8::new(0),
        frame_id: AtomicU16::new(0),
        reader_task: Mutex::new(Some(reader_task)),
    });

    let mut hello = client.hello(client_name).await?;
    if !hello.paired {
        let Some(p) = pin.map(str::trim).filter(|s| !s.is_empty()) else {
            client.close().await;
            bail!("设备需要 6 位配对码（请查看 NOTE4 屏幕上的数字并在连接栏填写）");
        };
        if !client.pair_auth(p).await? {
            client.close().await;
            bail!("6 位配对码不正确，请核对 NOTE4 屏幕显示的配对码");
        }
        hello.paired = true;
    }

    Ok((client, hello))
}

pub async fn connect_usb(
    port_path: Option<&str>,
    client_name: &str,
    event_tx: mpsc::UnboundedSender<DirectEvent>,
) -> Result<(Arc<DirectClient>, HelloAck)> {
    let chosen_port = if let Some(p) = port_path.map(str::trim).filter(|s| !s.is_empty()) {
        p.to_string()
    } else {
        list_usb_direct_devices()
            .into_iter()
            .next()
            .map(|d| d.address)
            .ok_or_else(|| anyhow!("未检测到通过 USB-C 连接的 NOTE4（ESP32-S3）设备"))?
    };

    let mut read_port = serialport::new(&chosen_port, 921_600)
        .timeout(Duration::from_millis(80))
        .open()
        .with_context(|| format!("打开 USB-C 串口 {chosen_port} 失败"))?;
    let mut write_port = read_port
        .try_clone()
        .context("复制 USB-C 串口写入句柄失败")?;

    let (write_tx, mut write_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_w = stop.clone();
    let stop_r = stop.clone();

    // Dedicated blocking writer thread
    std::thread::spawn(move || {
        while !stop_w.load(Ordering::Relaxed) {
            match write_rx.blocking_recv() {
                Some(bytes) => {
                    if write_port.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = write_port.flush();
                }
                None => break,
            }
        }
    });

    let waiter: Arc<Mutex<Option<PendingWaiter>>> = Arc::new(Mutex::new(None));
    let waiter_clone = waiter.clone();
    let ev_clone = event_tx.clone();
    let reader_task = tokio::task::spawn_blocking(move || {
        let mut parser = StreamParser::default();
        let mut buf = [0u8; 512];
        while !stop_r.load(Ordering::Relaxed) {
            match read_port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    for pkt in parser.feed(&buf[..n]) {
                        dispatch_incoming_packet(pkt, &waiter_clone, &ev_clone);
                    }
                }
                Ok(_) => {}
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    let _ = ev_clone.send(DirectEvent::Disconnected(format!(
                        "USB-C 连接断开：{e}"
                    )));
                    break;
                }
            }
        }
    });

    let client = Arc::new(DirectClient {
        transport: "usb".into(),
        name: format!("NOTE4 USB-C"),
        address: chosen_port,
        writer: Arc::new(Mutex::new(RawWriter::Usb {
            tx: write_tx,
            stop,
        })),
        waiter,
        seq: AtomicU8::new(0),
        frame_id: AtomicU16::new(0),
        reader_task: Mutex::new(Some(reader_task)),
    });

    match client.hello(client_name).await {
        Ok(hello) => Ok((client, hello)),
        Err(err) => {
            client.close().await;
            Err(err)
        }
    }
}
