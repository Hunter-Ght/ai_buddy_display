//! Bluetooth LE link to the LX04 speaker, as a TCP tunnel into our own sync server.
//!
//! The speaker advertises a GATT service (see `BleLink.java`); we connect as the central. Every
//! HTTP connection the speaker's sync client opens to its local proxy becomes a numbered stream:
//! the speaker sends OPEN, we open a TCP connection to `127.0.0.1:<sync port>` and shuttle bytes
//! both ways until either side sends CLOSE. The sync server itself doesn't know about Bluetooth
//! beyond the `transport=ble` the speaker reports.
//!
//! Frames: `[stream u8][kind u8][payload…]`, at most ATT MTU − 3 bytes. The speaker tells us its
//! MTU on stream 0 (kind MTU, payload u16 BE). We write with response so the speaker paces us.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch, Mutex};
use uuid::Uuid;

pub const SERVICE: Uuid = Uuid::from_u128(0x4c583034_0001_4a2e_8d1f_6c78626c6500);
pub const RX: Uuid = Uuid::from_u128(0x4c583034_0002_4a2e_8d1f_6c78626c6500);
pub const TX: Uuid = Uuid::from_u128(0x4c583034_0003_4a2e_8d1f_6c78626c6500);

pub const OPEN: u8 = 1;
pub const DATA: u8 = 2;
pub const CLOSE: u8 = 3;
pub const MTU: u8 = 4;

/// Default ATT MTU until the speaker reports the negotiated one.
const DEFAULT_MTU: usize = 23;

/// One side of the tunnel: frames from the speaker in, frames for the speaker out.
pub struct Tunnel {
    port: u16,
    out: mpsc::UnboundedSender<Vec<u8>>,
    streams: Arc<Mutex<HashMap<u8, mpsc::UnboundedSender<Vec<u8>>>>>,
    mtu: Arc<AtomicUsize>,
}

impl Tunnel {
    /// `out` receives frames to write to the speaker, in order.
    pub fn new(port: u16, out: mpsc::UnboundedSender<Vec<u8>>) -> Self {
        Self {
            port,
            out,
            streams: Arc::new(Mutex::new(HashMap::new())),
            mtu: Arc::new(AtomicUsize::new(DEFAULT_MTU)),
        }
    }

    pub fn mtu(&self) -> usize {
        self.mtu.load(Ordering::Relaxed)
    }

    /// Payload bytes one frame to the speaker may carry.
    fn payload_max(mtu: &AtomicUsize) -> usize {
        mtu.load(Ordering::Relaxed).saturating_sub(5).max(1)
    }

    pub async fn on_frame(&self, f: &[u8]) {
        if f.len() < 2 {
            return;
        }
        let (id, kind, payload) = (f[0], f[1], &f[2..]);
        match kind {
            MTU if id == 0 && payload.len() >= 2 => {
                let m = u16::from_be_bytes([payload[0], payload[1]]) as usize;
                self.mtu.store(m.clamp(DEFAULT_MTU, 517), Ordering::Relaxed);
            }
            OPEN => self.open(id).await,
            DATA => {
                let tx = self.streams.lock().await.get(&id).cloned();
                if let Some(tx) = tx {
                    let _ = tx.send(payload.to_vec());
                }
            }
            CLOSE => {
                // Dropping the sender ends the writer, which half-closes the TCP side.
                self.streams.lock().await.remove(&id);
            }
            _ => {}
        }
    }

    async fn open(&self, id: u8) {
        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
        // Registered before connecting, so bytes that arrive meanwhile are queued, not lost.
        self.streams.lock().await.insert(id, tx);
        let port = self.port;
        let out = self.out.clone();
        let streams = self.streams.clone();
        let mtu = self.mtu.clone();
        tokio::spawn(async move {
            let conn = tokio::time::timeout(
                Duration::from_secs(3),
                TcpStream::connect(("127.0.0.1", port)),
            )
            .await;
            let Ok(Ok(sock)) = conn else {
                streams.lock().await.remove(&id);
                let _ = out.send(vec![id, CLOSE]);
                return;
            };
            let _ = sock.set_nodelay(true);
            let (mut rd, mut wr) = sock.into_split();
            let writer = tokio::spawn(async move {
                while let Some(buf) = rx.recv().await {
                    if wr.write_all(&buf).await.is_err() {
                        break;
                    }
                }
                let _ = wr.shutdown().await;
            });
            let mut buf = vec![0u8; 520];
            loop {
                let max = Self::payload_max(&mtu).min(buf.len());
                match rd.read(&mut buf[..max]).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut f = Vec::with_capacity(n + 2);
                        f.push(id);
                        f.push(DATA);
                        f.extend_from_slice(&buf[..n]);
                        if out.send(f).is_err() {
                            break;
                        }
                    }
                }
            }
            let _ = out.send(vec![id, CLOSE]);
            // The speaker may still be sending (it closes its half on its own); give the writer
            // a moment, then forget the stream.
            let _ = tokio::time::timeout(Duration::from_secs(5), writer).await;
            streams.lock().await.remove(&id);
        });
    }

    /// Drops every stream (link lost).
    pub async fn reset(&self) {
        self.streams.lock().await.clear();
        self.mtu.store(DEFAULT_MTU, Ordering::Relaxed);
    }
}

