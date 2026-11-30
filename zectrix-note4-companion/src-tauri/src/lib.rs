pub mod cindy_watcher;
pub mod codex_watcher;
pub mod device;
#[cfg(feature = "direct-firmware")]
pub mod direct_protocol;
#[cfg(feature = "direct-firmware")]
pub mod direct_transport;
pub mod events_server;
#[cfg(feature = "direct-firmware")]
pub mod firmware_tools;
pub mod gallery;
pub mod hooks;
pub mod models;
#[cfg(feature = "direct-firmware")]
pub mod partition_table;
pub mod quota;
pub mod renderer;
pub mod sleep_monitor;
pub mod sound;

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, Runtime, State, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt as _;
use tokio::sync::{mpsc, RwLock};
use zectrix_sdk::{Key, KeyAction};

use crate::cindy_watcher::CindySessionWatcher;
use crate::codex_watcher::CodexSessionWatcher;
use crate::device::{spawn_device_manager, DeviceCallbackEvent, DeviceCommand, DeviceManagerHandle};
use crate::events_server::{is_pid_alive, spawn_event_server, IncomingAgentEvent};
use crate::gallery::GalleryStore;
use crate::hooks::{inspect_hooks, install_all_hooks, uninstall_all_hooks, HookPaths};
use crate::models::{
    AgentStatus, AgentTask, AppSnapshot, ConnectionMode, DeviceLinkStatus, DeviceState, EInkTheme,
    GalleryFit, GalleryFrame, GalleryItemView, GalleryTone, GiftCardConfig, GiftCardFrame,
    HookStatusReport, PageKind, ProviderQuota, QuotaWindow, RenderContext, Settings,
    DEFAULT_EVENT_PORT,
};
use crate::quota::{filter_active_quotas, QuotaRegistry};
use crate::renderer::{png_to_base64, EInkRenderer};
use crate::sound::{is_in_dnd, ChimeKind};

pub struct CoreState {
    pub settings: Settings,
    pub current_page: PageKind,
    pub anim_frame: usize,
    pub tasks: Vec<AgentTask>,
    pub quotas: Vec<ProviderQuota>,
    pub demo_tasks: Option<Vec<AgentTask>>,
    pub demo_quotas: Option<Vec<ProviderQuota>>,
    pub last_preview_png: Vec<u8>,
    pub last_updated: i64,
    pub hook_port: u16,
}

pub struct AppController {
    pub core: RwLock<CoreState>,
    pub device: DeviceManagerHandle,
    pub renderer: Arc<EInkRenderer>,
    pub gallery: Arc<GalleryStore>,
    pub quota_registry: Arc<QuotaRegistry>,
    pub render_trigger_tx: mpsc::UnboundedSender<bool>,
}

impl AppController {
    pub async fn build_render_context(&self) -> RenderContext {
        let core = self.core.read().await;
        let device = self.device.current_state();
        let demo_mode = core.demo_tasks.is_some() || core.demo_quotas.is_some();
        let tasks = core
            .demo_tasks
            .clone()
            .unwrap_or_else(|| core.tasks.clone());
        let active_quotas = if let Some(dq) = &core.demo_quotas {
            dq.clone()
        } else {
            filter_active_quotas(&core.quotas, &core.settings)
        };

        RenderContext {
            page: core.current_page,
            theme: core.settings.theme,
            anim_frame: core.anim_frame,
            now_ts: Utc::now().timestamp(),
            device,
            tasks,
            active_quotas,
            gift_card: core.settings.gift_card.clone(),
            demo_mode,
        }
    }

    pub async fn render_and_push(&self, force_push: bool) -> anyhow::Result<Vec<u8>> {
        let ctx = self.build_render_context().await;
        let (active_gallery_id, format) = {
            let core = self.core.read().await;
            (
                core.settings.gallery.active_item_id.clone(),
                core.settings.image_format,
            )
        };
        let renderer = self.renderer.clone();
        let gallery = self.gallery.clone();

        let (png, preview) = tokio::task::spawn_blocking(move || {
            let render = || {
                if ctx.page == PageKind::Gallery {
                    let target_id = active_gallery_id.or_else(|| {
                        gallery.load_items().into_iter().next().map(|it| it.id)
                    });
                    if let Some(id) = target_id {
                        if let Ok((item, bytes)) = gallery.load_image_bytes(&id) {
                            return crate::renderer::gallery::render_gallery_png(
                                &renderer,
                                &bytes,
                                item.fit,
                                item.tone,
                                item.frame,
                                &item.caption,
                            );
                        }
                    }
                }
                renderer.render_png(&ctx)
            };
            let png = render()?;
            let preview = zectrix_sdk::preview_png(&png, format.into(), None)?;
            Ok::<_, anyhow::Error>((png, preview))
        })
        .await??;

        {
            let mut core = self.core.write().await;
            if core.settings.image_format != format {
                // A newer gray-depth selection is already being rendered.
                return Ok(png);
            }
            core.last_preview_png = preview;
            core.last_updated = Utc::now().timestamp();
        }

        self.device
            .send(DeviceCommand::PushFrame {
                png: png.clone(),
                format,
                force: force_push,
            })
            .await;

        Ok(png)
    }

    pub async fn snapshot(&self) -> AppSnapshot {
        let mut core = self.core.write().await;
        if core.last_preview_png.is_empty() {
            drop(core);
            let _ = self.render_and_push(false).await;
            core = self.core.write().await;
        }
        let device = self.device.current_state();
        let demo_active = core.demo_tasks.is_some() || core.demo_quotas.is_some();
        let tasks = core
            .demo_tasks
            .clone()
            .unwrap_or_else(|| core.tasks.clone());
        let active_quota_count = if let Some(dq) = &core.demo_quotas {
            dq.len()
        } else {
            filter_active_quotas(&core.quotas, &core.settings).len()
        };
        let gallery_count = self.gallery.load_items().len();

        #[cfg(feature = "direct-firmware")]
        let edition = "direct".to_string();
        #[cfg(not(feature = "direct-firmware"))]
        let edition = "stock".to_string();

        AppSnapshot {
            edition,
            settings: core.settings.clone(),
            device,
            current_page: core.current_page,
            tasks,
            quotas: core.quotas.clone(),
            active_quota_count,
            preview_png_base64: png_to_base64(&core.last_preview_png),
            demo_active,
            hook_port: core.hook_port,
            last_updated: core.last_updated,
            gallery_count,
        }
    }

    pub async fn refresh_quotas(&self) {
        let reg = self.quota_registry.clone();
        if let Ok(fresh) = tokio::task::spawn_blocking(move || reg.probe_all()).await {
            let mut core = self.core.write().await;
            core.quotas = fresh;
            core.last_updated = Utc::now().timestamp();
        }
    }

