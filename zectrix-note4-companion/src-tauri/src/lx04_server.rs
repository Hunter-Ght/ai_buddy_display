//! HTTP/1.1 + Chunked NDJSON Event Stream + UDP 47892 LAN Discovery Server
//! for Xiaomi XiaoAi Touchscreen Speaker LX04.
//!
//! Works identically over:
//! - USB ADB Reverse Tunnel (`adb reverse tcp:47891 tcp:47891` -> `http://127.0.0.1:47891`)
//! - Home Wi-Fi LAN (`http://<mac_lan_ip>:47891` auto-discovered via UDP 47892)

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    body::Body,
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bytes::Bytes;
use chrono::Utc;
use futures::stream;
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{broadcast, mpsc, RwLock};

pub const DEFAULT_LX04_SYNC_PORT: u16 = 47891;
pub const DEFAULT_LX04_DISCOVERY_PORT: u16 = 47892;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lx04RuntimeConfig {
    pub brightness: u8,
    pub night_dim: bool,
    pub standby_mode: String,
    pub keep_awake: bool,
    pub gift_sealed: bool,
    /// Bluetooth speaker for phones: keep the speaker connectable (see `BtSink` on the speaker).
    #[serde(default = "yes")]
    pub bt_speaker: bool,
    /// DLNA 投放 receiver on the speaker.
    #[serde(default = "yes")]
    pub dlna: bool,
}

fn yes() -> bool {
    true
}

impl Lx04RuntimeConfig {
    /// The `config` line the speaker gets on connect and on every change.
    fn line(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "config",
            "brightness": self.brightness.clamp(5, 100),
            "night_dim": self.night_dim,
            "standby_mode": self.standby_mode,
            "keep_awake": self.keep_awake,
            "bt_speaker": self.bt_speaker,
            "dlna": self.dlna,
        })
    }
}