/// What the Mac app shows about the Bluetooth link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BleStatus {
    Off,
    Searching,
    /// No speaker has connected over USB / Wi-Fi yet, so there is nothing to look for.
    NotPaired,
    /// Speakers are nearby, but none this Mac has paired with.
    OnlyStrangers,
    Connected(String),
    Unavailable(String),
}

impl BleStatus {
    pub fn label(&self) -> String {
        match self {
            BleStatus::Off => "未开启".into(),
            BleStatus::Searching => "正在寻找配对过的音箱…".into(),
            BleStatus::NotPaired => "还没配对音箱：先用 USB 或 Wi-Fi 连一次，就会自动配对".into(),
            BleStatus::OnlyStrangers => "附近只有没配对过的音箱（不会连别人的音箱）".into(),
            BleStatus::Connected(name) => format!("已连上 {name}"),
            BleStatus::Unavailable(why) => format!("不可用：{why}"),
        }
    }
}

/// Company id of the manufacturer data that carries a speaker's pairing tag.
pub const TAG_COMPANY_ID: u16 = 0xFFFF;

/// A speaker's pairing tag: FNV-1a 64 of `"lx04-ble:" + device_id`, big-endian. The speaker
/// advertises it (BleLink.pairingTag); this Mac learns the device id when the speaker connects
/// over USB / Wi-Fi, so it can tell its own speaker from a colleague's before connecting.
pub fn pairing_tag(device_id: &str) -> [u8; 8] {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in "lx04-ble:".bytes().chain(device_id.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h.to_be_bytes()
}

/// Runs the bridge while `enabled` is true: find a paired speaker, connect, tunnel, and start
/// over when the link drops. Turning `enabled` off disconnects. `paired` holds the pairing tags
/// of speakers that connected over USB / Wi-Fi; any other speaker is left alone.
pub async fn run(
    port: u16,
    mut enabled: watch::Receiver<bool>,
    paired: watch::Receiver<Vec<[u8; 8]>>,
    status: watch::Sender<BleStatus>,
) {
    loop {
        if !*enabled.borrow() {
            let _ = status.send(BleStatus::Off);
            if enabled.changed().await.is_err() {
                return;
            }
            continue;
        }
        if paired.borrow().is_empty() {
            let _ = status.send(BleStatus::NotPaired);
            let mut p = paired.clone();
            tokio::select! {
                _ = p.changed() => {}
                _ = wait_disabled(&mut enabled) => {}
            }
            continue;
        }
        let _ = status.send(BleStatus::Searching);
        let started = std::time::Instant::now();
        let result = tokio::select! {
            r = session(port, &paired, &status) => r,
            _ = wait_disabled(&mut enabled) => Ok(()),
        };
        if let Err(e) = result {
            tracing::debug!("BLE session ended: {e:#}");
            let msg = format!("{e}");
            if msg.contains("蓝牙") {
                let _ = status.send(BleStatus::Unavailable(msg));
            } else {
                let _ = status.send(BleStatus::Searching);
            }
        }
        // Don't spin: a short pause before scanning again (or when the radio is off). A link that
        // ended within seconds usually means the speaker has since been bound to another Mac and
        // turned us away: back off so that Mac can connect.
        let pause = if started.elapsed() < Duration::from_secs(20) { 30 } else { 3 };
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
            _ = wait_disabled(&mut enabled) => {}
        }
    }
}

