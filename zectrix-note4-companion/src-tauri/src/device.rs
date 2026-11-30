use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, watch, Mutex};
use zectrix_sdk::{
    ConnectionRequestListener, Device, DisconnectReason, Error as SdkError, Event as SdkEvent,
    ImageFormat, Key, KeyAction, OpenOptions,
};

use crate::models::{ConnectionMode, DeviceLinkStatus, DeviceState, EInkImageFormat};
use crate::sound::{synthesize_chime, ChimeKind};

#[cfg(feature = "direct-firmware")]
use crate::direct_transport::{connect_ble, connect_usb, DirectClient, DirectEvent};

const CLIENT_NAME: &str = "NOTE4 AI Companion";

#[derive(Debug, Clone)]
pub enum DeviceCommand {
    ConnectActive {
        ip: String,
    },
    StartPassiveListener,
    #[cfg(feature = "direct-firmware")]
    ConnectBle {
        device_id: Option<String>,
        pin: Option<String>,
    },
    #[cfg(feature = "direct-firmware")]
    ConnectUsb {
        port: Option<String>,
    },
    #[cfg(feature = "direct-firmware")]
    ConnectAutoDirect {
        ble_device_id: Option<String>,
        pin: Option<String>,
        usb_port: Option<String>,
    },
    #[cfg(feature = "direct-firmware")]
    SwitchOtaSlot,
    Disconnect,
    PushFrame {
        png: Vec<u8>,
        format: EInkImageFormat,
        force: bool,
    },
    PlayChime {
        kind: ChimeKind,
        volume: u8,
    },
    QueryStatus,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum DeviceCallbackEvent {
    StateChanged(DeviceState),
    KeyPressed { key: Key, action: KeyAction },
    FramePushed { timestamp: i64 },
}

pub struct DeviceManagerHandle {
    pub cmd_tx: mpsc::Sender<DeviceCommand>,
    pub state_rx: watch::Receiver<DeviceState>,
}

impl DeviceManagerHandle {
    pub fn current_state(&self) -> DeviceState {
        self.state_rx.borrow().clone()
    }

    pub async fn send(&self, cmd: DeviceCommand) {
        let _ = self.cmd_tx.send(cmd).await;
    }

    /// Sends Shutdown and waits (bounded) until the device loop reports Disconnected, so the
    /// process does not exit while `close()` is still releasing the NOTE4.
    pub async fn shutdown_and_wait(&self, timeout: std::time::Duration) {
        let mut rx = self.state_rx.clone();
        let _ = self.cmd_tx.send(DeviceCommand::Shutdown).await;
        let _ = tokio::time::timeout(timeout, async {
            loop {
                if rx.borrow_and_update().status == DeviceLinkStatus::Disconnected {
                    break;
                }
                if rx.changed().await.is_err() {
                    break;
                }
            }
        })
        .await;
    }

    /// Blocking-friendly shutdown helper for app exit & macOS sleep callbacks.
    pub fn request_shutdown_now(&self) {
        let _ = self.cmd_tx.try_send(DeviceCommand::Shutdown);
    }
}

pub fn spawn_device_manager(
    event_tx: mpsc::UnboundedSender<DeviceCallbackEvent>,
) -> DeviceManagerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<DeviceCommand>(64);
    let (state_tx, state_rx) = watch::channel(DeviceState::default());

    tauri::async_runtime::spawn(async move {
        run_device_loop(cmd_rx, state_tx, event_tx).await;
    });

    DeviceManagerHandle { cmd_tx, state_rx }
}

fn hash_frame(png: &[u8], format: EInkImageFormat) -> u64 {
    let mut hasher = DefaultHasher::new();
    png.hash(&mut hasher);
    format.hash(&mut hasher);
    hasher.finish()
}

enum ActiveLink {
    Lan(Arc<Device>),
    #[cfg(feature = "direct-firmware")]
    Direct(Arc<DirectClient>),
}

struct ActiveSession {
    link: ActiveLink,
    event_task: tokio::task::JoinHandle<()>,
    disconnect_rx: tokio::sync::oneshot::Receiver<DisconnectReason>,
}

#[cfg(feature = "direct-firmware")]
#[derive(Clone, Debug, Default)]
struct DirectTarget {
    ble_device_id: Option<String>,
    pin: Option<String>,
    usb_port: Option<String>,
}