impl Default for Lx04RuntimeConfig {
    fn default() -> Self {
        Self {
            brightness: 82,
            night_dim: false,
            standby_mode: "clock".into(),
            keep_awake: true,
            gift_sealed: false,
            bt_speaker: true,
            dlna: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConnectedLx04Client {
    pub device_id: String,
    pub model: String,
    pub app_version: String,
    pub transport: String,
    pub ip: String,
    pub wifi_rssi: Option<i8>,
    pub free_ram_mb: Option<u32>,
    pub brightness: Option<u8>,
    pub gift_sealed: bool,
    pub last_seen: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredLanLx04 {
    pub device_id: String,
    pub model: String,
    pub app_version: String,
    pub ip: String,
    pub gift_sealed: bool,
    pub last_seen: i64,
}

#[derive(Clone, Debug)]
pub enum Lx04InboundEvent {
    ClientConnected(ConnectedLx04Client),
    ClientDisconnected { device_id: String },
    ClientTelemetry(ConnectedLx04Client),
    TouchAction {
        device_id: String,
        action: String,
        value: Option<i64>,
    },
}

struct FrameSlot {
    seq: u64,
    png: Vec<u8>,
    page: String,
    theme: String,
}

struct GiftSlot {
    seq: u64,
    png: Vec<u8>,
    layers: Option<Vec<u8>>,
    audio: Option<Vec<u8>>,
    audio_mime: String,
    audio_ext: String,
    audio_volume: u8,
    title: String,
    signature: String,
}

/// Latest layered scene (see `scene.rs`): JSON plus named background pictures.
struct SceneSlot {
    seq: u64,
    fingerprint: u64,
    json: Vec<u8>,
    layers: HashMap<String, (String, Vec<u8>)>,
}

fn short_hash(bytes: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub struct Lx04SyncServer {
    host_id: String,
    scene: RwLock<Option<SceneSlot>>,
    host_name: RwLock<String>,
    sync_port: AtomicU64,
    frame_seq: AtomicU64,
    conn_gen: AtomicU64,
    /// Seq of the last real (non-rehearsal) seal; rehearsals also overwrite `latest_gift`.
    sealed_gift_seq: AtomicU64,
    latest_frame: RwLock<FrameSlot>,
    latest_gift: RwLock<Option<GiftSlot>>,
    config: RwLock<Lx04RuntimeConfig>,
    active_client: RwLock<Option<(u64, ConnectedLx04Client)>>,
    discovered_lan: RwLock<HashMap<String, DiscoveredLanLx04>>,
    event_tx: broadcast::Sender<String>,
    inbound_tx: mpsc::UnboundedSender<Lx04InboundEvent>,
}

impl Lx04SyncServer {
    pub fn new(
        host_id: String,
        host_name: String,
        inbound_tx: mpsc::UnboundedSender<Lx04InboundEvent>,
    ) -> Arc<Self> {
        let (event_tx, _) = broadcast::channel(64);
        Arc::new(Self {
            host_id,
            scene: RwLock::new(None),
            host_name: RwLock::new(host_name),
            sync_port: AtomicU64::new(DEFAULT_LX04_SYNC_PORT as u64),
            frame_seq: AtomicU64::new(0),
            conn_gen: AtomicU64::new(0),
            sealed_gift_seq: AtomicU64::new(0),
            latest_frame: RwLock::new(FrameSlot {
                seq: 0,
                png: Vec::new(),
                page: "overview".into(),
                theme: "lulu".into(),
            }),
            latest_gift: RwLock::new(None),
            config: RwLock::new(Lx04RuntimeConfig::default()),
            active_client: RwLock::new(None),
            discovered_lan: RwLock::new(HashMap::new()),
            event_tx,
            inbound_tx,
        })
    }

    pub fn sync_port(&self) -> u16 {
        self.sync_port.load(Ordering::Relaxed) as u16
    }

    pub fn host_id(&self) -> &str {
        &self.host_id
    }

    pub async fn set_host_name(&self, name: String) {
        let clean = name.trim().to_string();
        if !clean.is_empty() {
            *self.host_name.write().await = clean;
        }
    }

    pub async fn host_name(&self) -> String {
        self.host_name.read().await.clone()
    }

    pub async fn active_client(&self) -> Option<ConnectedLx04Client> {
        self.active_client.read().await.as_ref().map(|(_, c)| c.clone())
    }

    pub async fn discovered_lan_devices(&self) -> Vec<DiscoveredLanLx04> {
        let now = Utc::now().timestamp();
        let mut map = self.discovered_lan.write().await;
        map.retain(|_, v| now.saturating_sub(v.last_seen) <= 25);
        let mut list: Vec<DiscoveredLanLx04> = map.values().cloned().collect();
        list.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
        list
    }

    pub async fn publish_frame(&self, png: Vec<u8>, page: &str, theme: &str) -> u64 {
        let seq = self.frame_seq.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut slot = self.latest_frame.write().await;
            slot.seq = seq;
            slot.png = png;
            slot.page = page.to_string();
            slot.theme = theme.to_string();
        }
        let msg = serde_json::json!({
            "type": "frame",
            "seq": seq,
            "page": page,
            "theme": theme,
        });
        let _ = self.event_tx.send(format!("{msg}\n"));
        seq
    }

    /// Publishes a layered scene. Returns false when nothing changed (no event is sent).
    pub async fn publish_scene(
        &self,
        json: Vec<u8>,
        layers: Vec<(String, Vec<u8>)>,
        fingerprint: u64,
    ) -> bool {
        let layers: HashMap<String, (String, Vec<u8>)> = layers
            .into_iter()
            .map(|(name, png)| (name, (short_hash(&png), png)))
            .collect();
        let seq = {
            let mut slot = self.scene.write().await;
            if let Some(old) = slot.as_ref() {
                let same_layers = old.layers.len() == layers.len()
                    && layers
                        .iter()
                        .all(|(k, (h, _))| old.layers.get(k).map(|(oh, _)| oh) == Some(h));
                if old.fingerprint == fingerprint && same_layers {
                    return false;
                }
            }
            let seq = self.frame_seq.fetch_add(1, Ordering::SeqCst) + 1;
            *slot = Some(SceneSlot { seq, fingerprint, json, layers });
            seq
        };
        let msg = serde_json::json!({ "type": "scene", "seq": seq });
        let _ = self.event_tx.send(format!("{msg}\n"));
        true
    }

    async fn scene_line(&self) -> Option<String> {
        let slot = self.scene.read().await;
        slot.as_ref().map(|s| {
            format!("{}\n", serde_json::json!({ "type": "scene", "seq": s.seq }))
        })
    }

    pub async fn broadcast_chime(&self, kind: &str, volume: u8) {
        let msg = serde_json::json!({
            "type": "chime",
            "kind": kind,
            "volume": volume.min(100),
        });
        let _ = self.event_tx.send(format!("{msg}\n"));
    }

    /// Asks the speaker to turn to a page (the Mac preview was swiped there).
    pub async fn broadcast_page(&self, key: &str) {
        let msg = serde_json::json!({ "type": "page", "key": key });
        let _ = self.event_tx.send(format!("{msg}\n"));
    }

    pub async fn update_config(&self, cfg: Lx04RuntimeConfig) {
        {
            *self.config.write().await = cfg.clone();
        }
        let msg = cfg.line();
        let _ = self.event_tx.send(format!("{msg}\n"));
    }

    pub async fn seal_gift_card(
        &self,
        png: Vec<u8>,
        title: String,
        signature: String,
        audio: Option<crate::gift_audio::ResolvedGiftAudio>,
        layers: Option<Vec<u8>>,
    ) -> u64 {
        let has_layers = layers.is_some();
        let seq = self.frame_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let (has_audio, audio_ext, audio_volume, audio_mime, audio_bytes) = match audio {
            Some(a) => (true, a.ext, a.volume.min(100), a.mime, Some(a.bytes)),
            None => (false, "mp3".to_string(), 0, "audio/mpeg".to_string(), None),
        };
        {
            let mut g = self.latest_gift.write().await;
            *g = Some(GiftSlot {
                seq,
                png,
                layers,
                audio: audio_bytes,
                audio_mime,
                audio_ext: audio_ext.clone(),
                audio_volume,
                title: title.clone(),
                signature: signature.clone(),
            });
        }
        self.sealed_gift_seq.store(seq, Ordering::SeqCst);
        {
            self.config.write().await.gift_sealed = true;
        }
        let msg = serde_json::json!({
            "type": "gift_seal",
            "title": title,
            "signature": signature,
            "frame_seq": seq,
            "has_audio": has_audio,
            "audio_ext": audio_ext,
            "audio_volume": audio_volume,
            "has_layers": has_layers,
        });
        let _ = self.event_tx.send(format!("{msg}\n"));
        seq
    }

    pub async fn rehearse_gift_card(
        &self,
        png: Vec<u8>,
        title: String,
        signature: String,
        audio: Option<crate::gift_audio::ResolvedGiftAudio>,
        layers: Option<Vec<u8>>,
    ) -> u64 {
        let has_layers = layers.is_some();
        let seq = self.frame_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let (has_audio, audio_ext, audio_volume, audio_mime, audio_bytes) = match audio {
            Some(a) => (true, a.ext, a.volume.min(100), a.mime, Some(a.bytes)),
            None => (false, "mp3".to_string(), 0, "audio/mpeg".to_string(), None),
        };
        {
            let mut g = self.latest_gift.write().await;
            *g = Some(GiftSlot {
                seq,
                png,
                layers,
                audio: audio_bytes,
                audio_mime,
                audio_ext: audio_ext.clone(),
                audio_volume,
                title: title.clone(),
                signature: signature.clone(),
            });
        }
        let msg = serde_json::json!({
            "type": "gift_rehearse",
            "title": title,
            "signature": signature,
            "frame_seq": seq,
            "has_audio": has_audio,
            "audio_ext": audio_ext,
            "audio_volume": audio_volume,
            "has_layers": has_layers,
        });
        let _ = self.event_tx.send(format!("{msg}\n"));
        seq
    }

    /// Lines that bring a client that lagged behind the broadcast channel back to current state.
    async fn resync_lines(&self, gift_seq_seen: u64) -> Vec<String> {
        let mut lines = Vec::new();
        let cfg = self.config.read().await.clone();
        lines.push(format!(
            "{}\n",
            cfg.line()
        ));
        if cfg.gift_sealed {
            if let Some(g) = self.latest_gift.read().await.as_ref() {
                let sealed_seq = self.sealed_gift_seq.load(Ordering::SeqCst);
                if g.seq == sealed_seq && sealed_seq > gift_seq_seen {
                    lines.push(format!(
                        "{}\n",
                        serde_json::json!({
                            "type": "gift_seal",
                            "title": g.title,
                            "signature": g.signature,
                            "frame_seq": g.seq,
                            "has_audio": g.audio.is_some(),
                            "audio_ext": g.audio_ext,
                            "audio_volume": g.audio_volume,
                            "has_layers": g.layers.is_some(),
                        })
                    ));
                }
            }
        }
        let frame = self.latest_frame.read().await;
        lines.push(format!(
            "{}\n",
            serde_json::json!({
                "type": "frame",
                "seq": frame.seq,
                "page": frame.page,
                "theme": frame.theme,
            })
        ));
        drop(frame);
        if let Some(line) = self.scene_line().await {
            lines.push(line);
        }
        lines
    }

    pub async fn clear_gift_card(&self) {
        {
            self.config.write().await.gift_sealed = false;
        }
        let msg = serde_json::json!({ "type": "gift_clear" });
        let _ = self.event_tx.send(format!("{msg}\n"));
    }

    pub async fn notify_sleep(&self, reason: &str) {
        let msg = serde_json::json!({
            "type": "sleep",
            "reason": reason,
        });
        let _ = self.event_tx.send(format!("{msg}\n"));
    }

    /// Spawns the Axum HTTP sync server on `0.0.0.0:<port>` and UDP 47892 discovery responder/beacon.
    pub async fn start(self: &Arc<Self>, port: u16) -> anyhow::Result<u16> {
        let router = build_router(self.clone());
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(_) => TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], 0))).await?,
        };
        let bound_port = listener.local_addr()?.port();
        self.sync_port.store(bound_port as u64, Ordering::SeqCst);