    pub async fn ingest_agent_event(&self, ev: IncomingAgentEvent, source: &str) {
        let new_status = ev.resolved_status();
        let now = ev.timestamp.unwrap_or_else(|| Utc::now().timestamp());
        let workspace = ev
            .workspace
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "workspace".into());
        let title = ev
            .title
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| workspace.clone());
        let id = ev
            .session_id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-{}", ev.agent.to_lowercase(), workspace));

        let (chime_to_play, sound_vol) = {
            let mut core = self.core.write().await;
            let prev_status = core.tasks.iter().find(|t| t.id == id).map(|t| t.status);

            if let Some(pos) = core.tasks.iter().position(|t| t.id == id) {
                let mut task = core.tasks.remove(pos);
                // A finished session that starts working again is a new turn: restart the
                // elapsed-time clock instead of counting from the very first turn.
                if task.status.is_terminal() && !new_status.is_terminal() {
                    task.started_at = now;
                }
                task.status = new_status;
                task.title = title;
                task.workspace = workspace;
                if let Some(d) = ev.detail {
                    task.detail = d;
                }
                task.updated_at = now;
                if ev.pid.is_some() {
                    task.pid = ev.pid;
                }
                if new_status.is_terminal() {
                    task.finished_at = Some(now);
                    task.acknowledged = false;
                } else {
                    task.finished_at = None;
                }
                core.tasks.insert(0, task);
            } else {
                core.tasks.insert(
                    0,
                    AgentTask {
                        id,
                        agent: ev.agent,
                        workspace,
                        title,
                        detail: ev.detail.unwrap_or_default(),
                        status: new_status,
                        started_at: now,
                        updated_at: now,
                        finished_at: if new_status.is_terminal() {
                            Some(now)
                        } else {
                            None
                        },
                        acknowledged: false,
                        pid: ev.pid,
                        source: source.into(),
                    },
                );
            }
            core.tasks.truncate(30);

            // Replayed history (e.g. the Codex session watcher seeding recent sessions on
            // launch) must not trigger a burst of chimes; only ring for fresh transitions.
            let is_fresh_event = Utc::now().timestamp().saturating_sub(now) < 120;

            // Smart yield: if NOTE4 is displaying the Photo/Diagram Gallery and a fresh Agent
            // event arrives, switch to Overview so the user never misses Working/Waiting/Done!
            if is_fresh_event
                && core.current_page == PageKind::Gallery
                && core.settings.gallery.yield_to_agent
                && matches!(
                    new_status,
                    AgentStatus::Working | AgentStatus::Waiting | AgentStatus::Done
                )
            {
                core.current_page = PageKind::Overview;
            }

            let chime = if is_fresh_event
                && core.settings.sound_enabled
                && !is_in_dnd(&core.settings)
            {
                ChimeKind::from_transition(prev_status, new_status)
            } else {
                None
            };
            (chime, core.settings.sound_volume)
        };

        if let Some(kind) = chime_to_play {
            self.device
                .send(DeviceCommand::PlayChime {
                    kind,
                    volume: sound_vol,
                })
                .await;
        }

        let _ = self.render_trigger_tx.send(false);
    }

    pub async fn acknowledge_and_refresh(&self) {
        let on_gallery = self.core.read().await.current_page == PageKind::Gallery;
        if on_gallery {
            // Confirm key on the Gallery page steps to the next saved photo/diagram!
            let current_id = self.core.read().await.settings.gallery.active_item_id.clone();
            if let Some(next_id) = self.gallery.step_active_id(current_id.as_deref(), 1) {
                let mut core = self.core.write().await;
                core.settings.gallery.active_item_id = Some(next_id);
                let _ = core.settings.save();
            }
            let _ = self.render_and_push(true).await;
            return;
        }
        {
            let mut core = self.core.write().await;
            for task in &mut core.tasks {
                if task.status == AgentStatus::Done {
                    task.acknowledged = true;
                }
            }
            if let Some(demo) = &mut core.demo_tasks {
                for task in demo {
                    if task.status == AgentStatus::Done {
                        task.acknowledged = true;
                    }
                }
            }
        }
        self.refresh_quotas().await;
        self.device.send(DeviceCommand::QueryStatus).await;
        let _ = self.render_and_push(true).await;
    }

    /// Re-establishes the saved connection (startup auto-connect and wake from sleep).
    pub async fn reconnect_from_settings(&self) {
        let (auto, mode, ip, ble_id, ble_pin, usb_port) = {
            let core = self.core.read().await;
            (
                core.settings.auto_connect,
                core.settings.connection_mode,
                core.settings.device_ip.clone(),
                core.settings.ble_device_id.clone(),
                core.settings.ble_pairing_pin.clone(),
                core.settings.usb_port.clone(),
            )
        };
        let _ = (&ble_id, &ble_pin, &usb_port);
        if !auto || self.device.current_state().status == DeviceLinkStatus::Connected {
            return;
        }
        match mode {
            ConnectionMode::Active if !ip.trim().is_empty() => {
                self.device.send(DeviceCommand::ConnectActive { ip }).await;
            }
            ConnectionMode::Passive => {
                self.device.send(DeviceCommand::StartPassiveListener).await;
            }
            #[cfg(feature = "direct-firmware")]
            ConnectionMode::BleDirect => {
                self.device
                    .send(DeviceCommand::ConnectBle {
                        device_id: (!ble_id.trim().is_empty()).then_some(ble_id),
                        pin: (!ble_pin.trim().is_empty()).then_some(ble_pin),
                    })
                    .await;
            }
            #[cfg(feature = "direct-firmware")]
            ConnectionMode::UsbDirect => {
                self.device
                    .send(DeviceCommand::ConnectUsb {
                        port: (!usb_port.trim().is_empty()).then_some(usb_port),
                    })
                    .await;
            }
            #[cfg(feature = "direct-firmware")]
            ConnectionMode::AutoDirect => {
                self.device
                    .send(DeviceCommand::ConnectAutoDirect {
                        ble_device_id: (!ble_id.trim().is_empty()).then_some(ble_id),
                        pin: (!ble_pin.trim().is_empty()).then_some(ble_pin),
                        usb_port: (!usb_port.trim().is_empty()).then_some(usb_port),
                    })
                    .await;
            }
            _ => {}
        }
    }

    /// A manual disconnect must stick: otherwise the next launch or wake reconnects.
    pub async fn forget_auto_connect(&self) {
        let mut core = self.core.write().await;
        if core.settings.auto_connect {
            core.settings.auto_connect = false;
            let _ = core.settings.save();
        }
    }

    pub async fn sweep_stale_working_tasks(&self) -> bool {
        let now = Utc::now().timestamp();
        let mut changed = false;
        let mut core = self.core.write().await;
        for task in &mut core.tasks {
            if task.status == AgentStatus::Working && now.saturating_sub(task.updated_at) > 30 * 60 {
                let alive = task.pid.map(is_pid_alive).unwrap_or(false);
                if !alive {
                    task.status = AgentStatus::Idle;
                    task.detail = "超30分钟无事件且进程已退出，已回落待机".into();
                    task.finished_at = Some(now);
                    changed = true;
                }
            }
        }
        changed
    }
}

fn emit_state_update<R: Runtime>(app: &AppHandle<R>, controller: Arc<AppController>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let snap = controller.snapshot().await;
        let _ = app.emit("state-updated", &snap);
    });
}

// ---------------------------------------------------------------------------
// Tauri IPC Commands
// ---------------------------------------------------------------------------