async fn wait_disabled(enabled: &mut watch::Receiver<bool>) {
    loop {
        if !*enabled.borrow() {
            return;
        }
        if enabled.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// One connection: scan, connect, subscribe, then pump frames until the link drops.
async fn session(
    port: u16,
    paired: &watch::Receiver<Vec<[u8; 8]>>,
    status: &watch::Sender<BleStatus>,
) -> anyhow::Result<()> {
    use anyhow::{anyhow, Context};
    use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter, WriteType};
    use btleplug::platform::Manager;
    use futures::StreamExt;

    let manager = Manager::new().await.context("无法使用蓝牙（请在系统设置里允许本 App 使用蓝牙）")?;
    let adapter = manager
        .adapters()
        .await
        .context("无法使用蓝牙")?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("没有找到蓝牙"))?;

    adapter
        .start_scan(ScanFilter { services: vec![SERVICE] })
        .await
        .context("蓝牙扫描失败（蓝牙是否已打开？）")?;
    let peripheral = loop {
        let mut found = None;
        let mut strangers = false;
        let tags = paired.borrow().clone();
        if tags.is_empty() {
            return Ok(()); // unpaired meanwhile: back to waiting
        }
        for p in adapter.peripherals().await.unwrap_or_default() {
            if let Ok(Some(props)) = p.properties().await {
                if props.services.contains(&SERVICE) {
                    let ours = props
                        .manufacturer_data
                        .get(&TAG_COMPANY_ID)
                        .is_some_and(|d| tags.iter().any(|t| d.as_slice() == t));
                    if ours {
                        found = Some(p);
                        break;
                    }
                    strangers = true;
                }
            }
        }
        if let Some(p) = found {
            break p;
        }
        let _ = status.send(if strangers { BleStatus::OnlyStrangers } else { BleStatus::Searching });
        tokio::time::sleep(Duration::from_millis(1500)).await;
    };
    let _ = adapter.stop_scan().await;

    if !peripheral.is_connected().await.unwrap_or(false) {
        tokio::time::timeout(Duration::from_secs(15), peripheral.connect())
            .await
            .map_err(|_| anyhow!("connect timed out"))??;
    }
    let result = async {
        peripheral.discover_services().await?;
        let chars = peripheral.characteristics();
        let rx = chars
            .iter()
            .find(|c| c.uuid == RX)
            .cloned()
            .ok_or_else(|| anyhow!("speaker has no RX characteristic"))?;
        let tx = chars
            .iter()
            .find(|c| c.uuid == TX)
            .cloned()
            .ok_or_else(|| anyhow!("speaker has no TX characteristic"))?;
        let mut notes = peripheral.notifications().await?;
        peripheral.subscribe(&tx).await?;
        let name = peripheral
            .properties()
            .await
            .ok()
            .flatten()
            .and_then(|p| p.local_name)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "小爱音箱 LX04".into());
        let _ = status.send(BleStatus::Connected(name));

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let tunnel = Tunnel::new(port, out_tx);
        loop {
            tokio::select! {
                note = notes.next() => {
                    let Some(note) = note else { break };
                    if note.uuid == TX {
                        tunnel.on_frame(&note.value).await;
                    }
                }
                frame = out_rx.recv() => {
                    let Some(frame) = frame else { break };
                    tokio::time::timeout(
                        Duration::from_secs(10),
                        peripheral.write(&rx, &frame, WriteType::WithResponse),
                    )
                    .await
                    .map_err(|_| anyhow!("write timed out"))??;
                }
                _ = tokio::time::sleep(Duration::from_secs(5)) => {
                    if !peripheral.is_connected().await.unwrap_or(false) {
                        break;
                    }
                }
            }
        }
        tunnel.reset().await;
        anyhow::Ok(())
    }
    .await;
    let _ = peripheral.disconnect().await;
    result
}

#[cfg(test)]
mod tests {

    #[test]
    fn pairing_tag_matches_the_speaker() {
        // Same FNV-1a 64 as BleLink.pairingTag on the speaker (reference value from Python).
        let t = pairing_tag("lx04-b9ud74135");
        let hex: String = t.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "06b12b2410b7f85e");
        assert_ne!(pairing_tag("lx04-a"), pairing_tag("lx04-b"));
    }

    use super::*;
    use tokio::net::TcpListener;

    /// The speaker side of the test: OPEN a stream, send an HTTP request, read the reply frames.
    #[tokio::test]
    async fn tunnel_carries_an_http_exchange_in_mtu_sized_frames() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = "x".repeat(1000);
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut req = vec![0u8; 256];
            let n = s.read(&mut req).await.unwrap();
            assert!(String::from_utf8_lossy(&req[..n]).starts_with("GET /lx04/scene"));
            s.write_all(reply.as_bytes()).await.unwrap();
            s.shutdown().await.unwrap();
        });

        let (out_tx, mut out_rx) = mpsc::unbounded_channel();
        let tunnel = Tunnel::new(port, out_tx);
        tunnel.on_frame(&[0, MTU, 0, 185]).await;
        assert_eq!(tunnel.mtu(), 185);
        tunnel.on_frame(&[7, OPEN]).await;
        let mut req = vec![7, DATA];
        req.extend_from_slice(b"GET /lx04/scene HTTP/1.1\r\nHost: x\r\n\r\n");
        tunnel.on_frame(&req).await;

        let mut got = Vec::new();
        loop {
            let f = tokio::time::timeout(Duration::from_secs(3), out_rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(f[0], 7);
            assert!(f.len() <= 185 - 3, "frame {} bytes exceeds MTU", f.len());
            if f[1] == CLOSE {
                break;
            }
            assert_eq!(f[1], DATA);
            got.extend_from_slice(&f[2..]);
        }
        let text = String::from_utf8(got).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK"));
        assert!(text.ends_with(&body));
    }

    #[tokio::test]
    async fn unreachable_server_closes_the_stream() {
        // Grab a free port and close it again so nothing listens there.
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let (out_tx, mut out_rx) = mpsc::unbounded_channel();
        let tunnel = Tunnel::new(port, out_tx);
        tunnel.on_frame(&[3, OPEN]).await;
        let f = tokio::time::timeout(Duration::from_secs(4), out_rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(f, vec![3, CLOSE]);
    }
}