        let srv_http = self.clone();
        tokio::spawn(async move {
            tracing::info!("LX04 sync HTTP server listening on 0.0.0.0:{}", bound_port);
            if let Err(err) = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            {
                tracing::error!("LX04 HTTP server stopped: {}", err);
            }
            let _ = srv_http;
        });

        let srv_udp = self.clone();
        tokio::spawn(async move {
            run_udp_discovery_loop(srv_udp, DEFAULT_LX04_DISCOVERY_PORT).await;
        });

        Ok(bound_port)
    }
}

pub fn build_router(state: Arc<Lx04SyncServer>) -> Router {
    Router::new()
        .route("/lx04/health", get(handle_health))
        .route("/lx04/hello", get(handle_hello))
        .route("/lx04/events", get(handle_events))
        .route("/lx04/frame", get(handle_frame))
        .route("/lx04/scene", get(handle_scene))
        .route("/lx04/layer/:name", get(handle_layer))
        .route("/lx04/asset/*path", get(handle_asset))
        .route("/lx04/gift", get(handle_gift))
        .route("/lx04/gift_audio", get(handle_gift_audio))
        .route("/lx04/gift_layers", get(handle_gift_layers))
        .route("/lx04/action", post(handle_action))
        .with_state(state)
}

#[derive(Debug, Default, Deserialize)]
struct HelloQuery {
    device_id: Option<String>,
    model: Option<String>,
    app_version: Option<String>,
    transport: Option<String>,
    ip: Option<String>,
    gift_sealed: Option<String>,
    last_seq: Option<u64>,
}

