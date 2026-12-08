//! Unified LX04 Device Manager:
//! Bridges the HTTP/NDJSON + UDP 47892 Sync Server with the automatic USB ADB Reverse
//! tunnel maintainer, frame deduplication, chimes, brightness sync, and Gift Card sealing.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch, Mutex};

use crate::lx04_adb::{ensure_usb_reverse_tunnel, wake_and_launch_app};
use crate::lx04_server::{
    DiscoveredLanLx04, Lx04InboundEvent, Lx04RuntimeConfig, Lx04SyncServer,
    DEFAULT_LX04_SYNC_PORT,
};
use crate::models::{ConnectionMode, DeviceLinkStatus, DeviceState};
use crate::sound::ChimeKind;

#[derive(Debug, Clone)]
pub enum DeviceCommand {
    ConfigureLink {
        mode: ConnectionMode,
        usb_serial: Option<String>,
        usb_auto_launch: bool,
    },
    PushFrame {
        png: Vec<u8>,
        page: String,
        theme: String,
        force: bool,
    },
    PushScene {
        json: Vec<u8>,
        layers: Vec<(String, Vec<u8>)>,
        fingerprint: u64,
    },
    PlayChime {
        kind: ChimeKind,
        volume: u8,
    },
    /// Turn the speaker's scene pager to this page (`hero`, `today`, `quota`, `companion`, …).
    ShowPage(String),
    UpdateConfig(Lx04RuntimeConfig),
    SealGiftCard {
        png: Vec<u8>,
        title: String,
        signature: String,
        audio: Option<crate::gift_audio::ResolvedGiftAudio>,
        /// Animated parts for speakers that compose the card themselves (`/lx04/gift_layers`).
        layers: Option<Vec<u8>>,
    },
    RehearseGiftCard {
        png: Vec<u8>,
        title: String,
        signature: String,
        audio: Option<crate::gift_audio::ResolvedGiftAudio>,
        layers: Option<Vec<u8>>,
    },
    ClearGiftCard,
    Disconnect,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum DeviceCallbackEvent {
    StateChanged(DeviceState),
    TouchAction { action: String, value: Option<i64> },
    FramePushed { timestamp: i64 },
}

pub struct DeviceManagerHandle {
    pub cmd_tx: mpsc::Sender<DeviceCommand>,
    pub state_rx: watch::Receiver<DeviceState>,
    pub server: Arc<Lx04SyncServer>,
}

impl DeviceManagerHandle {
    pub fn current_state(&self) -> DeviceState {
        self.state_rx.borrow().clone()
    }

    pub fn sync_port(&self) -> u16 {
        self.server.sync_port()
    }

    pub async fn discovered_lan(&self) -> Vec<DiscoveredLanLx04> {
        self.server.discovered_lan_devices().await
    }

    pub async fn send(&self, cmd: DeviceCommand) {
        let _ = self.cmd_tx.send(cmd).await;
    }

    pub async fn shutdown_and_wait(&self, timeout: Duration) {
        let _ = self.cmd_tx.send(DeviceCommand::Shutdown).await;
        tokio::time::sleep(timeout.min(Duration::from_millis(350))).await;
    }

    pub fn request_shutdown_now(&self) {
        let _ = self.cmd_tx.try_send(DeviceCommand::Shutdown);
    }
}

pub fn spawn_device_manager(
    host_id: String,
    host_name: String,
    resource_dir: Option<PathBuf>,
    initial_mode: ConnectionMode,
    initial_usb_serial: Option<String>,
    initial_auto_launch: bool,
    event_tx: mpsc::UnboundedSender<DeviceCallbackEvent>,
) -> DeviceManagerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<DeviceCommand>(64);
    let (inbound_tx, inbound_rx) = mpsc::unbounded_channel::<Lx04InboundEvent>();
    let server = Lx04SyncServer::new(host_id, host_name, inbound_tx);

    let mut initial_state = DeviceState::default();
    initial_state.status = DeviceLinkStatus::Listening;
    initial_state.transport = Some(match initial_mode {
        ConnectionMode::UsbAdb => "usb".into(),
        ConnectionMode::WifiLan => "wifi".into(),
        ConnectionMode::Auto => "auto".into(),
    });
    let (state_tx, state_rx) = watch::channel(initial_state);

    let srv_for_loop = server.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = srv_for_loop.start(DEFAULT_LX04_SYNC_PORT).await {
            tracing::error!("Failed to start LX04 sync server: {}", err);
            let mut st = state_tx.borrow().clone();
            st.status = DeviceLinkStatus::Error;
            st.last_error = Some(format!("同步服务启动失败：{err}"));
            let _ = state_tx.send(st.clone());
            let _ = event_tx.send(DeviceCallbackEvent::StateChanged(st));
            return;
        }
        run_device_loop(
            srv_for_loop,
            resource_dir,
            initial_mode,
            initial_usb_serial,
            initial_auto_launch,
            cmd_rx,
            inbound_rx,
            state_tx,
            event_tx,
        )
        .await;
    });

    DeviceManagerHandle {
        cmd_tx,
        state_rx,
        server,
    }
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