async fn run_device_loop(
    mut cmd_rx: mpsc::Receiver<DeviceCommand>,
    state_tx: watch::Sender<DeviceState>,
    event_tx: mpsc::UnboundedSender<DeviceCallbackEvent>,
) {
    let mut session: Option<ActiveSession> = None;
    let mut listener: Option<ConnectionRequestListener> = None;
    let mut active_target_ip: Option<String> = None;
    #[cfg(feature = "direct-firmware")]
    let mut direct_target = DirectTarget::default();
    let mut mode = ConnectionMode::Active;
    let mut reconnect_backoff = Duration::from_secs(2);
    let mut reconnect_deadline: Option<Instant> = None;

    let last_frame_hash: Arc<Mutex<Option<u64>>> = Arc::new(Mutex::new(None));
    let mut pending_frame: Option<(Vec<u8>, EInkImageFormat, bool)> = None;
    let mut busy_retry_at: Option<Instant> = None;

    let mut status_interval = tokio::time::interval(Duration::from_secs(60));
    status_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let update_state = |state: DeviceState,
                        state_tx: &watch::Sender<DeviceState>,
                        event_tx: &mpsc::UnboundedSender<DeviceCallbackEvent>| {
        let _ = state_tx.send(state.clone());
        let _ = event_tx.send(DeviceCallbackEvent::StateChanged(state));
    };

    let close_current = |sess: Option<ActiveSession>, _send_sleep: bool| async move {
        if let Some(active) = sess {
            active.event_task.abort();
            match active.link {
                ActiveLink::Lan(dev) => {
                    let _ = dev.close().await;
                }
                #[cfg(feature = "direct-firmware")]
                ActiveLink::Direct(client) => {
                    if _send_sleep {
                        let _ = client.send_sleep_cover().await;
                    }
                    client.close().await;
                }
            }
        }
    };

    loop {
        let has_session = session.is_some();

        // Wait for next event: command, passive request, disconnect signal, status poll, or backoff timer
        tokio::select! {
            maybe_cmd = cmd_rx.recv() => {
                let Some(cmd) = maybe_cmd else {
                    close_current(session.take(), false).await;
                    break;
                };

                match cmd {
                    DeviceCommand::Shutdown => {
                        tracing::info!("Gracefully closing NOTE4 session before exit/sleep");
                        close_current(session.take(), true).await;
                        listener = None;
                        active_target_ip = None;
                        reconnect_deadline = None;
                        let mut st = state_tx.borrow().clone();
                        st.status = DeviceLinkStatus::Disconnected;
                        st.last_error = None;
                        update_state(st, &state_tx, &event_tx);
                        // Stay alive in case app resumes after sleep; caller can reconnect
                    }

                    DeviceCommand::Disconnect => {
                        close_current(session.take(), false).await;
                        listener = None;
                        active_target_ip = None;
                        reconnect_deadline = None;
                        *last_frame_hash.lock().await = None;
                        update_state(DeviceState::default(), &state_tx, &event_tx);
                    }

                    DeviceCommand::ConnectActive { ip } => {
                        let ip = ip.trim().to_string();
                        if ip.is_empty() {
                            let mut st = DeviceState::default();
                            st.status = DeviceLinkStatus::Error;
                            st.last_error = Some("请先填写 NOTE4 局域网 IP 地址".into());
                            update_state(st, &state_tx, &event_tx);
                            continue;
                        }

                        // Strict SDK rule: never scan/connect to unspecified devices; only explicit target
                        close_current(session.take(), false).await;
                        mode = ConnectionMode::Active;
                        active_target_ip = Some(ip.clone());
                        reconnect_deadline = None;
                        reconnect_backoff = Duration::from_secs(2);
                        *last_frame_hash.lock().await = None;

                        let mut st = DeviceState::default();
                        st.status = DeviceLinkStatus::Connecting;
                        st.address = Some(ip.clone());
                        st.transport = Some("wifi".into());
                        update_state(st, &state_tx, &event_tx);

                        match Device::open(OpenOptions {
                            target: Some(ip.clone()),
                            client_name: Some(CLIENT_NAME.into()),
                        }).await {
                            Ok(dev) => {
                                let dev = Arc::new(dev);
                                let mut connected_state = DeviceState {
                                    status: DeviceLinkStatus::Connected,
                                    device_id: Some(dev.summary.id.clone()),
                                    device_name: Some(dev.summary.name.clone()),
                                    address: Some(dev.summary.address.clone()),
                                    transport: Some("wifi".into()),
                                    ..Default::default()
                                };
                                if let Ok(ds) = dev.status().await {
                                    connected_state.battery_percent = ds.battery_percent;
                                    connected_state.charging = ds.charging;
                                    connected_state.wifi_rssi_dbm = ds.wifi_rssi_dbm;
                                }
                                update_state(connected_state, &state_tx, &event_tx);
                                session = Some(spawn_session_consumer(dev, event_tx.clone()));
                            }
                            Err(err) => {
                                tracing::warn!("Active connect to {} failed: {}", ip, err);
                                let mut st = DeviceState::default();
                                st.status = DeviceLinkStatus::Error;
                                st.address = Some(ip);
                                st.transport = Some("wifi".into());
                                st.last_error = Some(err.to_string());
                                update_state(st, &state_tx, &event_tx);
                            }
                        }
                    }

                    #[cfg(feature = "direct-firmware")]
                    DeviceCommand::ConnectBle { device_id, pin } => {
                        close_current(session.take(), false).await;
                        listener = None;
                        active_target_ip = None;
                        mode = ConnectionMode::BleDirect;
                        direct_target = DirectTarget {
                            ble_device_id: device_id.clone(),
                            pin: pin.clone(),
                            usb_port: None,
                        };
                        reconnect_deadline = None;
                        reconnect_backoff = Duration::from_secs(3);
                        *last_frame_hash.lock().await = None;

                        let mut st = DeviceState::default();
                        st.status = DeviceLinkStatus::Connecting;
                        st.transport = Some("ble".into());
                        st.address = device_id.clone();
                        update_state(st, &state_tx, &event_tx);

                        let (dev_tx, dev_rx) = mpsc::unbounded_channel();
                        match connect_ble(device_id.as_deref(), pin.as_deref(), CLIENT_NAME, dev_tx).await {
                            Ok((client, hello)) => {
                                let connected_state = DeviceState {
                                    status: DeviceLinkStatus::Connected,
                                    device_id: Some(hello.device_id),
                                    device_name: Some(client.display_name().to_string()),
                                    address: Some(client.address().to_string()),
                                    transport: Some("ble".into()),
                                    fw_version: Some(hello.fw_version),
                                    dual_boot_available: hello.dual_boot_available,
                                    active_ota_slot: Some(hello.active_ota_slot),
                                    battery_percent: Some(hello.battery_percent),
                                    charging: Some(hello.charging),
                                    ..Default::default()
                                };
                                update_state(connected_state, &state_tx, &event_tx);
                                session = Some(spawn_direct_consumer(client, dev_rx, event_tx.clone()));
                            }
                            Err(err) => {
                                let mut st = DeviceState::default();
                                st.status = DeviceLinkStatus::Error;
                                st.transport = Some("ble".into());
                                st.last_error = Some(err.to_string());
                                update_state(st, &state_tx, &event_tx);
                            }
                        }
                    }

                    #[cfg(feature = "direct-firmware")]
                    DeviceCommand::ConnectUsb { port } => {
                        close_current(session.take(), false).await;
                        listener = None;
                        active_target_ip = None;
                        mode = ConnectionMode::UsbDirect;
                        direct_target = DirectTarget {
                            ble_device_id: None,
                            pin: None,
                            usb_port: port.clone(),
                        };
                        reconnect_deadline = None;
                        reconnect_backoff = Duration::from_secs(3);
                        *last_frame_hash.lock().await = None;

                        let mut st = DeviceState::default();
                        st.status = DeviceLinkStatus::Connecting;
                        st.transport = Some("usb".into());
                        st.address = port.clone();
                        update_state(st, &state_tx, &event_tx);

                        let (dev_tx, dev_rx) = mpsc::unbounded_channel();
                        match connect_usb(port.as_deref(), CLIENT_NAME, dev_tx).await {
                            Ok((client, hello)) => {
                                let connected_state = DeviceState {
                                    status: DeviceLinkStatus::Connected,
                                    device_id: Some(hello.device_id),
                                    device_name: Some(client.display_name().to_string()),
                                    address: Some(client.address().to_string()),
                                    transport: Some("usb".into()),
                                    fw_version: Some(hello.fw_version),
                                    dual_boot_available: hello.dual_boot_available,
                                    active_ota_slot: Some(hello.active_ota_slot),
                                    battery_percent: Some(hello.battery_percent),
                                    charging: Some(hello.charging),
                                    ..Default::default()
                                };
                                update_state(connected_state, &state_tx, &event_tx);
                                session = Some(spawn_direct_consumer(client, dev_rx, event_tx.clone()));
                            }
                            Err(err) => {
                                let mut st = DeviceState::default();
                                st.status = DeviceLinkStatus::Error;
                                st.transport = Some("usb".into());
                                st.last_error = Some(err.to_string());
                                update_state(st, &state_tx, &event_tx);
                            }
                        }
                    }

                    #[cfg(feature = "direct-firmware")]
                    DeviceCommand::ConnectAutoDirect { ble_device_id, pin, usb_port } => {
                        close_current(session.take(), false).await;
                        listener = None;
                        active_target_ip = None;
                        mode = ConnectionMode::AutoDirect;
                        direct_target = DirectTarget {
                            ble_device_id: ble_device_id.clone(),
                            pin: pin.clone(),
                            usb_port: usb_port.clone(),
                        };
                        reconnect_deadline = None;
                        reconnect_backoff = Duration::from_secs(3);
                        *last_frame_hash.lock().await = None;

                        let mut st = DeviceState::default();
                        st.status = DeviceLinkStatus::Connecting;
                        st.transport = Some("auto".into());
                        update_state(st, &state_tx, &event_tx);

                        // Prefer USB-C if plugged in and answering HELLO; otherwise fall back to BLE 5.0.
                        let (usb_tx, usb_rx) = mpsc::unbounded_channel();
                        let usb_res = connect_usb(usb_port.as_deref(), CLIENT_NAME, usb_tx).await;
                        match usb_res {
                            Ok((client, hello)) => {
                                let connected_state = DeviceState {
                                    status: DeviceLinkStatus::Connected,
                                    device_id: Some(hello.device_id),
                                    device_name: Some(client.display_name().to_string()),
                                    address: Some(client.address().to_string()),
                                    transport: Some("usb".into()),
                                    fw_version: Some(hello.fw_version),
                                    dual_boot_available: hello.dual_boot_available,
                                    active_ota_slot: Some(hello.active_ota_slot),
                                    battery_percent: Some(hello.battery_percent),
                                    charging: Some(hello.charging),
                                    ..Default::default()
                                };
                                update_state(connected_state, &state_tx, &event_tx);
                                session = Some(spawn_direct_consumer(client, usb_rx, event_tx.clone()));
                            }
                            Err(_) => {
                                let (ble_tx, ble_rx) = mpsc::unbounded_channel();
                                match connect_ble(ble_device_id.as_deref(), pin.as_deref(), CLIENT_NAME, ble_tx).await {
                                    Ok((client, hello)) => {
                                        let connected_state = DeviceState {
                                            status: DeviceLinkStatus::Connected,
                                            device_id: Some(hello.device_id),
                                            device_name: Some(client.display_name().to_string()),
                                            address: Some(client.address().to_string()),
                                            transport: Some("ble".into()),
                                            fw_version: Some(hello.fw_version),
                                            dual_boot_available: hello.dual_boot_available,
                                            active_ota_slot: Some(hello.active_ota_slot),
                                            battery_percent: Some(hello.battery_percent),
                                            charging: Some(hello.charging),
                                            ..Default::default()
                                        };
                                        update_state(connected_state, &state_tx, &event_tx);
                                        session = Some(spawn_direct_consumer(client, ble_rx, event_tx.clone()));
                                    }
                                    Err(err) => {
                                        let mut st = DeviceState::default();
                                        st.status = DeviceLinkStatus::Error;
                                        st.transport = Some("ble".into());
                                        st.last_error = Some(err.to_string());
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                            }
                        }
                    }

                    #[cfg(feature = "direct-firmware")]
                    DeviceCommand::SwitchOtaSlot => {
                        if let Some(active) = &session {
                            if let ActiveLink::Direct(client) = &active.link {
                                match client.switch_ota_slot().await {
                                    Ok(slot) => {
                                        let mut st = state_tx.borrow().clone();
                                        st.status = DeviceLinkStatus::Disconnected;
                                        st.last_error = Some(format!(
                                            "已下发双系统切换指令，NOTE4 正在重启至 OTA 槽位 {}（原厂系统）",
                                            slot
                                        ));
                                        close_current(session.take(), false).await;
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                    Err(err) => {
                                        let mut st = state_tx.borrow().clone();
                                        st.last_error = Some(format!("双系统切换失败：{err}"));
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                            }
                        }
                    }

                    DeviceCommand::StartPassiveListener => {
                        mode = ConnectionMode::Passive;
                        active_target_ip = None;
                        reconnect_deadline = None;
                        if listener.is_none() {
                            match ConnectionRequestListener::bind().await {
                                Ok(l) => {
                                    listener = Some(l);
                                    if session.is_none() {
                                        let mut st = DeviceState::default();
                                        st.status = DeviceLinkStatus::Listening;
                                        st.transport = Some("wifi".into());
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                                Err(err) => {
                                    let mut st = state_tx.borrow().clone();
                                    st.status = DeviceLinkStatus::Error;
                                    st.last_error = Some(format!("监听 UDP 32343 失败：{err}"));
                                    update_state(st, &state_tx, &event_tx);
                                }
                            }
                        } else if session.is_none() {
                            let mut st = DeviceState::default();
                            st.status = DeviceLinkStatus::Listening;
                            st.transport = Some("wifi".into());
                            update_state(st, &state_tx, &event_tx);
                        }
                    }

                    DeviceCommand::PushFrame { png, format, force } => {
                        let Some(active) = &session else {
                            continue;
                        };
                        let frame_hash = hash_frame(&png, format);
                        if !force && *last_frame_hash.lock().await == Some(frame_hash) {
                            continue;
                        }
                        match &active.link {
                            ActiveLink::Lan(dev) => {
                                let sdk_fmt: ImageFormat = format.into();
                                match dev.show_with_format(&png, sdk_fmt).await {
                                    Ok(()) => {
                                        *last_frame_hash.lock().await = Some(frame_hash);
                                        pending_frame = None;
                                        busy_retry_at = None;
                                        let now = chrono::Utc::now().timestamp();
                                        let mut st = state_tx.borrow().clone();
                                        st.last_push_at = Some(now);
                                        st.last_error = None;
                                        update_state(st, &state_tx, &event_tx);
                                        let _ = event_tx.send(DeviceCallbackEvent::FramePushed { timestamp: now });
                                    }
                                    Err(SdkError::ResultUnknown) => {
                                        tracing::warn!("show_with_format returned ResultUnknown; refusing automatic resend");
                                        *last_frame_hash.lock().await = Some(frame_hash);
                                        pending_frame = None;
                                        let mut st = state_tx.borrow().clone();
                                        st.last_error = Some("设备显示回执未确认，已停止重复刷屏".into());
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                    Err(SdkError::Busy) => {
                                        tracing::info!("Device busy during show(); scheduling coalesced backoff");
                                        pending_frame = Some((png, format, force));
                                        busy_retry_at = Some(Instant::now() + Duration::from_secs(3));
                                    }
                                    Err(SdkError::Disconnected) => {
                                        tracing::warn!("Device disconnected while pushing frame");
                                        close_current(session.take(), false).await;
                                        handle_disconnect_state(
                                            mode,
                                            &active_target_ip,
                                            DisconnectReason::Network,
                                            &mut reconnect_deadline,
                                            &mut reconnect_backoff,
                                            &state_tx,
                                            &event_tx,
                                        );
                                    }
                                    Err(err) => {
                                        tracing::warn!("show_with_format error: {}", err);
                                        let mut st = state_tx.borrow().clone();
                                        st.last_error = Some(err.to_string());
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                            }
                            #[cfg(feature = "direct-firmware")]
                            ActiveLink::Direct(client) => {
                                match client.push_frame(&png, format).await {
                                    Ok(()) => {
                                        *last_frame_hash.lock().await = Some(frame_hash);
                                        pending_frame = None;
                                        busy_retry_at = None;
                                        let now = chrono::Utc::now().timestamp();
                                        let mut st = state_tx.borrow().clone();
                                        st.last_push_at = Some(now);
                                        st.last_error = None;
                                        update_state(st, &state_tx, &event_tx);
                                        let _ = event_tx.send(DeviceCallbackEvent::FramePushed { timestamp: now });
                                    }
                                    Err(err) => {
                                        tracing::warn!("Direct push_frame error: {}", err);
                                        let mut st = state_tx.borrow().clone();
                                        st.last_error = Some(err.to_string());
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                            }
                        }
                    }

                    DeviceCommand::PlayChime { kind, volume } => {
                        let Some(active) = &session else {
                            continue;
                        };
                        let vol = volume.min(100);
                        match &active.link {
                            ActiveLink::Lan(dev) => {
                                let clip = synthesize_chime(kind);
                                let dev = dev.clone();
                                tokio::spawn(async move {
                                    if let Err(err) = dev.play(&clip, vol).await {
                                        tracing::debug!("Audio play skipped/ended with error: {}", err);
                                    }
                                });
                            }
                            #[cfg(feature = "direct-firmware")]
                            ActiveLink::Direct(client) => {
                                let code = match kind {
                                    ChimeKind::Done => 1,
                                    ChimeKind::Error => 2,
                                    ChimeKind::Waiting => 3,
                                };
                                let client = client.clone();
                                tokio::spawn(async move {
                                    let _ = client.play_chime(code, vol).await;
                                });
                            }
                        }
                    }

                    DeviceCommand::QueryStatus => {
                        if let Some(active) = &session {
                            match &active.link {
                                ActiveLink::Lan(dev) => {
                                    if let Ok(ds) = dev.status().await {
                                        let mut st = state_tx.borrow().clone();
                                        st.battery_percent = ds.battery_percent;
                                        st.charging = ds.charging;
                                        st.wifi_rssi_dbm = ds.wifi_rssi_dbm;
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                                #[cfg(feature = "direct-firmware")]
                                ActiveLink::Direct(client) => {
                                    if let Ok(ds) = client.query_status().await {
                                        let mut st = state_tx.borrow().clone();
                                        st.battery_percent = Some(ds.battery_percent);
                                        st.charging = Some(ds.charging);
                                        st.wifi_rssi_dbm = if ds.rssi_dbm != 0 { Some(ds.rssi_dbm) } else { None };
                                        update_state(st, &state_tx, &event_tx);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Passive connection request listener (UDP 32343)
            req = async {
                match listener.as_mut() {
                    Some(l) => l.next_request().await,
                    None => std::future::pending().await,
                }
            } => {
                match req {
                    Ok(request) => {
                        if has_session {
                            // SDK rule: actively drain and discard requests while already connected
                            tracing::debug!("Ignoring passive request from {} while connected", request.address);
                        } else {
                            tracing::info!("Accepting passive NOTE4 connection request from {}", request.address);
                            let mut st = DeviceState::default();
                            st.status = DeviceLinkStatus::Connecting;
                            st.address = Some(request.address.to_string());
                            update_state(st, &state_tx, &event_tx);

                            match request.accept(CLIENT_NAME).await {
                                Ok(dev) => {
                                    let dev = Arc::new(dev);
                                    *last_frame_hash.lock().await = None;
                                    let mut connected_state = DeviceState {
                                        status: DeviceLinkStatus::Connected,
                                        device_id: Some(dev.summary.id.clone()),
                                        device_name: Some(dev.summary.name.clone()),
                                        address: Some(dev.summary.address.clone()),
                                        transport: Some("wifi".into()),
                                        ..Default::default()
                                    };
                                    if let Ok(ds) = dev.status().await {
                                        connected_state.battery_percent = ds.battery_percent;
                                        connected_state.charging = ds.charging;
                                        connected_state.wifi_rssi_dbm = ds.wifi_rssi_dbm;
                                    }
                                    update_state(connected_state, &state_tx, &event_tx);
                                    session = Some(spawn_session_consumer(dev, event_tx.clone()));
                                }
                                Err(err) => {
                                    tracing::warn!("Passive accept failed: {}", err);
                                    let mut st = DeviceState::default();
                                    st.status = DeviceLinkStatus::Listening;
                                    st.transport = Some("wifi".into());
                                    st.last_error = Some(format!("接入失败，继续监听：{err}"));
                                    update_state(st, &state_tx, &event_tx);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        tracing::warn!("Passive listener error: {}", err);
                    }
                }
            }

            // Active session unexpected disconnect notification
            disconnect_reason = async {
                match session.as_mut() {
                    Some(active) => (&mut active.disconnect_rx).await.ok(),
                    None => std::future::pending().await,
                }
            } => {
                let reason = disconnect_reason.unwrap_or(DisconnectReason::Network);
                tracing::info!("NOTE4 session ended with reason: {:?}", reason);
                close_current(session.take(), false).await;
                *last_frame_hash.lock().await = None;
                handle_disconnect_state(
                    mode,
                    &active_target_ip,
                    reason,
                    &mut reconnect_deadline,
                    &mut reconnect_backoff,
                    &state_tx,
                    &event_tx,
                );
            }

            // Periodic on-demand telemetry polling (60s >= 30s SDK minimum)
            _ = status_interval.tick(), if has_session => {
                if let Some(active) = &session {
                    match &active.link {
                        ActiveLink::Lan(dev) => {
                            if let Ok(ds) = dev.status().await {
                                let mut st = state_tx.borrow().clone();
                                st.battery_percent = ds.battery_percent;
                                st.charging = ds.charging;
                                st.wifi_rssi_dbm = ds.wifi_rssi_dbm;
                                update_state(st, &state_tx, &event_tx);
                            }
                        }
                        #[cfg(feature = "direct-firmware")]
                        ActiveLink::Direct(client) => {
                            if let Ok(ds) = client.query_status().await {
                                let mut st = state_tx.borrow().clone();
                                st.battery_percent = Some(ds.battery_percent);
                                st.charging = Some(ds.charging);
                                st.wifi_rssi_dbm = if ds.rssi_dbm != 0 { Some(ds.rssi_dbm) } else { None };
                                update_state(st, &state_tx, &event_tx);
                            }
                        }
                    }
                }
            }

            // Busy frame coalesced retry timer
            _ = async {
                match busy_retry_at {
                    Some(deadline) => tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await,
                    None => std::future::pending().await,
                }
            } => {
                busy_retry_at = None;
                if let (Some(active), Some((png, format, _force))) = (&session, pending_frame.take()) {
                    let frame_hash = hash_frame(&png, format);
                    #[allow(irrefutable_let_patterns)]
                    if let ActiveLink::Lan(dev) = &active.link {
                        match dev.show_with_format(&png, format.into()).await {
                            Ok(()) => {
                                *last_frame_hash.lock().await = Some(frame_hash);
                                let now = chrono::Utc::now().timestamp();
                                let mut st = state_tx.borrow().clone();
                                st.last_push_at = Some(now);
                                st.last_error = None;
                                update_state(st, &state_tx, &event_tx);
                                let _ = event_tx.send(DeviceCallbackEvent::FramePushed { timestamp: now });
                            }
                            Err(SdkError::Busy) => {
                                // Back off once more
                                pending_frame = Some((png, format, false));
                                busy_retry_at = Some(Instant::now() + Duration::from_secs(5));
                            }
                            Err(SdkError::ResultUnknown) => {
                                *last_frame_hash.lock().await = Some(frame_hash);
                            }
                            Err(_) => {}
                        }
                    }
                }
            }

            // Exponential backoff reconnect timer
            _ = async {
                match reconnect_deadline {
                    Some(deadline) if !has_session => {
                        tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await
                    }
                    _ => std::future::pending().await,
                }
            } => {
                reconnect_deadline = None;
                match mode {
                    ConnectionMode::Active => {
                        if let Some(ip) = active_target_ip.clone() {
                            tracing::info!("Attempting exponential-backoff reconnect to {}", ip);
                            match Device::open(OpenOptions {
                                target: Some(ip.clone()),
                                client_name: Some(CLIENT_NAME.into()),
                            }).await {
                                Ok(dev) => {
                                    let dev = Arc::new(dev);
                                    reconnect_backoff = Duration::from_secs(2);
                                    *last_frame_hash.lock().await = None;
                                    let mut connected_state = DeviceState {
                                        status: DeviceLinkStatus::Connected,
                                        device_id: Some(dev.summary.id.clone()),
                                        device_name: Some(dev.summary.name.clone()),
                                        address: Some(dev.summary.address.clone()),
                                        transport: Some("wifi".into()),
                                        ..Default::default()
                                    };
                                    if let Ok(ds) = dev.status().await {
                                        connected_state.battery_percent = ds.battery_percent;
                                        connected_state.charging = ds.charging;
                                        connected_state.wifi_rssi_dbm = ds.wifi_rssi_dbm;
                                    }
                                    update_state(connected_state, &state_tx, &event_tx);
                                    session = Some(spawn_session_consumer(dev, event_tx.clone()));
                                }
                                Err(err) => {
                                    let delay = if matches!(err, SdkError::Busy) {
                                        Duration::from_secs(30)
                                    } else {
                                        reconnect_backoff
                                    };
                                    reconnect_backoff = (reconnect_backoff * 2).min(Duration::from_secs(30));
                                    reconnect_deadline = Some(Instant::now() + delay);
                                    let mut st = state_tx.borrow().clone();
                                    st.status = DeviceLinkStatus::Reconnecting;
                                    st.last_error = Some(format!("重连等待中（{}s）：{}", delay.as_secs(), err));
                                    update_state(st, &state_tx, &event_tx);
                                }
                            }
                        }
                    }
                    #[cfg(feature = "direct-firmware")]
                    ConnectionMode::BleDirect | ConnectionMode::UsbDirect | ConnectionMode::AutoDirect => {
                        let attempt = match mode {
                            ConnectionMode::UsbDirect => {
                                let (tx, rx) = mpsc::unbounded_channel();
                                connect_usb(direct_target.usb_port.as_deref(), CLIENT_NAME, tx)
                                    .await
                                    .map(|(c, h)| (c, h, rx, "usb"))
                            }
                            ConnectionMode::BleDirect => {
                                let (tx, rx) = mpsc::unbounded_channel();
                                connect_ble(
                                    direct_target.ble_device_id.as_deref(),
                                    direct_target.pin.as_deref(),
                                    CLIENT_NAME,
                                    tx,
                                )
                                .await
                                .map(|(c, h)| (c, h, rx, "ble"))
                            }
                            _ => {
                                let (utx, urx) = mpsc::unbounded_channel();
                                match connect_usb(direct_target.usb_port.as_deref(), CLIENT_NAME, utx).await {
                                    Ok((c, h)) => Ok((c, h, urx, "usb")),
                                    Err(_) => {
                                        let (btx, brx) = mpsc::unbounded_channel();
                                        connect_ble(
                                            direct_target.ble_device_id.as_deref(),
                                            direct_target.pin.as_deref(),
                                            CLIENT_NAME,
                                            btx,
                                        )
                                        .await
                                        .map(|(c, h)| (c, h, brx, "ble"))
                                    }
                                }
                            }
                        };
                        match attempt {
                            Ok((client, hello, rx, transport)) => {
                                reconnect_backoff = Duration::from_secs(3);
                                *last_frame_hash.lock().await = None;
                                let connected_state = DeviceState {
                                    status: DeviceLinkStatus::Connected,
                                    device_id: Some(hello.device_id),
                                    device_name: Some(client.display_name().to_string()),
                                    address: Some(client.address().to_string()),
                                    transport: Some(transport.into()),
                                    fw_version: Some(hello.fw_version),
                                    dual_boot_available: hello.dual_boot_available,
                                    active_ota_slot: Some(hello.active_ota_slot),
                                    battery_percent: Some(hello.battery_percent),
                                    charging: Some(hello.charging),
                                    ..Default::default()
                                };
                                update_state(connected_state, &state_tx, &event_tx);
                                session = Some(spawn_direct_consumer(client, rx, event_tx.clone()));
                            }
                            Err(err) => {
                                let delay = reconnect_backoff;
                                reconnect_backoff = (reconnect_backoff * 2).min(Duration::from_secs(30));
                                reconnect_deadline = Some(Instant::now() + delay);
                                let mut st = state_tx.borrow().clone();
                                st.status = DeviceLinkStatus::Reconnecting;
                                st.last_error = Some(format!("直连重连中（{}s）：{}", delay.as_secs(), err));
                                update_state(st, &state_tx, &event_tx);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn spawn_session_consumer(
    device: Arc<Device>,
    event_tx: mpsc::UnboundedSender<DeviceCallbackEvent>,
) -> ActiveSession {
    let (disconnect_tx, disconnect_rx) = tokio::sync::oneshot::channel();
    let dev_clone = device.clone();
    let event_task = tokio::spawn(async move {
        let mut disconnect_tx = Some(disconnect_tx);
        loop {
            match dev_clone.next_event().await {
                Ok(Some(SdkEvent::Key { key, action })) => {
                    let _ = event_tx.send(DeviceCallbackEvent::KeyPressed { key, action });
                }
                Ok(Some(SdkEvent::RecordingStarted)) => {
                    tracing::debug!("Device recording started (ignored by companion)");
                }
                Ok(Some(SdkEvent::RecordingFinished { .. })) => {
                    tracing::debug!("Device recording finished (consumed)");
                }
                Ok(Some(SdkEvent::Disconnected { reason })) => {
                    if let Some(tx) = disconnect_tx.take() {
                        let _ = tx.send(reason);
                    }
                    break;
                }
                Ok(None) => {
                    if let Some(tx) = disconnect_tx.take() {
                        let _ = tx.send(DisconnectReason::Closed);
                    }
                    break;
                }
                Err(err) => {
                    tracing::warn!("Device next_event error: {}", err);
                    if let Some(tx) = disconnect_tx.take() {
                        let _ = tx.send(DisconnectReason::Network);
                    }
                    break;
                }
            }
        }
    });

    ActiveSession {
        link: ActiveLink::Lan(device),
        event_task,
        disconnect_rx,
    }
}

#[cfg(feature = "direct-firmware")]
fn spawn_direct_consumer(
    client: Arc<DirectClient>,
    mut rx: mpsc::UnboundedReceiver<DirectEvent>,
    event_tx: mpsc::UnboundedSender<DeviceCallbackEvent>,
) -> ActiveSession {
    let (disconnect_tx, disconnect_rx) = tokio::sync::oneshot::channel();
    let event_task = tokio::spawn(async move {
        let mut disconnect_tx = Some(disconnect_tx);
        while let Some(ev) = rx.recv().await {
            match ev {
                DirectEvent::KeyPressed { key, action } => {
                    let _ = event_tx.send(DeviceCallbackEvent::KeyPressed { key, action });
                }
                DirectEvent::Disconnected(msg) => {
                    tracing::info!("Direct link disconnected: {}", msg);
                    if let Some(tx) = disconnect_tx.take() {
                        let _ = tx.send(DisconnectReason::Network);
                    }
                    break;
                }
            }
        }
        if let Some(tx) = disconnect_tx.take() {
            let _ = tx.send(DisconnectReason::Network);
        }
    });

    ActiveSession {
        link: ActiveLink::Direct(client),
        event_task,
        disconnect_rx,
    }
}

fn handle_disconnect_state(
    mode: ConnectionMode,
    active_target_ip: &Option<String>,
    reason: DisconnectReason,
    reconnect_deadline: &mut Option<Instant>,
    reconnect_backoff: &mut Duration,
    state_tx: &watch::Sender<DeviceState>,
    event_tx: &mpsc::UnboundedSender<DeviceCallbackEvent>,
) {
    let mut st = state_tx.borrow().clone();
    match mode {
        ConnectionMode::Passive => {
            st.status = DeviceLinkStatus::Listening;
            st.last_error = None;
            *reconnect_deadline = None;
        }
        ConnectionMode::Active => {
            if matches!(reason, DisconnectReason::DeviceExit | DisconnectReason::Closed) {
                st.status = DeviceLinkStatus::Disconnected;
                st.last_error = Some("设备端已主动退出远程会话".into());
                *reconnect_deadline = None;
            } else if active_target_ip.is_some() {
                st.status = DeviceLinkStatus::Reconnecting;
                st.last_error = Some(format!(
                    "连接断开 ({:?})，{}s 后自动重连",
                    reason,
                    reconnect_backoff.as_secs()
                ));
                *reconnect_deadline = Some(Instant::now() + *reconnect_backoff);
                *reconnect_backoff = (*reconnect_backoff * 2).min(Duration::from_secs(30));
            } else {
                st.status = DeviceLinkStatus::Disconnected;
            }
        }
        ConnectionMode::AutoDirect | ConnectionMode::BleDirect | ConnectionMode::UsbDirect => {
            st.status = DeviceLinkStatus::Reconnecting;
            st.last_error = Some(format!(
                "直连断开，{}s 后自动重连",
                reconnect_backoff.as_secs()
            ));
            *reconnect_deadline = Some(Instant::now() + *reconnect_backoff);
            *reconnect_backoff = (*reconnect_backoff * 2).min(Duration::from_secs(30));
        }
    }
    let _ = state_tx.send(st.clone());
    let _ = event_tx.send(DeviceCallbackEvent::StateChanged(st));
}