async fn handle_health(State(srv): State<Arc<Lx04SyncServer>>) -> Json<serde_json::Value> {
    let client = srv.active_client().await;
    Json(serde_json::json!({
        "ok": true,
        "protocol": 2,
        "host_id": srv.host_id,
        "host_name": srv.host_name().await,
        "port": srv.sync_port(),
        "connected_client": client,
    }))
}

async fn handle_hello(
    State(srv): State<Arc<Lx04SyncServer>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Query(q): Query<HelloQuery>,
) -> Json<serde_json::Value> {
    let transport = resolve_transport(q.transport.as_deref(), peer);
    let ip = resolve_client_ip(q.ip.as_deref(), peer, &transport);

    if let Some(dev_id) = q.device_id.filter(|s| !s.trim().is_empty()) {
        let model = q.model.unwrap_or_else(|| "LX04".into());
        let app_version = q.app_version.unwrap_or_else(|| "2.0.0".into());
        let gift_sealed = q.gift_sealed.as_deref() == Some("1")
            || q.gift_sealed.as_deref() == Some("true");
        let now = Utc::now().timestamp();
        let mut active = srv.active_client.write().await;
        if let Some((_, existing)) = active.as_mut() {
            if existing.device_id == dev_id {
                existing.transport = transport;
                existing.ip = ip;
                existing.model = model;
                existing.app_version = app_version;
                existing.gift_sealed = gift_sealed;
                existing.last_seen = now;
            }
        }
    }

    let cfg = srv.config.read().await.clone();
    let frame = srv.latest_frame.read().await;
    let gift = srv.latest_gift.read().await;
    let gift_has_layers = gift.as_ref().is_some_and(|g| g.layers.is_some());
    let (gift_has_audio, gift_audio_ext, gift_audio_volume, gift_title, gift_signature) =
        match gift.as_ref() {
            Some(g) => (
                g.audio.is_some(),
                g.audio_ext.clone(),
                g.audio_volume,
                g.title.clone(),
                g.signature.clone(),
            ),
            None => (false, "mp3".to_string(), 0, String::new(), String::new()),
        };
    Json(serde_json::json!({
        "protocol": 2,
        "host_id": srv.host_id,
        "host_name": srv.host_name().await,
        "app_version": env!("CARGO_PKG_VERSION"),
        "frame_seq": frame.seq,
        "brightness": cfg.brightness,
        "night_dim": cfg.night_dim,
        "standby_mode": cfg.standby_mode,
        "gift_sealed": cfg.gift_sealed,
        "gift_has_audio": gift_has_audio,
        "gift_has_layers": gift_has_layers,
        "gift_audio_ext": gift_audio_ext,
        "gift_audio_volume": gift_audio_volume,
        "gift_title": gift_title,
        "gift_signature": gift_signature,
        "page": frame.page,
        "theme": frame.theme,
    }))
}

struct StreamState {
    srv: Arc<Lx04SyncServer>,
    conn_id: u64,
    device_id: String,
    rx: broadcast::Receiver<String>,
    ping_interval: tokio::time::Interval,
    initial_lines: Vec<String>,
    /// Seq of the last sealed gift this client is known to have received (hello / stream).
    gift_seq_seen: u64,
}

impl Drop for StreamState {
    fn drop(&mut self) {
        let srv = self.srv.clone();
        let conn_id = self.conn_id;
        let device_id = self.device_id.clone();
        tokio::spawn(async move {
            let removed = {
                let mut guard = srv.active_client.write().await;
                if matches!(guard.as_ref(), Some((id, _)) if *id == conn_id) {
                    guard.take();
                    true
                } else {
                    false
                }
            };
            if removed {
                let _ = srv
                    .inbound_tx
                    .send(Lx04InboundEvent::ClientDisconnected { device_id });
            }
        });
    }
}