#[tauri::command]
async fn get_snapshot(ctrl: State<'_, Arc<AppController>>) -> Result<AppSnapshot, String> {
    Ok(ctrl.snapshot().await)
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    settings: Settings,
) -> Result<AppSnapshot, String> {
    let autostart_desired = settings.launch_at_login;
    settings.save().map_err(|e| e.to_string())?;
    {
        let mut core = ctrl.core.write().await;
        core.settings = settings;
    }

    // Apply macOS Launch at Login safely (ignore errors in unsigned dev mode)
    let autostart_mgr = app.autolaunch();
    if autostart_desired {
        let _ = autostart_mgr.enable();
    } else {
        let _ = autostart_mgr.disable();
    }

    let _ = ctrl.render_and_push(false).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn connect_device(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    ip: String,
    mode: ConnectionMode,
) -> Result<AppSnapshot, String> {
    {
        let mut core = ctrl.core.write().await;
        core.settings.device_ip = ip.trim().to_string();
        core.settings.connection_mode = mode;
        core.settings.auto_connect = true;
        let _ = core.settings.save();
    }
    match mode {
        ConnectionMode::Active => {
            ctrl.device
                .send(DeviceCommand::ConnectActive { ip })
                .await;
        }
        ConnectionMode::Passive => {
            ctrl.device.send(DeviceCommand::StartPassiveListener).await;
        }
        #[cfg(feature = "direct-firmware")]
        ConnectionMode::BleDirect | ConnectionMode::UsbDirect | ConnectionMode::AutoDirect => {
            let (ble_id, ble_pin, usb_port) = {
                let core = ctrl.core.read().await;
                (
                    core.settings.ble_device_id.clone(),
                    core.settings.ble_pairing_pin.clone(),
                    core.settings.usb_port.clone(),
                )
            };
            match mode {
                ConnectionMode::BleDirect => {
                    ctrl.device
                        .send(DeviceCommand::ConnectBle {
                            device_id: (!ble_id.trim().is_empty()).then_some(ble_id),
                            pin: (!ble_pin.trim().is_empty()).then_some(ble_pin),
                        })
                        .await;
                }
                ConnectionMode::UsbDirect => {
                    ctrl.device
                        .send(DeviceCommand::ConnectUsb {
                            port: (!usb_port.trim().is_empty()).then_some(usb_port),
                        })
                        .await;
                }
                _ => {
                    ctrl.device
                        .send(DeviceCommand::ConnectAutoDirect {
                            ble_device_id: (!ble_id.trim().is_empty()).then_some(ble_id),
                            pin: (!ble_pin.trim().is_empty()).then_some(ble_pin),
                            usb_port: (!usb_port.trim().is_empty()).then_some(usb_port),
                        })
                        .await;
                }
            }
        }
        #[cfg(not(feature = "direct-firmware"))]
        _ => {
            return Err("当前为原厂无刷机版，请使用 NOTE4 AI 伴侣 Direct 版进行蓝牙/USB-C 直连".into());
        }
    }
    tokio::time::sleep(Duration::from_millis(350)).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn disconnect_device(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.forget_auto_connect().await;
    ctrl.device.send(DeviceCommand::Disconnect).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn refresh_now(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.refresh_quotas().await;
    ctrl.device.send(DeviceCommand::QueryStatus).await;
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn set_page(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    page: PageKind,
) -> Result<AppSnapshot, String> {
    {
        let mut core = ctrl.core.write().await;
        core.current_page = page;
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn cycle_page(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    direction: i32,
) -> Result<AppSnapshot, String> {
    let has_gallery = !ctrl.gallery.load_items().is_empty();
    {
        let mut core = ctrl.core.write().await;
        core.current_page = if direction >= 0 {
            core.current_page.cycle_next_with_gallery(has_gallery)
        } else {
            core.current_page.cycle_prev_with_gallery(has_gallery)
        };
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn press_confirm(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.acknowledge_and_refresh().await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn inspect_hooks_cmd(ctrl: State<'_, Arc<AppController>>) -> Result<HookStatusReport, String> {
    let port = ctrl.core.read().await.hook_port;
    let mut paths = HookPaths::default_system();
    paths.port = port;
    Ok(inspect_hooks(&paths))
}

#[tauri::command]
async fn install_hooks_cmd(ctrl: State<'_, Arc<AppController>>) -> Result<HookStatusReport, String> {
    let port = ctrl.core.read().await.hook_port;
    let mut paths = HookPaths::default_system();
    paths.port = port;
    install_all_hooks(&paths).map_err(|e| e.to_string())
}

#[tauri::command]
async fn uninstall_hooks_cmd(
    ctrl: State<'_, Arc<AppController>>,
) -> Result<HookStatusReport, String> {
    let port = ctrl.core.read().await.hook_port;
    let mut paths = HookPaths::default_system();
    paths.port = port;
    uninstall_all_hooks(&paths).map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_antigravity_cli(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<HookStatusReport, String> {
    let output = tokio::task::spawn_blocking(|| {
        std::process::Command::new("/bin/bash")
            .args([
                "-lc",
                "curl -fsSL https://antigravity.google/cli/install.sh | bash",
            ])
            .output()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("无法启动安装脚本：{e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let msg = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        return Err(format!(
            "官方 agy CLI 安装未完成（请检查网络/代理）：{}",
            msg.chars().take(220).collect::<String>()
        ));
    }

    let port = ctrl.core.read().await.hook_port;
    let mut paths = HookPaths::default_system();
    paths.port = port;
    let report = inspect_hooks(&paths);
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(report)
}

#[tauri::command]
async fn launch_antigravity_login() -> Result<(), String> {
    let agy_cmd = crate::quota::find_agy_binary()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "agy".to_string());

    let shell_cmd = format!(
        "clear && echo '=== NOTE4 AI 伴侣 · Antigravity 账号登录引导 ===' && echo '请按下方提示完成 Google 账号登录；登录成功后输入 /exit 退出本窗口，再回到 NOTE4 伴侣点【我已登录，刷新检测】即可。' && echo '' && '{}'",
        agy_cmd.replace('\'', "'\\''")
    );
    let escaped_applescript = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "tell application \"Terminal\"\nactivate\ndo script \"{escaped_applescript}\"\nend tell"
    );

    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("osascript")
            .args(["-e", &script])
            .status()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("无法唤起终端：{e}"))?;

    if !status.success() {
        return Err("打开 macOS 终端失败，请检查自动化权限或手动打开终端运行 agy".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Photo & Diagram Gallery IPC Commands
// ---------------------------------------------------------------------------

#[tauri::command]
async fn list_gallery_cmd(
    ctrl: State<'_, Arc<AppController>>,
) -> Result<Vec<GalleryItemView>, String> {
    let gallery = ctrl.gallery.clone();
    tokio::task::spawn_blocking(move || gallery.list_views())
        .await
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct AddGalleryResult {
    item: GalleryItemView,
    items: Vec<GalleryItemView>,
    snapshot: AppSnapshot,
}

#[tauri::command]
async fn add_gallery_item_cmd(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    image_base64: String,
    title: Option<String>,
    caption: Option<String>,
    fit: GalleryFit,
    tone: GalleryTone,
    frame: GalleryFrame,
    push_now: bool,
) -> Result<AddGalleryResult, String> {
    let gallery = ctrl.gallery.clone();
    let (item, items) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        let item = gallery.add_from_base64(&image_base64, title, caption, fit, tone, frame)?;
        let items = gallery.list_views();
        Ok((item, items))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    {
        let mut core = ctrl.core.write().await;
        core.settings.gallery.active_item_id = Some(item.id.clone());
        if push_now {
            core.current_page = PageKind::Gallery;
        }
        let _ = core.settings.save();
    }
    if push_now {
        let _ = ctrl.render_and_push(true).await;
    }
    let snapshot = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snapshot);
    Ok(AddGalleryResult {
        item,
        items,
        snapshot,
    })
}

#[tauri::command]
async fn update_gallery_item_cmd(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    id: String,
    title: Option<String>,
    caption: Option<String>,
    fit: GalleryFit,
    tone: GalleryTone,
    frame: GalleryFrame,
) -> Result<GalleryItemView, String> {
    let gallery = ctrl.gallery.clone();
    let id_for_update = id.clone();
    let updated = tokio::task::spawn_blocking(move || {
        gallery.update_item(&id_for_update, title, caption, fit, tone, frame)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    let is_active_on_screen = {
        let core = ctrl.core.read().await;
        core.current_page == PageKind::Gallery
            && core.settings.gallery.active_item_id.as_deref() == Some(id.as_str())
    };
    if is_active_on_screen {
        let _ = ctrl.render_and_push(true).await;
        emit_state_update(&app, ctrl.inner().clone());
    }
    Ok(updated)
}

#[derive(serde::Serialize)]
struct DeleteGalleryResult {
    items: Vec<GalleryItemView>,
    snapshot: AppSnapshot,
}

#[tauri::command]
async fn delete_gallery_item_cmd(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    id: String,
) -> Result<DeleteGalleryResult, String> {
    let gallery = ctrl.gallery.clone();
    let id_clone = id.clone();
    let items = tokio::task::spawn_blocking(move || gallery.delete_item(&id_clone))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let mut need_rerender = false;
    {
        let mut core = ctrl.core.write().await;
        if core.settings.gallery.active_item_id.as_deref() == Some(id.as_str()) {
            core.settings.gallery.active_item_id = items.first().map(|it| it.id.clone());
            if core.current_page == PageKind::Gallery && items.is_empty() {
                core.current_page = PageKind::Overview;
            }
            let _ = core.settings.save();
            need_rerender = true;
        }
    }
    if need_rerender {
        let _ = ctrl.render_and_push(true).await;
    }
    let snapshot = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snapshot);
    Ok(DeleteGalleryResult { items, snapshot })
}

#[tauri::command]
async fn preview_gallery_item_cmd(
    ctrl: State<'_, Arc<AppController>>,
    id: String,
    fit: GalleryFit,
    tone: GalleryTone,
    frame: GalleryFrame,
    caption: String,
) -> Result<String, String> {
    let gallery = ctrl.gallery.clone();
    let renderer = ctrl.renderer.clone();
    let format = ctrl.core.read().await.settings.image_format.into();
    let png = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let (_item, bytes) = gallery.load_image_bytes(&id)?;
        let png = crate::renderer::gallery::render_gallery_png(
            &renderer, &bytes, fit, tone, frame, &caption,
        )?;
        Ok(zectrix_sdk::preview_png(&png, format, None)?)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    Ok(png_to_base64(&png))
}

#[tauri::command]
async fn push_gallery_item_cmd(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    id: String,
    title: Option<String>,
    caption: Option<String>,
    fit: GalleryFit,
    tone: GalleryTone,
    frame: GalleryFrame,
) -> Result<AppSnapshot, String> {
    let gallery = ctrl.gallery.clone();
    let id_clone = id.clone();
    let _ = tokio::task::spawn_blocking(move || {
        gallery.update_item(&id_clone, title, caption, fit, tone, frame)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    {
        let mut core = ctrl.core.write().await;
        core.settings.gallery.active_item_id = Some(id);
        core.current_page = PageKind::Gallery;
        let _ = core.settings.save();
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn step_gallery_item_cmd(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    direction: i32,
) -> Result<AppSnapshot, String> {
    let current_id = ctrl.core.read().await.settings.gallery.active_item_id.clone();
    if let Some(next_id) = ctrl.gallery.step_active_id(current_id.as_deref(), direction) {
        {
            let mut core = ctrl.core.write().await;
            core.settings.gallery.active_item_id = Some(next_id);
            core.current_page = PageKind::Gallery;
            let _ = core.settings.save();
        }
        let _ = ctrl.render_and_push(true).await;
    }
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn preview_gift_card(
    ctrl: State<'_, Arc<AppController>>,
    gift_card: GiftCardConfig,
) -> Result<String, String> {
    let mut ctx = ctrl.build_render_context().await;
    ctx.page = PageKind::GiftCard;
    ctx.gift_card = gift_card;
    let renderer = ctrl.renderer.clone();
    let format = ctrl.core.read().await.settings.image_format.into();
    let png = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let png = renderer.render_png(&ctx)?;
        Ok(zectrix_sdk::preview_png(&png, format, None)?)
    })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(png_to_base64(&png))
}

#[tauri::command]
async fn push_gift_card(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    gift_card: GiftCardConfig,
) -> Result<AppSnapshot, String> {
    {
        let mut core = ctrl.core.write().await;
        core.settings.gift_card = gift_card;
        core.current_page = PageKind::GiftCard;
        let _ = core.settings.save();
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

/// Renders every gift-card frame with the user's current draft so the picker can show real
/// thumbnails instead of text-only tiles.
#[tauri::command]
async fn get_gift_card_thumbnails(
    ctrl: State<'_, Arc<AppController>>,
    gift_card: GiftCardConfig,
) -> Result<std::collections::HashMap<String, String>, String> {
    let base_ctx = ctrl.build_render_context().await;
    let renderer = ctrl.renderer.clone();
    tokio::task::spawn_blocking(move || {
        let mut map = std::collections::HashMap::new();
        for frame in GiftCardFrame::ALL {
            let mut ctx = base_ctx.clone();
            ctx.page = PageKind::GiftCard;
            ctx.gift_card = GiftCardConfig {
                frame,
                ..gift_card.clone()
            };
            if let Ok(png) = renderer.render_png(&ctx) {
                map.insert(frame.key().to_string(), png_to_base64(&png));
            }
        }
        map
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct ChimePreviewResult {
    played_on_device: bool,
    wav_base64: String,
}

#[tauri::command]
async fn test_chime(
    ctrl: State<'_, Arc<AppController>>,
    kind: String,
) -> Result<ChimePreviewResult, String> {
    let vol = ctrl.core.read().await.settings.sound_volume;
    let k = match kind.as_str() {
        "waiting" => ChimeKind::Waiting,
        "error" => ChimeKind::Error,
        _ => ChimeKind::Done,
    };
    let connected = ctrl.device.current_state().status == DeviceLinkStatus::Connected;
    if connected {
        ctrl.device
            .send(DeviceCommand::PlayChime {
                kind: k,
                volume: vol,
            })
            .await;
    }
    let wav = crate::sound::synthesize_wav(k);
    Ok(ChimePreviewResult {
        played_on_device: connected,
        wav_base64: png_to_base64(&wav),
    })
}

#[tauri::command]
async fn set_demo_scenario(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    scenario: String,
) -> Result<AppSnapshot, String> {
    let now = Utc::now().timestamp();
    let sample_quotas = vec![
        ProviderQuota {
            id: "codex".into(),
            name: "Codex".into(),
            short_name: "CDX".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some("PLUS".into()),
            primary: Some(QuotaWindow {
                label: "5h".into(),
                remaining_percent: 84.0,
                resets_at: Some(now + 2 * 3600 + 18 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "7d".into(),
                remaining_percent: 72.0,
                resets_at: Some(now + 4 * 86400),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "演示数据".into(),
        },
        ProviderQuota {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            short_name: "AGY".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some("PRO".into()),
            primary: Some(QuotaWindow {
                label: "Gemini".into(),
                remaining_percent: 62.0,
                resets_at: Some(now + 4 * 3600 + 35 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "Claude/GPT".into(),
                remaining_percent: 48.0,
                resets_at: Some(now + 4 * 3600 + 35 * 60),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "演示数据".into(),
        },
        ProviderQuota {
            id: "claude_code".into(),
            name: "Claude Code".into(),
            short_name: "CLD".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some("MAX".into()),
            primary: Some(QuotaWindow {
                label: "5h".into(),
                remaining_percent: 39.0,
                resets_at: Some(now + 52 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "7d".into(),
                remaining_percent: 81.0,
                resets_at: Some(now + 3 * 86400),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "演示数据".into(),
        },
    ];

    {
        let mut core = ctrl.core.write().await;
        match scenario.as_str() {
            "off" | "live" => {
                core.demo_tasks = None;
                core.demo_quotas = None;
            }
            "working_2" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-w".into(),
                    agent: "Codex".into(),
                    workspace: "note4-companion".into(),
                    title: "重构 400×300 墨水屏渲染与动效".into(),
                    detail: "cargo test --release".into(),
                    status: AgentStatus::Working,
                    started_at: now - 195,
                    updated_at: now,
                    finished_at: None,
                    acknowledged: false,
                    pid: None,
                    source: "demo".into(),
                }]);
                core.demo_quotas = Some(sample_quotas[..2].to_vec());
            }
            "done_3" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-d".into(),
                    agent: "Antigravity".into(),
                    workspace: "ai_display".into(),
                    title: "完成 macOS 菜单栏与 DMG 打包".into(),
                    detail: "全部测试通过".into(),
                    status: AgentStatus::Done,
                    started_at: now - 420,
                    updated_at: now - 15,
                    finished_at: Some(now - 15),
                    acknowledged: false,
                    pid: None,
                    source: "demo".into(),
                }]);
                core.demo_quotas = Some(sample_quotas);
            }
            "waiting_1" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-wait".into(),
                    agent: "Claude Code".into(),
                    workspace: "billing-service".into(),
                    title: "等待确认执行数据库迁移".into(),
                    detail: "PermissionRequest".into(),
                    status: AgentStatus::Waiting,
                    started_at: now - 90,
                    updated_at: now,
                    finished_at: None,
                    acknowledged: false,
                    pid: None,
                    source: "demo".into(),
                }]);
                core.demo_quotas = Some(sample_quotas[..1].to_vec());
            }
            "zen_0" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-idle".into(),
                    agent: "Codex".into(),
                    workspace: "desk-app".into(),
                    title: "优化字体渲染清晰度".into(),
                    detail: String::new(),
                    status: AgentStatus::Done,
                    started_at: now - 1800,
                    updated_at: now - 1200,
                    finished_at: Some(now - 1200),
                    acknowledged: true,
                    pid: None,
                    source: "demo".into(),
                }]);
                core.demo_quotas = Some(vec![]);
            }
            "multi_working" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![
                    AgentTask {
                        id: "demo-m1".into(),
                        agent: "Codex".into(),
                        workspace: "core-api".into(),
                        title: "实现支付风控单元测试".into(),
                        detail: String::new(),
                        status: AgentStatus::Working,
                        started_at: now - 240,
                        updated_at: now,
                        finished_at: None,
                        acknowledged: false,
                        pid: None,
                        source: "demo".into(),
                    },
                    AgentTask {
                        id: "demo-m2".into(),
                        agent: "Antigravity".into(),
                        workspace: "web-studio".into(),
                        title: "构建响应式仪表盘组件".into(),
                        detail: String::new(),
                        status: AgentStatus::Working,
                        started_at: now - 90,
                        updated_at: now,
                        finished_at: None,
                        acknowledged: false,
                        pid: None,
                        source: "demo".into(),
                    },
                ]);
                core.demo_quotas = Some(sample_quotas[..2].to_vec());
            }
            _ => {}
        }
    }

    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

fn show_and_activate_main_window<R: Runtime>(app: &AppHandle<R>) {
    let app_for_main = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            let mtm = unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
            let ns_app = objc2_app_kit::NSApplication::sharedApplication(mtm);
            #[allow(deprecated)]
            ns_app.activateIgnoringOtherApps(true);
        }
        if let Some(win) = app_for_main.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    });
}

#[tauri::command]
async fn cycle_theme(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    direction: i32,
) -> Result<AppSnapshot, String> {
    {
        let mut core = ctrl.core.write().await;
        core.settings.theme = if direction >= 0 {
            core.settings.theme.cycle_next()
        } else {
            core.settings.theme.cycle_prev()
        };
        let _ = core.settings.save();
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn get_theme_thumbnails(
    ctrl: State<'_, Arc<AppController>>,
) -> Result<std::collections::HashMap<String, String>, String> {
    let renderer = ctrl.renderer.clone();
    let now = Utc::now().timestamp();
    let result = tokio::task::spawn_blocking(move || {
        let mut map = std::collections::HashMap::new();
        let sample_tasks = vec![AgentTask {
            id: "thumb-w".into(),
            agent: "Codex".into(),
            workspace: "note4-app".into(),
            title: "优化 E-Ink 视觉与动效".into(),
            detail: "cargo test --release".into(),
            status: AgentStatus::Working,
            started_at: now - 180,
            updated_at: now,
            finished_at: None,
            acknowledged: false,
            pid: None,
            source: "preview".into(),
        }];
        let sample_quotas = vec![
            ProviderQuota {
                id: "codex".into(),
                name: "Codex".into(),
                short_name: "CDX".into(),
                active: true,
                installed: true,
                logged_in: true,
                plan: Some("PLUS".into()),
                primary: Some(QuotaWindow {
                    label: "5h".into(),
                    remaining_percent: 84.0,
                    resets_at: Some(now + 2 * 3600 + 15 * 60),
                }),
                secondary: Some(QuotaWindow {
                    label: "7d".into(),
                    remaining_percent: 71.0,
                    resets_at: Some(now + 4 * 86400),
                }),
                extra_note: None,
                updated_at: now,
                status_reason: "preview".into(),
            },
            ProviderQuota {
                id: "antigravity".into(),
                name: "Antigravity".into(),
                short_name: "AGY".into(),
                active: true,
                installed: true,
                logged_in: true,
                plan: Some("PRO".into()),
                primary: Some(QuotaWindow {
                    label: "Gemini".into(),
                    remaining_percent: 62.0,
                    resets_at: Some(now + 4 * 3600 + 30 * 60),
                }),
                secondary: Some(QuotaWindow {
                    label: "Claude/GPT".into(),
                    remaining_percent: 45.0,
                    resets_at: Some(now + 4 * 3600 + 30 * 60),
                }),
                extra_note: None,
                updated_at: now,
                status_reason: "preview".into(),
            },
        ];

        for theme in EInkTheme::ALL {
            let key = theme.key();
            let ctx = RenderContext {
                page: PageKind::Overview,
                theme,
                anim_frame: 1,
                now_ts: now,
                device: DeviceState {
                    status: DeviceLinkStatus::Connected,
                    battery_percent: Some(88),
                    ..Default::default()
                },
                tasks: sample_tasks.clone(),
                active_quotas: sample_quotas.clone(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            };
            if let Ok(png) = renderer.render_png(&ctx) {
                map.insert(key.to_string(), png_to_base64(&png));
            }
        }
        map
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(result)
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn scan_direct_devices(
    duration_ms: Option<u64>,
) -> Result<Vec<crate::direct_transport::DirectDiscoveredDevice>, String> {
    let mut devices = crate::direct_transport::list_usb_direct_devices();
    match crate::direct_transport::scan_ble_devices(duration_ms.unwrap_or(2800)).await {
        Ok(ble) => devices.extend(ble),
        Err(err) => {
            if devices.is_empty() {
                return Err(err.to_string());
            }
        }
    }
    Ok(devices)
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn connect_direct_device(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    mode: ConnectionMode,
    ble_device_id: Option<String>,
    ble_pairing_pin: Option<String>,
    usb_port: Option<String>,
) -> Result<AppSnapshot, String> {
    let ble_id = ble_device_id.unwrap_or_default().trim().to_string();
    let pin = ble_pairing_pin.unwrap_or_default().trim().to_string();
    let port = usb_port.unwrap_or_default().trim().to_string();

    {
        let mut core = ctrl.core.write().await;
        core.settings.connection_mode = mode;
        core.settings.ble_device_id = ble_id.clone();
        core.settings.ble_pairing_pin = pin.clone();
        core.settings.usb_port = port.clone();
        core.settings.auto_connect = true;
        let _ = core.settings.save();
    }

    match mode {
        ConnectionMode::BleDirect => {
            ctrl.device
                .send(DeviceCommand::ConnectBle {
                    device_id: (!ble_id.is_empty()).then_some(ble_id),
                    pin: (!pin.is_empty()).then_some(pin),
                })
                .await;
        }
        ConnectionMode::UsbDirect => {
            ctrl.device
                .send(DeviceCommand::ConnectUsb {
                    port: (!port.is_empty()).then_some(port),
                })
                .await;
        }
        _ => {
            ctrl.device
                .send(DeviceCommand::ConnectAutoDirect {
                    ble_device_id: (!ble_id.is_empty()).then_some(ble_id),
                    pin: (!pin.is_empty()).then_some(pin),
                    usb_port: (!port.is_empty()).then_some(port),
                })
                .await;
        }
    }
    tokio::time::sleep(Duration::from_millis(350)).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn switch_device_ota_slot(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.device.send(DeviceCommand::SwitchOtaSlot).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_toolbox_status(
    app: AppHandle,
) -> Result<crate::firmware_tools::FirmwareToolboxStatus, String> {
    let res_dir = app.path().resource_dir().ok();
    tokio::task::spawn_blocking(move || {
        crate::firmware_tools::inspect_toolbox_status(res_dir.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_probe_chip(
    port: String,
) -> Result<crate::firmware_tools::ChipProbeResult, String> {
    tokio::task::spawn_blocking(move || crate::firmware_tools::probe_esp32_chip(&port))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_backup_factory(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    port: String,
) -> Result<crate::firmware_tools::BackupRecord, String> {
    // Release any open USB serial connection before esptool takes the port
    ctrl.device.send(DeviceCommand::Disconnect).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let app_ev = app.clone();
    tokio::task::spawn_blocking(move || {
        crate::firmware_tools::backup_factory_flash(&port, |ev| {
            let _ = app_ev.emit("firmware-progress", &ev);
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_analyze_backup(
    backup_path: String,
) -> Result<crate::partition_table::PartitionAnalysis, String> {
    tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(&backup_path).map_err(|e| e.to_string())?;
        crate::partition_table::analyze_flash_image(&bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_flash_dual_ota(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    port: String,
    backup_path: String,
    app_bin_path: Option<String>,
) -> Result<String, String> {
    ctrl.device.send(DeviceCommand::Disconnect).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let res_dir = app.path().resource_dir().ok();
    let chosen_bin = match app_bin_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => std::path::PathBuf::from(p),
        None => crate::firmware_tools::find_bundled_firmware(res_dir.as_deref())
            .0
            .ok_or_else(|| {
                "尚未编译 note4-link-app.bin。请先在 note4-link-firmware 目录运行 ./scripts/build_firmware.sh，或手动指定 .bin 路径。".to_string()
            })?,
    };
    let app_ev = app.clone();
    tokio::task::spawn_blocking(move || {
        crate::firmware_tools::flash_dual_ota(
            &port,
            std::path::Path::new(&backup_path),
            &chosen_bin,
            |ev| {
                let _ = app_ev.emit("firmware-progress", &ev);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_flash_full(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    port: String,
    backup_path: String,
    merged_bin_path: Option<String>,
) -> Result<String, String> {
    ctrl.device.send(DeviceCommand::Disconnect).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let res_dir = app.path().resource_dir().ok();
    let chosen_bin = match merged_bin_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => std::path::PathBuf::from(p),
        None => crate::firmware_tools::find_bundled_firmware(res_dir.as_deref())
            .1
            .ok_or_else(|| {
                "尚未编译 note4-link-merged-0x0.bin。请先在 note4-link-firmware 目录运行 ./scripts/build_firmware.sh。".to_string()
            })?,
    };
    let app_ev = app.clone();
    tokio::task::spawn_blocking(move || {
        crate::firmware_tools::flash_full_firmware(
            &port,
            &chosen_bin,
            std::path::Path::new(&backup_path),
            |ev| {
                let _ = app_ev.emit("firmware-progress", &ev);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[cfg(feature = "direct-firmware")]
#[tauri::command]
async fn firmware_restore_backup(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    port: String,
    backup_path: String,
) -> Result<String, String> {
    ctrl.device.send(DeviceCommand::Disconnect).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let app_ev = app.clone();
    tokio::task::spawn_blocking(move || {
        crate::firmware_tools::restore_factory_backup(
            &port,
            std::path::Path::new(&backup_path),
            |ev| {
                let _ = app_ev.emit("firmware-progress", &ev);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn quit_app(app: AppHandle, ctrl: State<'_, Arc<AppController>>) -> Result<(), String> {
    ctrl.device.shutdown_and_wait(Duration::from_millis(2600)).await;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri Application Entry
// ---------------------------------------------------------------------------

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter("info,zectrix_sdk=info")
        .init();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_and_activate_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            // Keep app discreetly in macOS menubar (no Dock clutter)
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let resource_dir = app.path().resource_dir().ok();
            let renderer = Arc::new(EInkRenderer::default_with_bundled_fonts(
                resource_dir.as_deref(),
            ));
            let home = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
            let quota_registry = Arc::new(QuotaRegistry::default_for_home(
                home.clone(),
                Settings::claude_cache_path(),
            ));

            let settings = Settings::load();
            let (dev_ev_tx, mut dev_ev_rx) = mpsc::unbounded_channel::<DeviceCallbackEvent>();
            let (render_tx, mut render_rx) = mpsc::unbounded_channel::<bool>();

            let device = spawn_device_manager(dev_ev_tx);
            let gallery = Arc::new(GalleryStore::default_system());

            let controller = Arc::new(AppController {
                core: RwLock::new(CoreState {
                    settings: settings.clone(),
                    current_page: PageKind::Overview,
                    anim_frame: 0,
                    tasks: Vec::new(),
                    quotas: Vec::new(),
                    demo_tasks: None,
                    demo_quotas: None,
                    last_preview_png: Vec::new(),
                    last_updated: Utc::now().timestamp(),
                    hook_port: DEFAULT_EVENT_PORT,
                }),
                device,
                renderer,
                gallery,
                quota_registry,
                render_trigger_tx: render_tx,
            });

            app.manage(controller.clone());

            // 1. Register macOS sleep listener -> gracefully close() NOTE4 before lid close!
            let ctrl_sleep = controller.clone();
            let ctrl_wake = controller.clone();
            sleep_monitor::install_macos_sleep_listener(
                move || {
                    ctrl_sleep.device.request_shutdown_now();
                },
                // Shutdown on sleep forgets the target; without this the companion stayed
                // disconnected after every lid-close until the user reconnected by hand.
                move || {
                    let ctrl = ctrl_wake.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(4)).await;
                        ctrl.reconnect_from_settings().await;
                    });
                },
            );

            // 2. Build macOS Menubar Tray Icon + Menu (left-click directly opens menu)
            let open_item =
                MenuItem::with_id(app, "open", "打开 NOTE4 主界面", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let make_theme_item = |t: &EInkTheme| {
                MenuItem::with_id(app, format!("theme_{}", t.key()), t.label(), true, None::<&str>)
            };
            let featured_items = EInkTheme::featured()
                .iter()
                .map(make_theme_item)
                .collect::<Result<Vec<_>, _>>()?;
            let more_items = EInkTheme::ALL[EInkTheme::FEATURED_COUNT..]
                .iter()
                .map(make_theme_item)
                .collect::<Result<Vec<_>, _>>()?;
            let more_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = more_items
                .iter()
                .map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
                .collect();
            let more_submenu = Submenu::with_items(app, "更多风格", true, &more_refs)?;
            let theme_sep = PredefinedMenuItem::separator(app)?;
            let mut theme_item_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = featured_items
                .iter()
                .map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
                .collect();
            theme_item_refs.push(&theme_sep);
            theme_item_refs.push(&more_submenu);
            let theme_submenu =
                Submenu::with_items(app, "切换墨水屏风格", true, &theme_item_refs)?;
            let next_page_item = MenuItem::with_id(
                app,
                "next_page",
                "切换下一页 (总览 / 记录 / 额度 / 画廊)",
                true,
                None::<&str>,
            )?;
            let refresh_item =
                MenuItem::with_id(app, "refresh", "立即刷新额度与屏幕", true, None::<&str>)?;
            let disconnect_item =
                MenuItem::with_id(app, "disconnect", "断开设备（退回原厂时钟）", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item =
                MenuItem::with_id(app, "quit", "彻底退出 NOTE4 AI 伴侣", true, Some("CmdOrCtrl+Q"))?;

            let tray_menu = Menu::with_items(
                app,
                &[
                    &open_item,
                    &sep1,
                    &theme_submenu,
                    &next_page_item,
                    &refresh_item,
                    &disconnect_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            let tray_icon_bytes = include_bytes!("../icons/tray-icon.png");
            let tray_image = tauri::image::Image::from_bytes(tray_icon_bytes)?;

            let ctrl_tray = controller.clone();
            let _tray = TrayIconBuilder::with_id("note4-tray")
                .icon(tray_image)
                .icon_as_template(true)
                .tooltip("NOTE4 AI 桌搭伴侣")
                .menu(&tray_menu)
                .show_menu_on_left_click(true)
                .on_menu_event(move |app, event| {
                    let ctrl = ctrl_tray.clone();
                    match event.id.as_ref() {
                        "open" => {
                            show_and_activate_main_window(app);
                        }
                        id if id.starts_with("theme_") => {
                            let Some(target_theme) = EInkTheme::from_key(&id["theme_".len()..])
                            else {
                                return;
                            };
                            let app_h = app.clone();
                            tauri::async_runtime::spawn(async move {
                                {
                                    let mut core = ctrl.core.write().await;
                                    core.settings.theme = target_theme;
                                    let _ = core.settings.save();
                                }
                                let _ = ctrl.render_and_push(true).await;
                                emit_state_update(&app_h, ctrl);
                            });
                        }
                        "refresh" => {
                            let app_h = app.clone();
                            tauri::async_runtime::spawn(async move {
                                ctrl.refresh_quotas().await;
                                let _ = ctrl.render_and_push(true).await;
                                emit_state_update(&app_h, ctrl);
                            });
                        }
                        "next_page" => {
                            let app_h = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let has_gallery = !ctrl.gallery.load_items().is_empty();
                                {
                                    let mut core = ctrl.core.write().await;
                                    core.current_page =
                                        core.current_page.cycle_next_with_gallery(has_gallery);
                                }
                                let _ = ctrl.render_and_push(true).await;
                                emit_state_update(&app_h, ctrl);
                            });
                        }
                        "disconnect" => {
                            let app_h = app.clone();
                            tauri::async_runtime::spawn(async move {
                                ctrl.forget_auto_connect().await;
                                ctrl.device.send(DeviceCommand::Disconnect).await;
                                emit_state_update(&app_h, ctrl);
                            });
                        }
                        "quit" => {
                            let app_h = app.clone();
                            tauri::async_runtime::spawn(async move {
                                ctrl.device.shutdown_and_wait(Duration::from_millis(2600)).await;
                                app_h.exit(0);
                            });
                        }
                        _ => {}
                    }
                })
                .build(app)?;

            // Hide to menubar instead of quitting when clicking the window red close button
            if let Some(win) = app.get_webview_window("main") {
                let win_clone = win.clone();
                win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                });
            }

            // Bring main window visibly to the foreground on initial launch
            show_and_activate_main_window(app.handle());

            // 3. Spawn background services
            let app_handle = app.handle().clone();

            // 3a. Local Agent Hook HTTP Server (127.0.0.1:47890)
            let ctrl_http = controller.clone();
            let app_http = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let (tx, mut rx) = mpsc::unbounded_channel::<IncomingAgentEvent>();
                match spawn_event_server(DEFAULT_EVENT_PORT, tx).await {
                    Ok(bound_port) => {
                        ctrl_http.core.write().await.hook_port = bound_port;
                    }
                    Err(err) => {
                        tracing::error!("Failed to start local hook HTTP server: {}", err);
                    }
                }
                while let Some(ev) = rx.recv().await {
                    ctrl_http.ingest_agent_event(ev, "hook").await;
                    emit_state_update(&app_http, ctrl_http.clone());
                }
            });

            // 3b. Debounced render & push loop (2.2s debounce for rapid hook bursts)
            let ctrl_render = controller.clone();
            let app_render = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                // Initial probe & render
                ctrl_render.refresh_quotas().await;
                let _ = ctrl_render.render_and_push(false).await;
                emit_state_update(&app_render, ctrl_render.clone());

                // Auto-connect if previously configured
                ctrl_render.reconnect_from_settings().await;

                while let Some(mut force) = render_rx.recv().await {
                    // Debounce rapid burst of hook events (2.2 seconds) unless forced (key press)
                    if !force {
                        let deadline = tokio::time::Instant::now() + Duration::from_millis(2200);
                        loop {
                            tokio::select! {
                                Some(next_force) = render_rx.recv() => {
                                    force |= next_force;
                                    if force { break; }
                                }
                                _ = tokio::time::sleep_until(deadline) => break,
                            }
                        }
                    }
                    let _ = ctrl_render.render_and_push(force).await;
                    emit_state_update(&app_render, ctrl_render.clone());
                }
            });

            // 3c. Device callback events (Physical Keys + Connection State Changes)
            let ctrl_dev = controller.clone();
            let app_dev = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut was_connected = false;
                while let Some(ev) = dev_ev_rx.recv().await {
                    match ev {
                        DeviceCallbackEvent::StateChanged(st) => {
                            let is_conn = st.status == DeviceLinkStatus::Connected;
                            if is_conn && !was_connected {
                                // Freshly connected -> immediately render & push current screen!
                                let _ = ctrl_dev.render_and_push(true).await;
                            }
                            was_connected = is_conn;
                            emit_state_update(&app_dev, ctrl_dev.clone());
                        }
                        DeviceCallbackEvent::KeyPressed { key, action } => {
                            let has_gallery = !ctrl_dev.gallery.load_items().is_empty();
                            match (key, action) {
                                (Key::Up, KeyAction::Short) => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.current_page =
                                            core.current_page.cycle_prev_with_gallery(has_gallery);
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                (Key::Down, KeyAction::Short) => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.current_page =
                                            core.current_page.cycle_next_with_gallery(has_gallery);
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                (Key::Up, KeyAction::Long) => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.settings.theme = core.settings.theme.cycle_prev();
                                        let _ = core.settings.save();
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                (Key::Down, KeyAction::Long) => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.settings.theme = core.settings.theme.cycle_next();
                                        let _ = core.settings.save();
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                (Key::Confirm, _) => {
                                    ctrl_dev.acknowledge_and_refresh().await;
                                }
                            }
                            emit_state_update(&app_dev, ctrl_dev.clone());
                        }
                        DeviceCallbackEvent::FramePushed { .. } => {
                            emit_state_update(&app_dev, ctrl_dev.clone());
                        }
                    }
                }
            });

            // 3d. Quota polling + Built-in Codex & Cindy Session Watchers + Stale Task Watchdog
            let ctrl_poll = controller.clone();
            let app_poll = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut codex_watcher = CodexSessionWatcher::new(home.join(".codex"));
                let mut cindy_watcher = CindySessionWatcher::new(home.clone());
                let mut last_quota_poll = tokio::time::Instant::now();
                let mut tick = tokio::time::interval(Duration::from_secs(4));

                loop {
                    tick.tick().await;

                    // Local Codex & Cindy session auto-follow
                    let (follow_codex, follow_cindy, poll_secs) = {
                        let core = ctrl_poll.core.read().await;
                        (
                            core.settings.codex_auto_follow,
                            core.settings.cindy_auto_follow,
                            core.settings.poll_interval_secs.max(30),
                        )
                    };

                    if follow_codex {
                        let events = codex_watcher.scan();
                        for ev in events {
                            ctrl_poll.ingest_agent_event(ev, "codex_session").await;
                        }
                    }

                    if follow_cindy {
                        let events = cindy_watcher.scan();
                        for ev in events {
                            ctrl_poll.ingest_agent_event(ev, "cindy_session").await;
                        }
                    }

                    // Stale WORKING watchdog (> 30m + dead PID -> IDLE)
                    if ctrl_poll.sweep_stale_working_tasks().await {
                        let _ = ctrl_poll.render_trigger_tx.send(false);
                    }

                    // Periodic quota poll
                    if last_quota_poll.elapsed() >= Duration::from_secs(poll_secs) {
                        last_quota_poll = tokio::time::Instant::now();
                        ctrl_poll.refresh_quotas().await;
                        let _ = ctrl_poll.render_trigger_tx.send(false);
                        emit_state_update(&app_poll, ctrl_poll.clone());
                    }
                }
            });

            // 3e. Calm E-Ink Working Micro-Animation Loop (2.8s cadence, ONLY while WORKING)
            let ctrl_anim = controller.clone();
            let app_anim = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_millis(2800));
                loop {
                    tick.tick().await;
                    let should_animate = {
                        let mut core = ctrl_anim.core.write().await;
                        let is_working = core
                            .demo_tasks
                            .as_ref()
                            .unwrap_or(&core.tasks)
                            .iter()
                            .any(|t| t.status == AgentStatus::Working);
                        if core.settings.animation_enabled
                            && core.current_page == PageKind::Overview
                            && is_working
                        {
                            core.anim_frame = (core.anim_frame + 1) % 6;
                            true
                        } else {
                            false
                        }
                    };
                    if should_animate {
                        let _ = ctrl_anim.render_and_push(false).await;
                        emit_state_update(&app_anim, ctrl_anim.clone());
                    }
                }
            });

            // 3f. Photo Wall Slideshow Loop (advances Gallery page on configured interval)
            let ctrl_slide = controller.clone();
            let app_slide = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(30));
                let mut last_advance = tokio::time::Instant::now();
                loop {
                    tick.tick().await;
                    let (on_gallery, enabled, interval_mins, current_id) = {
                        let core = ctrl_slide.core.read().await;
                        (
                            core.current_page == PageKind::Gallery,
                            core.settings.gallery.slideshow_enabled,
                            core.settings.gallery.slideshow_interval_mins.max(1),
                            core.settings.gallery.active_item_id.clone(),
                        )
                    };
                    if !on_gallery || !enabled {
                        last_advance = tokio::time::Instant::now();
                        continue;
                    }
                    if last_advance.elapsed() >= Duration::from_secs(interval_mins * 60) {
                        last_advance = tokio::time::Instant::now();
                        if let Some(next_id) =
                            ctrl_slide.gallery.step_active_id(current_id.as_deref(), 1)
                        {
                            if Some(next_id.as_str()) != current_id.as_deref() {
                                {
                                    let mut core = ctrl_slide.core.write().await;
                                    core.settings.gallery.active_item_id = Some(next_id);
                                    let _ = core.settings.save();
                                }
                                let _ = ctrl_slide.render_and_push(true).await;
                                emit_state_update(&app_slide, ctrl_slide.clone());
                            }
                        }
                    }
                }
            });

            Ok(())
        });

    #[cfg(feature = "direct-firmware")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        get_snapshot,
        save_settings,
        connect_device,
        disconnect_device,
        refresh_now,
        set_page,
        cycle_page,
        press_confirm,
        inspect_hooks_cmd,
        install_hooks_cmd,
        uninstall_hooks_cmd,
        install_antigravity_cli,
        launch_antigravity_login,
        list_gallery_cmd,
        add_gallery_item_cmd,
        update_gallery_item_cmd,
        delete_gallery_item_cmd,
        preview_gallery_item_cmd,
        push_gallery_item_cmd,
        step_gallery_item_cmd,
        preview_gift_card,
        push_gift_card,
        get_gift_card_thumbnails,
        test_chime,
        set_demo_scenario,
        cycle_theme,
        get_theme_thumbnails,
        scan_direct_devices,
        connect_direct_device,
        switch_device_ota_slot,
        firmware_toolbox_status,
        firmware_probe_chip,
        firmware_backup_factory,
        firmware_analyze_backup,
        firmware_flash_dual_ota,
        firmware_flash_full,
        firmware_restore_backup,
        quit_app,
    ]);

    #[cfg(not(feature = "direct-firmware"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        get_snapshot,
        save_settings,
        connect_device,
        disconnect_device,
        refresh_now,
        set_page,
        cycle_page,
        press_confirm,
        inspect_hooks_cmd,
        install_hooks_cmd,
        uninstall_hooks_cmd,
        install_antigravity_cli,
        launch_antigravity_login,
        list_gallery_cmd,
        add_gallery_item_cmd,
        update_gallery_item_cmd,
        delete_gallery_item_cmd,
        preview_gallery_item_cmd,
        push_gallery_item_cmd,
        step_gallery_item_cmd,
        preview_gift_card,
        push_gift_card,
        get_gift_card_thumbnails,
        test_chime,
        set_demo_scenario,
        cycle_theme,
        get_theme_thumbnails,
        quit_app,
    ]);

    builder
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            match event {
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => {
                    // Clicking the app again in Launchpad / Finder / Spotlight restores the main window
                    show_and_activate_main_window(app_handle);
                }
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                    if let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() {
                        ctrl.device.request_shutdown_now();
                    }
                }
                _ => {}
            }
        });
}