#[allow(clippy::too_many_arguments)]
async fn run_device_loop(
    server: Arc<Lx04SyncServer>,
    resource_dir: Option<PathBuf>,
    mut mode: ConnectionMode,
    mut preferred_serial: Option<String>,
    mut usb_auto_launch: bool,
    mut cmd_rx: mpsc::Receiver<DeviceCommand>,
    mut inbound_rx: mpsc::UnboundedReceiver<Lx04InboundEvent>,
    state_tx: watch::Sender<DeviceState>,
    event_tx: mpsc::UnboundedSender<DeviceCallbackEvent>,
) {
    let last_frame_hash: Arc<Mutex<Option<u64>>> = Arc::new(Mutex::new(None));
    let mut last_launched_serial: Option<String> = None;

    let mut usb_watch = tokio::time::interval(Duration::from_secs(3));
    usb_watch.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let update_state = |st: DeviceState,
                        state_tx: &watch::Sender<DeviceState>,
                        event_tx: &mpsc::UnboundedSender<DeviceCallbackEvent>| {
        let _ = state_tx.send(st.clone());
        let _ = event_tx.send(DeviceCallbackEvent::StateChanged(st));
    };

    loop {
        tokio::select! {
            maybe_cmd = cmd_rx.recv() => {
                let Some(cmd) = maybe_cmd else {
                    server.notify_sleep("app_exit").await;
                    break;
                };
                match cmd {
                    DeviceCommand::ConfigureLink { mode: m, usb_serial, usb_auto_launch: auto_l } => {
                        mode = m;
                        preferred_serial = usb_serial.filter(|s| !s.trim().is_empty());
                        usb_auto_launch = auto_l;
                        last_launched_serial = None;
                        let mut st = state_tx.borrow().clone();
                        if st.status != DeviceLinkStatus::Connected {
                            st.status = DeviceLinkStatus::Listening;
                            st.transport = Some(match mode {
                                ConnectionMode::UsbAdb => "usb".into(),
                                ConnectionMode::WifiLan => "wifi".into(),
                                ConnectionMode::Auto => "auto".into(),
                            });
                            st.last_error = None;
                            update_state(st, &state_tx, &event_tx);
                        }
                    }

                    DeviceCommand::PushFrame { png, page, theme, force } => {
                        let h = hash_bytes(&png);
                        if !force && *last_frame_hash.lock().await == Some(h) {
                            continue;
                        }
                        server.publish_frame(png, &page, &theme).await;
                        *last_frame_hash.lock().await = Some(h);

                        if state_tx.borrow().status == DeviceLinkStatus::Connected {
                            let now = chrono::Utc::now().timestamp();
                            let mut st = state_tx.borrow().clone();
                            st.last_push_at = Some(now);
                            st.last_error = None;
                            update_state(st, &state_tx, &event_tx);
                            let _ = event_tx.send(DeviceCallbackEvent::FramePushed { timestamp: now });
                        }
                    }

                    DeviceCommand::PushScene { json, layers, fingerprint } => {
                        server.publish_scene(json, layers, fingerprint).await;
                    }

                    DeviceCommand::PlayChime { kind, volume } => {
                        server.broadcast_chime(kind.as_str(), volume).await;
                    }

                    DeviceCommand::ShowPage(key) => {
                        server.broadcast_page(&key).await;
                    }

                    DeviceCommand::UpdateConfig(cfg) => {
                        server.update_config(cfg).await;
                    }

                    DeviceCommand::SealGiftCard { png, title, signature, audio, layers } => {
                        server.seal_gift_card(png, title, signature, audio, layers).await;
                        let mut st = state_tx.borrow().clone();
                        st.gift_sealed = true;
                        update_state(st, &state_tx, &event_tx);
                    }

                    DeviceCommand::RehearseGiftCard { png, title, signature, audio, layers } => {
                        server.rehearse_gift_card(png, title, signature, audio, layers).await;
                    }

                    DeviceCommand::ClearGiftCard => {
                        server.clear_gift_card().await;
                        let mut st = state_tx.borrow().clone();
                        st.gift_sealed = false;
                        update_state(st, &state_tx, &event_tx);
                    }

                    DeviceCommand::Disconnect => {
                        server.notify_sleep("manual_disconnect").await;
                        *last_frame_hash.lock().await = None;
                        let mut st = DeviceState::default();
                        st.status = DeviceLinkStatus::Listening;
                        st.transport = Some(match mode {
                            ConnectionMode::UsbAdb => "usb".into(),
                            ConnectionMode::WifiLan => "wifi".into(),
                            ConnectionMode::Auto => "auto".into(),
                        });
                        update_state(st, &state_tx, &event_tx);
                    }

                    DeviceCommand::Shutdown => {
                        tracing::info!("Notifying LX04 to enter calm standby clock before sleep/exit");
                        server.notify_sleep("mac_sleep").await;
                        let mut st = state_tx.borrow().clone();
                        st.status = DeviceLinkStatus::Disconnected;
                        st.last_error = None;
                        update_state(st, &state_tx, &event_tx);
                    }
                }
            }

            maybe_ev = inbound_rx.recv() => {
                let Some(ev) = maybe_ev else {
                    break;
                };
                match ev {
                    Lx04InboundEvent::ClientConnected(c) => {
                        tracing::info!(
                            "LX04 connected: id={} model={} transport={} ip={}",
                            c.device_id, c.model, c.transport, c.ip
                        );
                        *last_frame_hash.lock().await = None;
                        let st = DeviceState {
                            status: DeviceLinkStatus::Connected,
                            device_id: Some(c.device_id),
                            device_name: Some(c.model),
                            address: Some(c.ip),
                            transport: Some(c.transport),
                            app_version: Some(c.app_version),
                            wifi_rssi_dbm: c.wifi_rssi,
                            free_ram_mb: c.free_ram_mb,
                            brightness: c.brightness,
                            gift_sealed: c.gift_sealed,
                            last_push_at: Some(chrono::Utc::now().timestamp()),
                            last_error: None,
                            ..Default::default()
                        };
                        update_state(st, &state_tx, &event_tx);
                    }

                    Lx04InboundEvent::ClientTelemetry(c) => {
                        let mut st = state_tx.borrow().clone();
                        st.wifi_rssi_dbm = c.wifi_rssi.or(st.wifi_rssi_dbm);
                        st.free_ram_mb = c.free_ram_mb.or(st.free_ram_mb);
                        st.brightness = c.brightness.or(st.brightness);
                        st.gift_sealed = c.gift_sealed;
                        update_state(st, &state_tx, &event_tx);
                    }

                    Lx04InboundEvent::ClientDisconnected { device_id } => {
                        tracing::info!("LX04 disconnected: {}", device_id);
                        let mut st = DeviceState::default();
                        st.status = DeviceLinkStatus::Listening;
                        st.transport = Some(match mode {
                            ConnectionMode::UsbAdb => "usb".into(),
                            ConnectionMode::WifiLan => "wifi".into(),
                            ConnectionMode::Auto => "auto".into(),
                        });
                        update_state(st, &state_tx, &event_tx);
                    }

                    Lx04InboundEvent::TouchAction { action, value, .. } => {
                        let _ = event_tx.send(DeviceCallbackEvent::TouchAction { action, value });
                    }
                }
            }

            // Automatic USB ADB Reverse tunnel maintainer (for Office USB & Auto modes)
            _ = usb_watch.tick() => {
                if !matches!(mode, ConnectionMode::Auto | ConnectionMode::UsbAdb) {
                    continue;
                }
                let currently_usb = state_tx
                    .borrow()
                    .transport
                    .as_deref()
                    .map(|t| t == "usb")
                    .unwrap_or(false)
                    && state_tx.borrow().status == DeviceLinkStatus::Connected;
                if currently_usb {
                    continue;
                }

                let res_dir = resource_dir.clone();
                let pref = preferred_serial.clone();
                let port = server.sync_port();
                let auto_launch = usb_auto_launch;
                let prev_launched = last_launched_serial.clone();

                let tunnel_res = tokio::task::spawn_blocking(move || {
                    let serial = ensure_usb_reverse_tunnel(res_dir.as_deref(), pref.as_deref(), port)?;
                    if auto_launch && prev_launched.as_deref() != Some(serial.as_str()) {
                        let _ = wake_and_launch_app(res_dir.as_deref(), Some(&serial));
                    }
                    Ok::<String, anyhow::Error>(serial)
                })
                .await;

                match tunnel_res {
                    Ok(Ok(serial)) => {
                        last_launched_serial = Some(serial);
                    }
                    Ok(Err(err)) => {
                        let msg = err.to_string();
                        if msg.contains("等待授权") {
                            let mut st = state_tx.borrow().clone();
                            if st.status != DeviceLinkStatus::Connected {
                                st.last_error = Some(msg);
                                update_state(st, &state_tx, &event_tx);
                            }
                        } else {
                            last_launched_serial = None;
                        }
                    }
                    Err(_) => {}
                }
            }
        }
    }
}