async fn handle_events(
    State(srv): State<Arc<Lx04SyncServer>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Query(q): Query<HelloQuery>,
) -> Response {
    let conn_id = srv.conn_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let transport = resolve_transport(q.transport.as_deref(), peer);
    let ip = resolve_client_ip(q.ip.as_deref(), peer, &transport);
    let device_id = q
        .device_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("lx04-{}", peer.ip()));
    let model = q
        .model
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "小爱触屏音箱 LX04".into());
    let app_version = q
        .app_version
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "2.0.0".into());
    let gift_sealed =
        q.gift_sealed.as_deref() == Some("1") || q.gift_sealed.as_deref() == Some("true");

    let client = ConnectedLx04Client {
        device_id: device_id.clone(),
        model,
        app_version,
        transport,
        ip,
        wifi_rssi: None,
        free_ram_mb: None,
        brightness: None,
        gift_sealed,
        last_seen: Utc::now().timestamp(),
    };

    {
        *srv.active_client.write().await = Some((conn_id, client.clone()));
    }
    let _ = srv
        .inbound_tx
        .send(Lx04InboundEvent::ClientConnected(client));

    // Queue immediate config + latest frame line so LX04 paints on connect in < 50ms
    let mut initial_lines = Vec::new();
    {
        let cfg = srv.config.read().await;
        let cfg_line = cfg.line();
        initial_lines.push(format!("{cfg_line}\n"));
    }
    {
        let frame = srv.latest_frame.read().await;
        let last_seq = q.last_seq.unwrap_or(0);
        if frame.seq > 0 && !frame.png.is_empty() && frame.seq != last_seq {
            let frame_line = serde_json::json!({
                "type": "frame",
                "seq": frame.seq,
                "page": frame.page,
                "theme": frame.theme,
            });
            initial_lines.push(format!("{frame_line}\n"));
        }
    }
    if let Some(line) = srv.scene_line().await {
        initial_lines.push(line);
    }
    // Reverse so pop() yields in order
    initial_lines.reverse();

    let mut ping_interval = tokio::time::interval(Duration::from_secs(10));
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let stream_state = StreamState {
        srv: srv.clone(),
        conn_id,
        device_id,
        rx: srv.event_tx.subscribe(),
        ping_interval,
        initial_lines,
        gift_seq_seen: srv.sealed_gift_seq.load(Ordering::SeqCst),
    };

    let body_stream = stream::unfold(stream_state, |mut st| async move {
        if let Some(line) = st.initial_lines.pop() {
            return Some((Ok::<Bytes, std::io::Error>(Bytes::from(line)), st));
        }
        loop {
            tokio::select! {
                res = st.rx.recv() => {
                    match res {
                        Ok(line) => {
                            if line.contains("\"type\":\"gift_seal\"") {
                                st.gift_seq_seen = st.srv.sealed_gift_seq.load(Ordering::SeqCst);
                            }
                            return Some((Ok::<Bytes, std::io::Error>(Bytes::from(line)), st));
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            // Events were dropped: resend current state (config, a missed gift seal,
                            // latest frame) instead of only the frame, so nothing important is lost.
                            let mut lines = st.srv.resync_lines(st.gift_seq_seen).await;
                            st.gift_seq_seen = st.srv.sealed_gift_seq.load(Ordering::SeqCst);
                            lines.reverse();
                            st.initial_lines = lines;
                            if let Some(line) = st.initial_lines.pop() {
                                return Some((Ok::<Bytes, std::io::Error>(Bytes::from(line)), st));
                            }
                            continue;
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
                _ = st.ping_interval.tick() => {
                    let seq = st.srv.frame_seq.load(Ordering::SeqCst);
                    let ping = serde_json::json!({
                        "type": "ping",
                        "ts": Utc::now().timestamp(),
                        "frame_seq": seq,
                    });
                    return Some((Ok::<Bytes, std::io::Error>(Bytes::from(format!("{ping}\n"))), st));
                }
            }
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache, no-store")
        .body(Body::from_stream(body_stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn handle_frame(State(srv): State<Arc<Lx04SyncServer>>) -> Response {
    let slot = srv.latest_frame.read().await;
    if slot.png.is_empty() {
        return StatusCode::NO_CONTENT.into_response();
    }
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(slot.png.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(val) = HeaderValue::from_str(&slot.seq.to_string()) {
        resp.headers_mut().insert("X-Frame-Seq", val);
    }
    resp
}

/// `{"seq":N,"layers":{"hero":"<hash>"},"scene":{…}}` — the device fetches layers whose hash it
/// has not cached yet.
async fn handle_scene(State(srv): State<Arc<Lx04SyncServer>>) -> Response {
    let slot = srv.scene.read().await;
    let Some(scene) = slot.as_ref() else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let layers: serde_json::Map<String, serde_json::Value> = scene
        .layers
        .iter()
        .map(|(k, (h, _))| (k.clone(), serde_json::Value::String(h.clone())))
        .collect();
    let mut body = Vec::with_capacity(scene.json.len() + 160);
    body.extend_from_slice(
        format!(
            // `server_now`: the scene's own `now` is from when it was built, and an unchanged
            // scene isn't rebuilt, so the device takes its clock from the time of serving.
            "{{\"seq\":{},\"server_now\":{},\"layers\":{},\"scene\":",
            scene.seq,
            chrono::Utc::now().timestamp(),
            serde_json::Value::Object(layers)
        )
        .as_bytes(),
    );
    body.extend_from_slice(&scene.json);
    body.push(b'}');
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn handle_layer(
    State(srv): State<Arc<Lx04SyncServer>>,
    Path(name): Path<String>,
) -> Response {
    let slot = srv.scene.read().await;
    let Some((hash, png)) = slot.as_ref().and_then(|s| s.layers.get(&name)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(png.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(val) = HeaderValue::from_str(hash) {
        resp.headers_mut().insert("X-Layer-Hash", val);
    }
    resp
}

/// Bundled character art (stickers and blink patches); immutable for a given app build.
async fn handle_asset(Path(path): Path<String>) -> Response {
    let path = path.trim_start_matches('/');
    let bytes: Vec<u8> = if path.starts_with("room/") {
        // 伙伴小屋 art from the user's folder; the revision in the path keeps caches honest.
        match crate::room_art::bytes(path) {
            Some(b) => b,
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    } else {
        match crate::renderer::mascot::asset_bytes(path) {
            Some(b) => b.to_vec(),
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn handle_gift(State(srv): State<Arc<Lx04SyncServer>>) -> Response {
    let slot = srv.latest_gift.read().await;
    let Some(gift) = slot.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(gift.png.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(val) = HeaderValue::from_str(&gift.seq.to_string()) {
        resp.headers_mut().insert("X-Frame-Seq", val);
    }
    resp
}

async fn handle_gift_layers(State(srv): State<Arc<Lx04SyncServer>>) -> Response {
    let slot = srv.latest_gift.read().await;
    let Some(layers) = slot.as_ref().and_then(|g| g.layers.as_ref()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(layers.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn handle_gift_audio(State(srv): State<Arc<Lx04SyncServer>>) -> Response {
    let slot = srv.latest_gift.read().await;
    let Some(gift) = slot.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(audio) = gift.audio.as_ref() else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, gift.audio_mime.as_str())
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(audio.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if let Ok(val) = HeaderValue::from_str(&gift.seq.to_string()) {
        resp.headers_mut().insert("X-Frame-Seq", val);
    }
    resp
}

#[derive(Debug, Deserialize)]
struct ActionPayload {
    device_id: Option<String>,
    action: String,
    value: Option<i64>,
    wifi_rssi: Option<i8>,
    ip: Option<String>,
    free_ram_mb: Option<u32>,
    brightness: Option<u8>,
}

async fn handle_action(
    State(srv): State<Arc<Lx04SyncServer>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(payload): Json<ActionPayload>,
) -> Json<serde_json::Value> {
    let device_id = payload
        .device_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("lx04-{}", peer.ip()));

    // Update active client telemetry if present
    let updated_client = {
        let mut guard = srv.active_client.write().await;
        if let Some((_, client)) = guard.as_mut() {
            client.last_seen = Utc::now().timestamp();
            if let Some(rssi) = payload.wifi_rssi {
                client.wifi_rssi = Some(rssi);
            }
            if let Some(ram) = payload.free_ram_mb {
                client.free_ram_mb = Some(ram);
            }
            if let Some(b) = payload.brightness {
                client.brightness = Some(b);
            }
            if let Some(ip) = payload.ip.filter(|s| !s.trim().is_empty()) {
                if client.transport != "usb" {
                    client.ip = ip;
                }
            }
            Some(client.clone())
        } else {
            None
        }
    };

    if payload.action == "heartbeat" {
        if let Some(c) = updated_client {
            let _ = srv.inbound_tx.send(Lx04InboundEvent::ClientTelemetry(c));
        }
    } else {
        let _ = srv.inbound_tx.send(Lx04InboundEvent::TouchAction {
            device_id,
            action: payload.action,
            value: payload.value,
        });
    }

    Json(serde_json::json!({ "ok": true }))
}

fn resolve_transport(requested: Option<&str>, peer: SocketAddr) -> String {
    if let Some(t) = requested {
        // Bluetooth arrives through the Mac's own BLE bridge, so it looks local: trust the tag.
        if t.eq_ignore_ascii_case("ble") && peer.ip().is_loopback() {
            return "ble".into();
        }
        if t.eq_ignore_ascii_case("usb") || peer.ip().is_loopback() {
            return "usb".into();
        }
        if t.eq_ignore_ascii_case("wifi") {
            return "wifi".into();
        }
    }
    if peer.ip().is_loopback() {
        "usb".into()
    } else {
        "wifi".into()
    }
}

fn resolve_client_ip(reported: Option<&str>, peer: SocketAddr, transport: &str) -> String {
    if transport == "usb" {
        return "USB 专线 (127.0.0.1)".into();
    }
    if transport == "ble" {
        return "蓝牙".into();
    }
    if let Some(ip) = reported.filter(|s| !s.trim().is_empty() && !s.starts_with("127.")) {
        return ip.to_string();
    }
    peer.ip().to_string()
}

/// This Mac's non-loopback LAN IPv4 addresses, cached for a few seconds.
/// Called from every state snapshot (~1/s while an agent works) and every UDP beacon,
/// so avoid spawning `/sbin/ifconfig` each time.
pub fn list_local_lan_ips() -> Vec<String> {
    use std::sync::Mutex;
    use std::time::Instant;
    static CACHE: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    const TTL: Duration = Duration::from_secs(10);

    if let Ok(guard) = CACHE.lock() {
        if let Some((at, ips)) = guard.as_ref() {
            if at.elapsed() < TTL {
                return ips.clone();
            }
        }
    }
    let ips = probe_local_lan_ips();
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((Instant::now(), ips.clone()));
    }
    ips
}

/// Discovers this Mac's non-loopback LAN IPv4 addresses (fast, zero external crate dependencies).
fn probe_local_lan_ips() -> Vec<String> {
    let mut ips: Vec<String> = Vec::new();

    // Fast primary route probe (doesn't transmit any packets on macOS)
    if let Ok(sock) = StdUdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(local) = sock.local_addr() {
                if let IpAddr::V4(v4) = local.ip() {
                    if !v4.is_loopback() && !v4.is_link_local() {
                        ips.push(v4.to_string());
                    }
                }
            }
        }
    }

    // Also parse `ifconfig` on macOS for secondary interfaces (Wi-Fi + Ethernet)
    if let Ok(out) = std::process::Command::new("/sbin/ifconfig").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("inet ") {
                    if let Some(ip_str) = rest.split_whitespace().next() {
                        if let Ok(v4) = ip_str.parse::<Ipv4Addr>() {
                            if !v4.is_loopback() && !v4.is_link_local() {
                                let s = v4.to_string();
                                if !ips.contains(&s) {
                                    ips.push(s);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    ips
}

/// Returns default friendly Mac computer name for LAN discovery banners.
pub fn default_mac_host_name() -> String {
    if let Ok(out) = std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .output()
    {
        if out.status.success() {
            let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    if let Ok(out) = std::process::Command::new("/bin/hostname")
        .arg("-s")
        .output()
    {
        if out.status.success() {
            let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    "我的 Mac".into()
}

async fn run_udp_discovery_loop(srv: Arc<Lx04SyncServer>, port: u16) {
    let sock = match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], port))).await {
        Ok(s) => s,
        Err(err) => {
            tracing::warn!(
                "Could not bind UDP discovery port {} ({}); falling back to ephemeral beacon port",
                port,
                err
            );
            match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))).await {
                Ok(s) => s,
                Err(_) => return,
            }
        }
    };
    let _ = sock.set_broadcast(true);

    let mut beacon_tick = tokio::time::interval(Duration::from_millis(2500));
    beacon_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut buf = [0u8; 2048];

    loop {
        tokio::select! {
            _ = beacon_tick.tick() => {
                let payload = build_host_beacon(&srv).await;
                let bytes = payload.as_bytes();
                let _ = sock.send_to(bytes, SocketAddr::from(([255, 255, 255, 255], port))).await;
                for ip_str in list_local_lan_ips() {
                    if let Ok(v4) = ip_str.parse::<Ipv4Addr>() {
                        let [a, b, c, _] = v4.octets();
                        let bcast = SocketAddr::from((Ipv4Addr::new(a, b, c, 255), port));
                        let _ = sock.send_to(bytes, bcast).await;
                    }
                }
            }
            recv_res = sock.recv_from(&mut buf) => {
                let Ok((len, src)) = recv_res else {
                    continue;
                };
                let Ok(text) = std::str::from_utf8(&buf[..len]) else {
                    continue;
                };
                let Ok(val) = serde_json::from_str::<serde_json::Value>(text) else {
                    continue;
                };
                let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if msg_type == "lx04_discover" || msg_type == "lx04_device" {
                    let device_id = val
                        .get("device_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("lx04")
                        .to_string();
                    let model = val
                        .get("model")
                        .and_then(|v| v.as_str())
                        .unwrap_or("小爱触屏音箱 LX04")
                        .to_string();
                    let app_version = val
                        .get("app_version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("2.0.0")
                        .to_string();
                    let reported_ip = val
                        .get("ip")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty() && !s.starts_with("127."))
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| src.ip().to_string());
                    let gift_sealed = val
                        .get("gift_sealed")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);

                    {
                        let mut map = srv.discovered_lan.write().await;
                        map.insert(
                            device_id.clone(),
                            DiscoveredLanLx04 {
                                device_id,
                                model,
                                app_version,
                                ip: reported_ip,
                                gift_sealed,
                                last_seen: Utc::now().timestamp(),
                            },
                        );
                    }

                    // Reply directly (unicast) to LX04 so even broadcast-restrictive routers connect immediately
                    let reply = build_host_beacon(&srv).await;
                    let _ = sock.send_to(reply.as_bytes(), SocketAddr::new(src.ip(), port)).await;
                    let _ = sock.send_to(reply.as_bytes(), src).await;
                }
            }
        }
    }
}

async fn build_host_beacon(srv: &Arc<Lx04SyncServer>) -> String {
    let host_name = srv.host_name().await;
    serde_json::json!({
        "type": "lx04_host",
        "protocol": 2,
        "host_id": srv.host_id,
        "host_name": host_name,
        "port": srv.sync_port(),
        "version": env!("CARGO_PKG_VERSION"),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpStream;

    #[tokio::test]
    async fn sync_server_streams_frames_serves_png_and_receives_actions() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let srv = Lx04SyncServer::new("host-test-1".into(), "Test MacBook".into(), tx);
        let router = build_router(srv.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        srv.sync_port.store(port as u64, Ordering::SeqCst);

        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });

        // Publish a dummy PNG frame before client connects
        let fake_png = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4];
        let seq = srv
            .publish_frame(fake_png.clone(), "overview", "lulu")
            .await;
        assert_eq!(seq, 1);

        // Open NDJSON event stream over raw TCP
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let req = format!(
            "GET /lx04/events?device_id=lx04-unit&model=LX04&transport=usb HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();

        let mut reader = BufReader::new(stream);
        // Drain HTTP response headers
        let mut line = String::new();
        let mut status_ok = false;
        loop {
            line.clear();
            reader.read_line(&mut line).await.unwrap();
            if line.starts_with("HTTP/1.1 200") {
                status_ok = true;
            }
            if line == "\r\n" {
                break;
            }
        }
        assert!(status_ok);

        // Should receive ClientConnected inbound event
        let ev = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        match ev {
            Lx04InboundEvent::ClientConnected(c) => {
                assert_eq!(c.device_id, "lx04-unit");
                assert_eq!(c.transport, "usb");
            }
            other => panic!("expected ClientConnected, got {:?}", other),
        }

        // Read chunked lines until we see both config and initial frame seq=1
        let mut saw_config = false;
        let mut saw_frame = false;
        for _ in 0..10 {
            line.clear();
            let _ = tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
                .await
                .unwrap()
                .unwrap();
            let t = line.trim();
            if t.starts_with('{') {
                let v: serde_json::Value = serde_json::from_str(t).unwrap();
                if v["type"] == "config" {
                    saw_config = true;
                }
                if v["type"] == "frame" && v["seq"] == 1 {
                    saw_frame = true;
                }
                if saw_config && saw_frame {
                    break;
                }
            }
        }
        assert!(saw_config, "did not receive initial config event");
        assert!(saw_frame, "did not receive initial frame event");

        // Test /lx04/action POST
        let mut act_stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let body = r#"{"device_id":"lx04-unit","action":"next_page"}"#;
        let post_req = format!(
            "POST /lx04/action HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        act_stream.write_all(post_req.as_bytes()).await.unwrap();
        let ev2 = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        match ev2 {
            Lx04InboundEvent::TouchAction { action, .. } => assert_eq!(action, "next_page"),
            other => panic!("expected TouchAction, got {:?}", other),
        }

        // Dropping stream should trigger ClientDisconnected
        drop(reader);
        let ev3 = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(ev3, Lx04InboundEvent::ClientDisconnected { .. }));
    }

    #[tokio::test]
    async fn scene_endpoints_serve_json_layers_and_character_assets() {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let (tx, _rx) = mpsc::unbounded_channel();
        let srv = Lx04SyncServer::new("h".into(), "Mac".into(), tx);
        let json = br#"{"v":1,"pages":["hero"]}"#.to_vec();
        assert!(srv.publish_scene(json.clone(), vec![("hero".into(), vec![1, 2, 3])], 7).await);
        // Identical content is not re-announced.
        assert!(!srv.publish_scene(json.clone(), vec![("hero".into(), vec![1, 2, 3])], 7).await);
        // A changed picture is.
        assert!(srv.publish_scene(json, vec![("hero".into(), vec![1, 2, 4])], 7).await);

        let get = |uri: &str| {
            axum::http::Request::builder()
                .uri(uri)
                .body(Body::empty())
                .unwrap()
        };
        let resp = build_router(srv.clone()).oneshot(get("/lx04/scene")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["scene"]["pages"][0], "hero");
        assert!(v["server_now"].as_i64().unwrap() > 1_700_000_000, "clock comes with every fetch");
        assert!(v["layers"]["hero"].as_str().unwrap().len() == 16);

        let resp = build_router(srv.clone()).oneshot(get("/lx04/layer/hero")).await.unwrap();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], &[1, 2, 4]);

        let resp = build_router(srv.clone())
            .oneshot(get("/lx04/asset/blink/lulu_0.png"))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let resp = build_router(srv.clone())
            .oneshot(get("/lx04/asset/lulu_working.png"))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let resp = build_router(srv).oneshot(get("/lx04/asset/../secret")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }
}
