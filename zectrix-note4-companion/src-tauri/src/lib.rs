pub mod agent_text;
pub mod approvals;
pub mod changes;
pub mod antigravity_watcher;
pub mod ble_bridge;
pub mod workbuddy_watcher;
pub mod cindy_watcher;
pub mod claude_watcher;
pub mod codex_watcher;
pub mod device;
pub mod edition;
pub mod events_server;
pub mod finish;
pub mod gallery;
pub mod demo;
pub mod gift_audio;
pub mod hooks;
pub mod lx04_adb;
pub mod lx04_server;
pub mod models;
pub mod quota;
pub mod renderer;
pub mod room_art;
pub mod scene;
pub mod sleep_monitor;
pub mod sound;
pub mod worklog;

use std::path::PathBuf;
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

use crate::cindy_watcher::CindySessionWatcher;
use crate::codex_watcher::CodexSessionWatcher;
use crate::device::{
    spawn_device_manager, DeviceCallbackEvent, DeviceCommand, DeviceManagerHandle,
};
use crate::events_server::{is_pid_alive, spawn_event_server, IncomingAgentEvent};
use crate::gallery::GalleryStore;
use crate::hooks::{inspect_hooks, install_all_hooks, uninstall_all_hooks, HookPaths};
use crate::lx04_adb::Lx04UsbProbeReport;
use crate::lx04_server::{list_local_lan_ips, Lx04RuntimeConfig};
use crate::models::{
    AgentStatus, AgentTask, AppSnapshot, ConnectionMode, DeviceLinkStatus, DeviceState, EInkTheme,
    GalleryFit, GalleryFrame, GalleryItemView, GalleryTone, GiftCardConfig, GiftCardFrame,
    HookStatusReport, PageKind, ProviderQuota, QuotaWindow, RenderContext, Settings,
    DEFAULT_EVENT_PORT,
};
use crate::quota::{filter_active_quotas, QuotaRegistry};
use crate::renderer::{apply_display_color_mode, png_to_base64, EInkRenderer};
use crate::sound::{is_in_dnd, is_in_night_dim, ChimeKind};

pub struct CoreState {
    pub settings: Settings,
    pub current_page: PageKind,
    /// The scene page both the speaker and the Mac preview show (`hero`, `today`, …): whoever
    /// turned the page last wins, and the other side follows.
    pub scene_page: String,
    pub anim_frame: usize,
    pub tasks: Vec<AgentTask>,
    pub quotas: Vec<ProviderQuota>,
    pub demo_tasks: Option<Vec<AgentTask>>,
    pub demo_quotas: Option<Vec<AgentTaskQuotas>>,
    pub last_preview_png: Vec<u8>,
    pub last_updated: i64,
    pub hook_port: u16,
}

// Type alias keeps CoreState clean and readable
pub type AgentTaskQuotas = ProviderQuota;

pub struct AppController {
    pub core: RwLock<CoreState>,
    pub device: DeviceManagerHandle,
    pub renderer: Arc<EInkRenderer>,
    pub gallery: Arc<GalleryStore>,
    pub quota_registry: Arc<QuotaRegistry>,
    pub resource_dir: Option<PathBuf>,
    pub render_trigger_tx: mpsc::UnboundedSender<bool>,
    /// Bumped by every render; the preview's scene is reused until it changes.
    pub render_gen: std::sync::atomic::AtomicU64,
    /// The last scene handed to the preview, with the render generation it was built from.
    pub preview_cache: std::sync::Mutex<Option<(u64, serde_json::Value)>>,
    /// Bluetooth link to the speaker: switched by the setting, status shown in the app.
    pub ble_enabled: tokio::sync::watch::Sender<bool>,
    pub ble_status: tokio::sync::watch::Receiver<crate::ble_bridge::BleStatus>,
    /// Pairing tags of the speakers Bluetooth may connect to.
    pub ble_paired: tokio::sync::watch::Sender<Vec<[u8; 8]>>,
}

fn ble_tags(ids: &[String]) -> Vec<[u8; 8]> {
    ids.iter().map(|id| crate::ble_bridge::pairing_tag(id)).collect()
}

impl AppController {
    /// A speaker connected over USB or Wi-Fi: Bluetooth may connect to it from now on.
    async fn remember_ble_speaker(&self, device_id: &str) {
        let mut core = self.core.write().await;
        let list = &mut core.settings.lx04_ble_speakers;
        if list.first().map(String::as_str) == Some(device_id) {
            return;
        }
        list.retain(|d| d != device_id);
        list.insert(0, device_id.to_string());
        list.truncate(8);
        let _ = core.settings.save();
        let _ = self.ble_paired.send(ble_tags(&core.settings.lx04_ble_speakers));
    }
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
        crate::renderer::mascot::set_buddy(&core.settings.buddy);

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

    pub async fn runtime_lx04_config(&self) -> Lx04RuntimeConfig {
        let core = self.core.read().await;
        let night = is_in_night_dim(&core.settings);
        Lx04RuntimeConfig {
            brightness: core.settings.effective_brightness(),
            night_dim: night,
            standby_mode: core.settings.standby_mode.clone(),
            keep_awake: true,
            gift_sealed: self.device.current_state().gift_sealed,
            bt_speaker: core.settings.lx04_bt_speaker,
            dlna: core.settings.lx04_dlna,
        }
    }

    pub async fn push_runtime_config(&self) {
        let cfg = self.runtime_lx04_config().await;
        self.device.send(DeviceCommand::UpdateConfig(cfg)).await;
    }

    pub async fn render_and_push(&self, force_push: bool) -> anyhow::Result<Vec<u8>> {
        let ctx = self.build_render_context().await;
        let (active_gallery_id, color_mode) = {
            let core = self.core.read().await;
            (
                core.settings.gallery.active_item_id.clone(),
                core.settings.display_color_mode,
            )
        };
        let page_key = ctx.page.key().to_string();
        let theme_key = ctx.theme.key().to_string();
        let renderer = self.renderer.clone();
        let gallery = self.gallery.clone();
        let scene_ctx = ctx.clone();

        let png = tokio::task::spawn_blocking(move || {
            let raw_png = if ctx.page == PageKind::Gallery {
                let target_id = active_gallery_id
                    .or_else(|| gallery.load_items().into_iter().next().map(|it| it.id));
                if let Some(id) = target_id {
                    if let Ok((item, bytes)) = gallery.load_image_bytes(&id) {
                        crate::renderer::gallery::render_gallery_png(
                            &renderer,
                            &bytes,
                            item.fit,
                            item.tone,
                            item.frame,
                            &item.caption,
                        )?
                    } else {
                        renderer.render_png(&ctx)?
                    }
                } else {
                    renderer.render_png(&ctx)?
                }
            } else {
                renderer.render_png(&ctx)?
            };
            apply_display_color_mode(&raw_png, color_mode)
        })
        .await??;

        {
            let mut core = self.core.write().await;
            core.last_preview_png = png.clone();
            core.last_updated = Utc::now().timestamp();
        }
        self.render_gen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let frame_is_hero = scene_ctx.page == PageKind::Overview;
        self.device
            .send(DeviceCommand::PushFrame {
                png: png.clone(),
                page: page_key,
                theme: theme_key,
                force: force_push,
            })
            .await;

        if self.device.current_state().status == DeviceLinkStatus::Connected {
            let hero_hint = frame_is_hero.then(|| png.clone());
            self.push_scene(scene_ctx, color_mode, hero_hint).await;
        }

        Ok(png)
    }

    /// Publishes the layered scene the new LX04 app animates locally (old apps ignore it).
    async fn push_scene(
        &self,
        ctx: RenderContext,
        color_mode: crate::models::DisplayColorMode,
        hero_hint: Option<Vec<u8>>,
    ) {
        match self.build_scene(ctx, color_mode, hero_hint).await {
            Ok(out) => {
                self.device
                    .send(DeviceCommand::PushScene {
                        json: out.json,
                        layers: out.layers,
                        fingerprint: out.fingerprint,
                    })
                    .await;
            }
            Err(e) => tracing::warn!("scene build failed: {e}"),
        }
    }

    async fn build_scene(
        &self,
        ctx: RenderContext,
        color_mode: crate::models::DisplayColorMode,
        hero_hint: Option<Vec<u8>>,
    ) -> anyhow::Result<crate::scene::SceneOutput> {
        let gallery_png = self.scene_gallery_png(color_mode).await;
        let prefs = crate::scene::prefs_value(&self.core.read().await.settings);
        let renderer = self.renderer.clone();
        tokio::task::spawn_blocking(move || {
            crate::scene::build(&ctx, &renderer, color_mode, gallery_png, hero_hint, prefs)
        })
        .await?
    }

    /// The same scene the speaker gets, for the Mac app's live preview.
    pub async fn scene_preview(&self) -> anyhow::Result<serde_json::Value> {
        // Nothing was rendered since the last call: the scene is the same, hand it back.
        let gen = self.render_gen.load(std::sync::atomic::Ordering::Relaxed);
        if let Ok(cache) = self.preview_cache.lock() {
            if let Some((g, v)) = cache.as_ref() {
                if *g == gen {
                    return Ok(v.clone());
                }
            }
        }
        let ctx = self.build_render_context().await;
        let (color_mode, hero_hint) = {
            let core = self.core.read().await;
            // The last render already drew the overview picture; don't draw it again.
            let hint = (ctx.page == PageKind::Overview && !core.last_preview_png.is_empty())
                .then(|| core.last_preview_png.clone());
            (core.settings.display_color_mode, hint)
        };
        let out = self.build_scene(ctx, color_mode, hero_hint).await?;
        let scene: serde_json::Value = serde_json::from_slice(&out.json)?;
        let layers: serde_json::Map<String, serde_json::Value> = out
            .layers
            .into_iter()
            .map(|(k, png)| (k, serde_json::Value::String(png_to_base64(&png))))
            .collect();
        let value = serde_json::json!({ "scene": scene, "layers": layers });
        if let Ok(mut cache) = self.preview_cache.lock() {
            *cache = Some((gen, value.clone()));
        }
        Ok(value)
    }

    /// Active gallery picture for the scene's photo page, re-rendered only when it changes.
    async fn scene_gallery_png(
        &self,
        color_mode: crate::models::DisplayColorMode,
    ) -> Option<Vec<u8>> {
        static CACHE: std::sync::Mutex<Option<(String, Vec<u8>)>> = std::sync::Mutex::new(None);
        let active = self.core.read().await.settings.gallery.active_item_id.clone();
        let items = self.gallery.load_items();
        let item = active
            .and_then(|id| items.iter().find(|it| it.id == id).cloned())
            .or_else(|| items.first().cloned())?;
        let key = format!(
            "{}|{:?}",
            serde_json::to_string(&item).unwrap_or_default(),
            color_mode
        );
        if let Ok(guard) = CACHE.lock() {
            if let Some((k, png)) = guard.as_ref() {
                if *k == key {
                    return Some(png.clone());
                }
            }
        }
        let renderer = self.renderer.clone();
        let gallery = self.gallery.clone();
        let png = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
            let (item, bytes) = gallery.load_image_bytes(&item.id)?;
            let raw = crate::renderer::gallery::render_gallery_png(
                &renderer,
                &bytes,
                item.fit,
                item.tone,
                item.frame,
                &item.caption,
            )?;
            apply_display_color_mode(&raw, color_mode)
        })
        .await
        .ok()?
        .ok()?;
        if let Ok(mut guard) = CACHE.lock() {
            *guard = Some((key, png.clone()));
        }
        Some(png)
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
        let mut settings = core.settings.clone();
        settings.gift_card = settings.gift_card.without_custom_audio_payload();
        let current_page = core.current_page;
        let scene_page = core.scene_page.clone();
        let quotas = core.quotas.clone();
        // The window's preview draws the scene itself (ScenePreview); shipping the 800×480 frame
        // as base64 with every state update was pure overhead.
        let preview_png_base64 = String::new();
        let hook_port = core.hook_port;
        let last_updated = core.last_updated;
        drop(core);

        let discovered_lan = self.device.discovered_lan().await;
        let lan_ips = tokio::task::spawn_blocking(list_local_lan_ips)
            .await
            .unwrap_or_default();

        AppSnapshot {
            edition: "lx04".into(),
            settings,
            device,
            current_page,
            scene_page,
            tasks,
            quotas,
            active_quota_count,
            preview_png_base64,
            demo_active,
            hook_port,
            sync_port: self.device.sync_port(),
            ble_status: self.ble_status.borrow().label(),
            ble_connected: matches!(*self.ble_status.borrow(), crate::ble_bridge::BleStatus::Connected(_)),
            lan_ips,
            discovered_lan,
            last_updated,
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

    pub async fn ingest_agent_event(&self, mut ev: IncomingAgentEvent, source: &str) {
        let raw_status = ev.resolved_status();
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

        if let Some(cwd) = ev.cwd.as_deref() {
            crate::changes::note_cwd(&id, cwd);
        }
        let (chime_to_play, sound_vol, turn, quick_reply) = {
            let mut core = self.core.write().await;
            let prev = core.tasks.iter().find(|t| t.id == id);
            let prev_status = prev.map(|t| t.status);
            // "轮到你了" ended the turn even though it shows as waiting.
            let prev_ended = prev.map_or(true, |t| t.status.is_terminal() || t.outcome == "turn");
            // A turn ending is not the task being done: see `finish`.
            let outcome = (raw_status == AgentStatus::Done).then(|| {
                let steps = ev.steps.as_ref().or_else(|| prev.and_then(|t| t.steps.as_ref()));
                let start = ev
                    .turn_started_at
                    .or_else(|| prev.filter(|t| !prev_ended || t.status == AgentStatus::Working).map(|t| t.started_at))
                    .unwrap_or(now);
                crate::finish::classify(ev.asks.as_deref(), ev.background, steps, now - start)
            });
            let new_status = match outcome {
                Some(crate::finish::Outcome::Background) => AgentStatus::Working,
                Some(crate::finish::Outcome::Turn) => AgentStatus::Waiting,
                _ => raw_status,
            };
            match outcome {
                Some(crate::finish::Outcome::Turn) => ev.headline = ev.asks.clone().or(ev.headline.take()),
                Some(crate::finish::Outcome::Background) => ev.action = Some("后台还在跑，好了会自己回来".into()),
                _ => {}
            }
            let quiet = outcome.map_or(false, |o| o.quiet());
            // Every turn on its own, for the 今天 page's hours (the task keeps only the latest turn).
            let log_status = if new_status == AgentStatus::Working { new_status } else { raw_status };
            crate::worklog::record(&id, &ev.agent, log_status, now, ev.turn_started_at);
            // A turn starts (note the project's state) or ends done (what did it change?).
            let turn = if !new_status.is_terminal()
                && new_status != AgentStatus::Idle
                && outcome.is_none()
                && prev_ended
            {
                Some(None)
            } else if new_status == AgentStatus::Done && prev_status != Some(AgentStatus::Done) {
                Some(Some(now))
            } else {
                None
            };

            if let Some(pos) = core.tasks.iter().position(|t| t.id == id) {
                let mut task = core.tasks.remove(pos);
                if prev_ended && !new_status.is_terminal() && outcome.is_none() {
                    task.started_at = now;
                    // A new turn: last turn's sentence, action and checklist no longer apply.
                    task.headline.clear();
                    task.action.clear();
                    task.steps = None;
                }
                task.status = new_status;
                task.outcome = outcome.map(|o| o.key().to_string()).unwrap_or_default();
                task.title = title;
                task.workspace = workspace;
                if let Some(d) = ev.detail {
                    task.detail = d;
                }
                if let Some(h) = ev.headline {
                    task.headline = h;
                }
                if let Some(a) = ev.action {
                    task.action = a;
                }
                if ev.steps.is_some() {
                    task.steps = ev.steps;
                }
                if new_status.is_terminal() {
                    task.action.clear();
                }
                task.updated_at = now;
                if ev.pid.is_some() {
                    task.pid = ev.pid;
                }
                if new_status.is_terminal() {
                    task.finished_at = Some(now);
                    task.acknowledged = quiet;
                } else {
                    task.finished_at = None;
                }
                core.tasks.insert(0, task);
            } else {
                core.tasks.insert(
                    0,
                    AgentTask {
                        id: id.clone(),
                        agent: ev.agent,
                        workspace,
                        title,
                        detail: ev.detail.unwrap_or_default(),
                        headline: ev.headline.unwrap_or_default(),
                        action: if new_status.is_terminal() {
                            String::new()
                        } else {
                            ev.action.unwrap_or_default()
                        },
                        steps: ev.steps,
                        status: new_status,
                        outcome: outcome.map(|o| o.key().to_string()).unwrap_or_default(),
                        started_at: now,
                        updated_at: now,
                        finished_at: if new_status.is_terminal() {
                            Some(now)
                        } else {
                            None
                        },
                        acknowledged: quiet,
                        pid: ev.pid,
                        source: source.into(),
                    },
                );
            }
            core.tasks.truncate(30);
            crate::changes::retain(&core.tasks.iter().map(|t| t.id.as_str()).collect());

            let is_fresh_event = Utc::now().timestamp().saturating_sub(now) < 120;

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
                && !quiet
            {
                ChimeKind::from_transition(prev_status, new_status)
            } else {
                None
            };
            let quick_reply = outcome == Some(crate::finish::Outcome::Reply) && is_fresh_event;
            (chime, core.settings.sound_volume, turn, quick_reply)
        };

        if let Some(turn) = turn {
            let tid = id.clone();
            let trigger = self.render_trigger_tx.clone();
            let job = tokio::task::spawn_blocking(move || match turn {
                None => {
                    crate::changes::turn_started(&tid);
                    false
                }
                Some(at) => {
                    let found = crate::changes::turn_finished(&tid, at);
                    if found {
                        let _ = trigger.send(false);
                    }
                    found
                }
            });
            // A quick turn that changed files did real work after all: it is done.
            if quick_reply && matches!(job.await, Ok(true)) {
                let changed = crate::changes::stats_for(&id, Some(now)).map_or(false, |c| c.files > 0);
                if changed {
                    self.upgrade_reply_to_done(&id, now).await;
                }
            }
        }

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

    /// A quick turn turned out to have changed files: it gets its "完成" after all.
    async fn upgrade_reply_to_done(&self, id: &str, finished_at: i64) {
        let chime = {
            let mut core = self.core.write().await;
            let Some(task) = core
                .tasks
                .iter_mut()
                .find(|t| t.id == id && t.outcome == "reply" && t.finished_at == Some(finished_at))
            else {
                return;
            };
            task.outcome = "done".into();
            task.acknowledged = false;
            (core.settings.sound_enabled && !is_in_dnd(&core.settings)).then_some(core.settings.sound_volume)
        };
        if let Some(volume) = chime {
            self.device.send(DeviceCommand::PlayChime { kind: ChimeKind::Done, volume }).await;
        }
        let _ = self.render_trigger_tx.send(false);
    }

    /// Marks one finished / failed task as seen (the speaker's "收下" / "知道了").
    pub async fn acknowledge_task(&self, id: &str, state: &str, updated_at: i64) -> bool {
        {
            let mut core = self.core.write().await;
            let core = &mut *core;
            let tasks = core.demo_tasks.as_mut().unwrap_or(&mut core.tasks);
            let Some(task) = tasks.iter_mut().find(|task| {
                task.id == id
                    && task.updated_at == updated_at
                    && matches!(task.status, AgentStatus::Done | AgentStatus::Error)
                    && crate::renderer::mascot::status_key(task.status) == state
            }) else {
                return false;
            };
            task.acknowledged = true;
        }
        let _ = self.render_and_push(true).await;
        true
    }

    /// Picks the buddy shown by every layout (from the speaker's buddy wheel or the Mac app).
    pub async fn set_buddy(&self, key: &str) -> bool {
        if !crate::models::BUDDIES.contains(&key) {
            return false;
        }
        {
            let mut core = self.core.write().await;
            if core.settings.buddy == key {
                return false;
            }
            core.settings.buddy = key.to_string();
            let _ = core.settings.save();
        }
        crate::renderer::mascot::set_buddy(key);
        let _ = self.render_and_push(true).await;
        true
    }

    pub async fn acknowledge_and_refresh(&self) {
        let on_gallery = self.core.read().await.current_page == PageKind::Gallery;
        if on_gallery {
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
                if matches!(task.status, AgentStatus::Done | AgentStatus::Error) {
                    task.acknowledged = true;
                }
            }
            if let Some(demo) = &mut core.demo_tasks {
                for task in demo {
                    if matches!(task.status, AgentStatus::Done | AgentStatus::Error) {
                        task.acknowledged = true;
                    }
                }
            }
        }
        self.refresh_quotas().await;
        let _ = self.render_and_push(true).await;
    }

    pub async fn reconnect_from_settings(&self) {
        let (mode, serial, auto_launch) = {
            let core = self.core.read().await;
            (
                core.settings.connection_mode,
                core.settings.usb_serial.clone(),
                core.settings.usb_auto_launch,
            )
        };
        self.device
            .send(DeviceCommand::ConfigureLink {
                mode,
                usb_serial: (!serial.trim().is_empty()).then_some(serial),
                usb_auto_launch: auto_launch,
            })
            .await;
    }

    /// A question left unanswered gets one more soft knock at 3 and at 10 minutes (the speaker
    /// shows how long it has waited). Only as the moment passes: a restart does not knock again
    /// for old waits.
    pub async fn remind_waiting(&self) {
        const AT: [i64; 2] = [3 * 60, 10 * 60];
        const GRACE: i64 = 60;
        static DONE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, (i64, usize)>>> =
            std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let now = Utc::now().timestamp();
        let (knock, volume) = {
            let core = self.core.read().await;
            let mut knock = false;
            let Ok(mut done) = DONE.lock() else { return };
            done.retain(|id, _| core.tasks.iter().any(|t| &t.id == id && t.status == AgentStatus::Waiting));
            // "轮到你了" after a finished reply is not knocked again; questions and approvals are.
            for t in core.tasks.iter().filter(|t| t.status == AgentStatus::Waiting && t.outcome != "turn") {
                let age = now - t.updated_at;
                let level = AT.iter().filter(|&&a| age >= a).count();
                let entry = done.entry(t.id.clone()).or_insert((t.updated_at, 0));
                if entry.0 != t.updated_at {
                    *entry = (t.updated_at, 0);
                }
                if level > entry.1 {
                    entry.1 = level;
                    knock |= age < AT[level - 1] + GRACE;
                }
            }
            let quiet = !core.settings.sound_enabled || is_in_dnd(&core.settings);
            (knock && !quiet, core.settings.sound_volume)
        };
        if knock {
            self.device
                .send(DeviceCommand::PlayChime { kind: ChimeKind::Waiting, volume })
                .await;
        }
    }

    pub async fn sweep_stale_working_tasks(&self) -> bool {
        let now = Utc::now().timestamp();
        let mut changed = false;
        let mut core = self.core.write().await;
        for task in &mut core.tasks {
            // "轮到你了" left unanswered, or background work the agent never came back from:
            // it settles into a quiet "已回复" instead of holding the speaker.
            let stale = match task.outcome.as_str() {
                "turn" => task.status == AgentStatus::Waiting && now - task.updated_at > crate::finish::TURN_STALE_SECS,
                "bg" => task.status == AgentStatus::Working && now - task.updated_at > crate::finish::BG_STALE_SECS,
                _ => false,
            };
            if stale {
                if task.outcome == "bg" {
                    crate::worklog::record(&task.id, &task.agent, AgentStatus::Done, task.updated_at, None);
                }
                task.status = AgentStatus::Done;
                task.outcome = "reply".into();
                task.action.clear();
                task.finished_at = Some(task.updated_at);
                task.acknowledged = true;
                changed = true;
                continue;
            }
            // Watchers read the agent's own record of whether a turn is still open; only hook
            // events (which can simply stop arriving) need the silence watchdog.
            if task.status == AgentStatus::Working
                && task.source == "hook"
                && now.saturating_sub(task.updated_at) > 30 * 60
            {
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
    mut settings: Settings,
) -> Result<AppSnapshot, String> {
    {
        let core = ctrl.core.read().await;
        settings
            .gift_card
            .restore_custom_audio_from(&core.settings.gift_card);
        // Paired speakers are kept by the Mac itself (learned on USB / Wi-Fi links, cleared with
        // forget_ble_speakers); a stale window must not overwrite them.
        settings.lx04_ble_speakers = core.settings.lx04_ble_speakers.clone();
    }
    let autostart_desired = settings.launch_at_login;
    let host_name = settings.host_name.clone();
    let mode = settings.connection_mode;
    let serial = settings.usb_serial.clone();
    let auto_launch = settings.usb_auto_launch;

    settings.migrate_buddy_theme();
    settings.save().map_err(|e| e.to_string())?;
    crate::quota::WORKBUDDY_MONTHLY_CREDITS
        .store(settings.workbuddy_monthly_credits, std::sync::atomic::Ordering::Relaxed);
    ctrl.ble_enabled.send_if_modified(|on| {
        let changed = *on != settings.lx04_bluetooth;
        *on = settings.lx04_bluetooth;
        changed
    });
    crate::renderer::mascot::set_buddy(&settings.buddy);
    crate::approvals::set_enabled(settings.speaker_approval);
    {
        let mut core = ctrl.core.write().await;
        core.settings = settings;
    }

    ctrl.device.server.set_host_name(host_name).await;
    ctrl.device
        .send(DeviceCommand::ConfigureLink {
            mode,
            usb_serial: (!serial.trim().is_empty()).then_some(serial),
            usb_auto_launch: auto_launch,
        })
        .await;
    ctrl.push_runtime_config().await;

    let autostart_mgr = app.autolaunch();
    if autostart_desired {
        let _ = autostart_mgr.enable();
    } else {
        let _ = autostart_mgr.disable();
    }

    let _ = ctrl.render_and_push(true).await;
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
    let (usb_serial, auto_launch) = {
        let mut core = ctrl.core.write().await;
        core.settings.device_ip = ip.trim().to_string();
        core.settings.connection_mode = mode;
        core.settings.auto_connect = true;
        let _ = core.settings.save();
        (core.settings.usb_serial.clone(), core.settings.usb_auto_launch)
    };
    ctrl.device
        .send(DeviceCommand::ConfigureLink {
            mode,
            usb_serial: (!usb_serial.trim().is_empty()).then_some(usb_serial),
            usb_auto_launch: auto_launch,
        })
        .await;
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn disconnect_device(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.device.send(DeviceCommand::Disconnect).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn set_lx04_brightness(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    brightness: u8,
) -> Result<AppSnapshot, String> {
    let clamped = brightness.clamp(5, 100);
    {
        let mut core = ctrl.core.write().await;
        core.settings.lx04_brightness = clamped;
        let _ = core.settings.save();
    }
    let cfg = Lx04RuntimeConfig {
        brightness: clamped,
        night_dim: false,
        standby_mode: ctrl.core.read().await.settings.standby_mode.clone(),
        keep_awake: true,
        gift_sealed: ctrl.device.current_state().gift_sealed,
        bt_speaker: ctrl.core.read().await.settings.lx04_bt_speaker,
        dlna: ctrl.core.read().await.settings.lx04_dlna,
    };
    ctrl.device.send(DeviceCommand::UpdateConfig(cfg)).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn probe_lx04_usb(
    ctrl: State<'_, Arc<AppController>>,
) -> Result<Lx04UsbProbeReport, String> {
    let res_dir = ctrl.resource_dir.clone();
    tokio::task::spawn_blocking(move || crate::lx04_adb::probe_lx04_usb(res_dir.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct ProvisionResult {
    serial: String,
    probe: Lx04UsbProbeReport,
    snapshot: AppSnapshot,
}

#[tauri::command]
async fn provision_lx04_usb(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    serial: Option<String>,
) -> Result<ProvisionResult, String> {
    let res_dir = ctrl.resource_dir.clone();
    let sync_port = ctrl.device.sync_port();
    let app_ev = app.clone();

    let chosen_serial = tokio::task::spawn_blocking(move || {
        crate::lx04_adb::provision_lx04(res_dir.as_deref(), serial.as_deref(), sync_port, |ev| {
            let _ = app_ev.emit("lx04-setup-progress", &ev);
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    {
        let mut core = ctrl.core.write().await;
        core.settings.usb_serial = chosen_serial.clone();
        let _ = core.settings.save();
    }

    let _ = ctrl.render_and_push(true).await;
    tokio::time::sleep(Duration::from_millis(650)).await;

    let res_dir2 = ctrl.resource_dir.clone();
    let probe =
        tokio::task::spawn_blocking(move || crate::lx04_adb::probe_lx04_usb(res_dir2.as_deref()))
            .await
            .map_err(|e| e.to_string())?;
    let snapshot = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snapshot);

    Ok(ProvisionResult {
        serial: chosen_serial,
        probe,
        snapshot,
    })
}

#[tauri::command]
async fn launch_lx04_app(
    ctrl: State<'_, Arc<AppController>>,
    serial: Option<String>,
) -> Result<String, String> {
    let res_dir = ctrl.resource_dir.clone();
    let sync_port = ctrl.device.sync_port();
    tokio::task::spawn_blocking(move || -> anyhow::Result<String> {
        let s = crate::lx04_adb::ensure_usb_reverse_tunnel(
            res_dir.as_deref(),
            serial.as_deref(),
            sync_port,
        )?;
        crate::lx04_adb::wake_and_launch_app(res_dir.as_deref(), Some(&s))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn uninstall_lx04_usb(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    serial: Option<String>,
) -> Result<String, String> {
    let res_dir = ctrl.resource_dir.clone();
    let msg = tokio::task::spawn_blocking(move || {
        crate::lx04_adb::uninstall_lx04(res_dir.as_deref(), serial.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    emit_state_update(&app, ctrl.inner().clone());
    Ok(msg)
}

#[tauri::command]
async fn refresh_now(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.refresh_quotas().await;
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn get_scene_preview(
    ctrl: State<'_, Arc<AppController>>,
) -> Result<serde_json::Value, String> {
    ctrl.scene_preview().await.map_err(|e| e.to_string())
}

/// Character art (stickers / blink patches) for the preview, as base64 PNG.
#[tauri::command]
fn get_scene_asset(name: String) -> Result<String, String> {
    crate::renderer::mascot::asset_bytes(&name)
        .map(png_to_base64)
        .ok_or_else(|| format!("unknown asset {name}"))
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

/// The legacy page a scene page corresponds to (pages the old flat-frame mode knows).
fn legacy_page(key: &str) -> Option<PageKind> {
    match key {
        "hero" => Some(PageKind::Overview),
        "today" => Some(PageKind::Timeline),
        "quota" => Some(PageKind::QuotaDetail),
        "gallery" => Some(PageKind::Gallery),
        _ => None,
    }
}

fn valid_scene_page(key: &str) -> bool {
    !key.is_empty() && key.len() <= 24 && key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

/// Forget the speakers Bluetooth may connect to (each pairs again on its next USB / Wi-Fi link).
#[tauri::command]
async fn forget_ble_speakers(app: AppHandle, ctrl: State<'_, Arc<AppController>>) -> Result<AppSnapshot, String> {
    {
        let mut core = ctrl.core.write().await;
        core.settings.lx04_ble_speakers.clear();
        core.settings.save().map_err(|e| e.to_string())?;
    }
    let _ = ctrl.ble_paired.send(Vec::new());
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

/// The Mac preview was turned to `key`: remember it and turn the speaker there too.
#[tauri::command]
async fn set_scene_page(ctrl: State<'_, Arc<AppController>>, key: String) -> Result<(), String> {
    if !valid_scene_page(&key) {
        return Err("unknown page".into());
    }
    {
        let mut core = ctrl.core.write().await;
        if core.scene_page == key {
            return Ok(());
        }
        core.scene_page = key.clone();
        if let Some(p) = legacy_page(&key) {
            core.current_page = p;
        }
    }
    ctrl.device.send(DeviceCommand::ShowPage(key)).await;
    Ok(())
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
        "clear && echo '=== 小爱 LX04 AI 伴侣 · Antigravity 账号登录引导 ===' && echo '请按下方提示完成 Google 账号登录；登录成功后输入 /exit 退出本窗口，再回到伴侣点【我已登录，刷新检测】即可。' && echo '' && '{}'",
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
    let color_mode = ctrl.core.read().await.settings.display_color_mode;
    let png = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let (_item, bytes) = gallery.load_image_bytes(&id)?;
        let raw = crate::renderer::gallery::render_gallery_png(
            &renderer, &bytes, fit, tone, frame, &caption,
        )?;
        apply_display_color_mode(&raw, color_mode)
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

// ---------------------------------------------------------------------------
// Gift Card Studio & LX04 Persistent Gift Sealing Commands
// ---------------------------------------------------------------------------

#[tauri::command]
async fn preview_gift_card(
    ctrl: State<'_, Arc<AppController>>,
    gift_card: GiftCardConfig,
) -> Result<String, String> {
    let mut ctx = ctrl.build_render_context().await;
    ctx.page = PageKind::GiftCard;
    ctx.gift_card = gift_card;
    let renderer = ctrl.renderer.clone();
    let color_mode = ctrl.core.read().await.settings.display_color_mode;
    let png = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let raw = renderer.render_png(&ctx)?;
        apply_display_color_mode(&raw, color_mode)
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
    mut gift_card: GiftCardConfig,
) -> Result<AppSnapshot, String> {
    {
        let mut core = ctrl.core.write().await;
        gift_card.restore_custom_audio_from(&core.settings.gift_card);
        core.settings.gift_card = gift_card;
        core.current_page = PageKind::GiftCard;
        let _ = core.settings.save();
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
fn list_gift_music_cmd() -> Vec<crate::gift_audio::GiftMusicTrackInfo> {
    crate::gift_audio::builtin_tracks()
}

#[tauri::command]
async fn get_gift_music_preview_cmd(
    ctrl: State<'_, Arc<AppController>>,
    music_id: String,
) -> Result<String, String> {
    let id = music_id.trim();
    if id == "custom" {
        let core = ctrl.core.read().await;
        return core
            .settings
            .gift_card
            .custom_audio_base64
            .clone()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "还没有导入自定义开箱音乐".to_string());
    }
    crate::gift_audio::builtin_track_data_url(id)
        .ok_or_else(|| format!("未找到内置开箱音乐：{music_id}"))
}

#[tauri::command]
async fn import_custom_gift_audio_cmd(
    filename: String,
    data_base64: String,
    trim_to_15s: bool,
) -> Result<crate::gift_audio::PreparedCustomAudio, String> {
    tokio::task::spawn_blocking(move || {
        crate::gift_audio::prepare_custom_audio(&filename, &data_base64, trim_to_15s)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Persistently seals an 800x480 gift card + ONLY the single selected opening audio track onto LX04
/// internal flash, enables boot unboxing screen, and unpairs the sender's Mac.
#[tauri::command]
async fn seal_gift_card_to_lx04(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    mut gift_card: GiftCardConfig,
) -> Result<AppSnapshot, String> {
    {
        let core = ctrl.core.read().await;
        gift_card.restore_custom_audio_from(&core.settings.gift_card);
    }
    let title = gift_card.title.clone();
    let signature = gift_card.signature.clone();
    let resolved_audio = crate::gift_audio::resolve_gift_audio_payload(&gift_card);
    {
        let mut core = ctrl.core.write().await;
        core.settings.gift_card = gift_card.clone();
        core.current_page = PageKind::GiftCard;
        let _ = core.settings.save();
    }

    let mut ctx = ctrl.build_render_context().await;
    ctx.page = PageKind::GiftCard;
    ctx.gift_card = gift_card;
    let renderer = ctrl.renderer.clone();
    let color_mode = ctrl.core.read().await.settings.display_color_mode;
    let (png, layers) = tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<u8>, Option<Vec<u8>>)> {
        let raw = renderer.render_png(&ctx)?;
        let png = apply_display_color_mode(&raw, color_mode)?;
        // The card still works as one picture if its layers cannot be made.
        let layers = renderer
            .render_gift_layers(&ctx.gift_card, color_mode)
            .map_err(|e| tracing::warn!("gift layers: {e:#}"))
            .ok()
            .flatten();
        Ok((png, layers))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    {
        let mut core = ctrl.core.write().await;
        core.last_preview_png = png.clone();
        core.last_updated = Utc::now().timestamp();
    }

    ctrl.device
        .send(DeviceCommand::SealGiftCard {
            png,
            title,
            signature,
            audio: resolved_audio,
            layers,
        })
        .await;

    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

/// Live-rehearses the full unboxing experience (800x480 card + 0.8s delayed offline audio + volume
/// calibration) on the connected LX04 speaker WITHOUT locking boot or unpairing the sender's Mac.
#[tauri::command]
async fn rehearse_gift_on_lx04(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    mut gift_card: GiftCardConfig,
) -> Result<AppSnapshot, String> {
    {
        let core = ctrl.core.read().await;
        gift_card.restore_custom_audio_from(&core.settings.gift_card);
    }
    let title = gift_card.title.clone();
    let signature = gift_card.signature.clone();
    let resolved_audio = crate::gift_audio::resolve_gift_audio_payload(&gift_card);
    {
        let mut core = ctrl.core.write().await;
        core.settings.gift_card = gift_card.clone();
        let _ = core.settings.save();
    }

    let mut ctx = ctrl.build_render_context().await;
    ctx.page = PageKind::GiftCard;
    ctx.gift_card = gift_card;
    let renderer = ctrl.renderer.clone();
    let color_mode = ctrl.core.read().await.settings.display_color_mode;
    let (png, layers) = tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<u8>, Option<Vec<u8>>)> {
        let raw = renderer.render_png(&ctx)?;
        let png = apply_display_color_mode(&raw, color_mode)?;
        // The card still works as one picture if its layers cannot be made.
        let layers = renderer
            .render_gift_layers(&ctx.gift_card, color_mode)
            .map_err(|e| tracing::warn!("gift layers: {e:#}"))
            .ok()
            .flatten();
        Ok((png, layers))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    ctrl.device
        .send(DeviceCommand::RehearseGiftCard {
            png,
            title,
            signature,
            audio: resolved_audio,
            layers,
        })
        .await;

    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

#[tauri::command]
async fn clear_gift_card_on_lx04(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
) -> Result<AppSnapshot, String> {
    ctrl.device.send(DeviceCommand::ClearGiftCard).await;
    {
        let mut core = ctrl.core.write().await;
        if core.current_page == PageKind::GiftCard {
            core.current_page = PageKind::Overview;
        }
    }
    let _ = ctrl.render_and_push(true).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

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
        "gift" => ChimeKind::Gift,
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
    apply_demo_scenario(&ctrl, &scenario).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

/// Made-up tasks and quotas instead of the live ones ("off" goes back to live). Also applied at
/// launch from `LX04_DEMO=<scenario>`, e.g. `showcase` for screenshots with nothing real on them.
async fn apply_demo_scenario(ctrl: &AppController, scenario: &str) {
    let now = Utc::now().timestamp();
    let sample_quotas = crate::demo::showcase_quotas(now);

    {
        let mut core = ctrl.core.write().await;
        match scenario {
            "off" | "live" => {
                core.demo_tasks = None;
                core.demo_quotas = None;
            }
            "working_2" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-w".into(),
                    agent: "Codex".into(),
                    workspace: "lx04-companion".into(),
                    title: "重构 800×480 全彩渲染与动效".into(),
                    detail: "cargo test --release".into(),
                    status: AgentStatus::Working,
                    started_at: now - 195,
                    updated_at: now,
                    finished_at: None,
                    acknowledged: false,
                    pid: None,
                    source: "demo".into(),
                    ..Default::default()
                }]);
                core.demo_quotas = Some(sample_quotas[..2].to_vec());
            }
            "done_3" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-d".into(),
                    agent: "Antigravity".into(),
                    workspace: "ai_display".into(),
                    title: "完成小爱 LX04 伴侣与 APK 打包".into(),
                    detail: "全部测试通过".into(),
                    status: AgentStatus::Done,
                    started_at: now - 420,
                    updated_at: now - 15,
                    finished_at: Some(now - 15),
                    acknowledged: false,
                    pid: None,
                    source: "demo".into(),
                    ..Default::default()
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
                    ..Default::default()
                }]);
                core.demo_quotas = Some(sample_quotas[..1].to_vec());
            }
            "zen_0" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(vec![AgentTask {
                    id: "demo-idle".into(),
                    agent: "Codex".into(),
                    workspace: "desk-app".into(),
                    title: "优化夜间护眼亮度曲线".into(),
                    detail: String::new(),
                    status: AgentStatus::Done,
                    started_at: now - 1800,
                    updated_at: now - 1200,
                    finished_at: Some(now - 1200),
                    acknowledged: true,
                    pid: None,
                    source: "demo".into(),
                    ..Default::default()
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
                        ..Default::default()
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
                        ..Default::default()
                    },
                ]);
                core.demo_quotas = Some(sample_quotas[..2].to_vec());
            }
            "showcase" => {
                core.current_page = PageKind::Overview;
                core.demo_tasks = Some(crate::demo::showcase_tasks(now));
                core.demo_quotas = Some(sample_quotas.clone());
            }
            _ => {}
        }
    }

    let _ = ctrl.render_and_push(true).await;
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

/// Picks the buddy every layout uses (also reachable from the speaker's buddy wheel).
#[tauri::command]
async fn set_buddy(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    buddy: String,
) -> Result<AppSnapshot, String> {
    if !crate::models::BUDDIES.contains(&buddy.as_str()) {
        return Err(format!("unknown buddy {buddy}"));
    }
    ctrl.set_buddy(&buddy).await;
    let snap = ctrl.snapshot().await;
    let _ = app.emit("state-updated", &snap);
    Ok(snap)
}

/// Marks one finished / failed task as seen (the focus card's "收下" / "知道了").
#[tauri::command]
async fn acknowledge_task(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    id: String,
    state: String,
    updated_at: i64,
) -> Result<AppSnapshot, String> {
    if !ctrl.acknowledge_task(&id, &state, updated_at).await {
        return Err("任务已更新，请重新查看".into());
    }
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
    crate::renderer::mascot::set_buddy(&ctrl.core.read().await.settings.buddy);
    let result = tokio::task::spawn_blocking(move || {
        let mut map = std::collections::HashMap::new();
        let sample_tasks = vec![AgentTask {
            id: "thumb-w".into(),
            agent: "Codex".into(),
            workspace: "lx04-app".into(),
            title: "优化 800×480 彩屏动效".into(),
            detail: "cargo test --release".into(),
            status: AgentStatus::Working,
            started_at: now - 180,
            updated_at: now,
            finished_at: None,
            acknowledged: false,
            pid: None,
            source: "preview".into(),
            ..Default::default()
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
                    transport: Some("wifi".into()),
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

#[tauri::command]
async fn quit_app(app: AppHandle, ctrl: State<'_, Arc<AppController>>) -> Result<(), String> {
    ctrl.device.shutdown_and_wait(Duration::from_millis(600)).await;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri Application Entry
// ---------------------------------------------------------------------------

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter("info")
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
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let resource_dir = app.path().resource_dir().ok();
            let renderer = Arc::new(EInkRenderer::default_with_bundled_fonts(
                resource_dir.as_deref(),
            ));
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
            let quota_registry = Arc::new(QuotaRegistry::default_for_home(
                home.clone(),
                Settings::claude_cache_path(),
            ));

            let settings = Settings::load();
            crate::quota::WORKBUDDY_MONTHLY_CREDITS
                .store(settings.workbuddy_monthly_credits, std::sync::atomic::Ordering::Relaxed);
            let (dev_ev_tx, mut dev_ev_rx) = mpsc::unbounded_channel::<DeviceCallbackEvent>();
            let (render_tx, mut render_rx) = mpsc::unbounded_channel::<bool>();

            let device = spawn_device_manager(
                settings.host_id.clone(),
                settings.host_name.clone(),
                resource_dir.clone(),
                settings.connection_mode,
                (!settings.usb_serial.trim().is_empty()).then_some(settings.usb_serial.clone()),
                settings.usb_auto_launch,
                dev_ev_tx,
            );
            let gallery = Arc::new(GalleryStore::default_system());

            // Bluetooth bridge: tunnels the speaker's BLE link into the sync server.
            let (ble_enabled, ble_enabled_rx) = tokio::sync::watch::channel(settings.lx04_bluetooth);
            let (ble_status_tx, ble_status) =
                tokio::sync::watch::channel(crate::ble_bridge::BleStatus::Off);
            let (ble_paired, ble_paired_rx) =
                tokio::sync::watch::channel(ble_tags(&settings.lx04_ble_speakers));
            let ble_port = device.sync_port();
            tauri::async_runtime::spawn(crate::ble_bridge::run(
                ble_port,
                ble_enabled_rx,
                ble_paired_rx,
                ble_status_tx,
            ));

            let controller = Arc::new(AppController {
                core: RwLock::new(CoreState {
                    settings: settings.clone(),
                    current_page: PageKind::Overview,
                    scene_page: "hero".into(),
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
                resource_dir,
                render_trigger_tx: render_tx,
                render_gen: std::sync::atomic::AtomicU64::new(0),
                preview_cache: std::sync::Mutex::new(None),
                ble_enabled,
                ble_status,
                ble_paired,
            });
            if let Ok(scenario) = std::env::var("LX04_DEMO") {
                let ctrl = controller.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    apply_demo_scenario(&ctrl, &scenario).await;
                });
            }

            // Let the window know when the Bluetooth link comes and goes.
            {
                let ctrl = controller.clone();
                let handle = app.handle().clone();
                let mut rx = controller.ble_status.clone();
                tauri::async_runtime::spawn(async move {
                    while rx.changed().await.is_ok() {
                        let snap = ctrl.snapshot().await;
                        let _ = handle.emit("state-updated", &snap);
                    }
                });
            }

            app.manage(controller.clone());

            // 1. Register macOS sleep listener -> gracefully put LX04 into calm Standby Clock!
            let ctrl_sleep = controller.clone();
            let ctrl_wake = controller.clone();
            sleep_monitor::install_macos_sleep_listener(
                move || {
                    ctrl_sleep.device.request_shutdown_now();
                },
                move || {
                    let ctrl = ctrl_wake.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        ctrl.reconnect_from_settings().await;
                        ctrl.push_runtime_config().await;
                        let _ = ctrl.render_and_push(true).await;
                    });
                },
            );

            // 2. Build macOS Menubar Tray Icon + Menu
            let open_item = MenuItem::with_id(
                app,
                "open",
                "打开小爱 LX04 主界面",
                true,
                None::<&str>,
            )?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let make_theme_item = |t: &EInkTheme| {
                MenuItem::with_id(app, format!("theme_{}", t.key()), t.label(), true, None::<&str>)
            };
            let featured_items = EInkTheme::featured()
                .iter()
                .map(make_theme_item)
                .collect::<Result<Vec<_>, _>>()?;
            let theme_item_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = featured_items
                .iter()
                .map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
                .collect();
            let theme_submenu =
                Submenu::with_items(app, "切换彩屏风格", true, &theme_item_refs)?;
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
                MenuItem::with_id(app, "disconnect", "让小爱进入待机时钟", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(
                app,
                "quit",
                "彻底退出小爱 LX04 AI 伴侣",
                true,
                Some("CmdOrCtrl+Q"),
            )?;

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
            let _tray = TrayIconBuilder::with_id("lx04-tray")
                .icon_templated(tray_image)
                .tooltip("小爱 LX04 AI 桌搭伴侣")
                .menu(&tray_menu)
                .show_menu_on_left_click(true)
                .on_menu_event(move |app, event| {
                    let ctrl = ctrl_tray.clone();
                    match event.id.as_ref() {
                        "open" => show_and_activate_main_window(app),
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
                                ctrl.device.send(DeviceCommand::Disconnect).await;
                                emit_state_update(&app_h, ctrl);
                            });
                        }
                        "quit" => {
                            let app_h = app.clone();
                            tauri::async_runtime::spawn(async move {
                                ctrl.device.shutdown_and_wait(Duration::from_millis(600)).await;
                                app_h.exit(0);
                            });
                        }
                        _ => {}
                    }
                })
                .build(app)?;

            if let Some(win) = app.get_webview_window("main") {
                let win_clone = win.clone();
                win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                });
            }

            show_and_activate_main_window(app.handle());

            let app_handle = app.handle().clone();

            crate::hooks::refresh_installed_scripts(&HookPaths::default_system());

            // 3a. Local Agent Hook HTTP Server (127.0.0.1:47890)
            let ctrl_http = controller.clone();
            let app_http = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let (tx, mut rx) = mpsc::unbounded_channel::<IncomingAgentEvent>();
                crate::approvals::set_enabled(ctrl_http.core.read().await.settings.speaker_approval);
                let _ = tokio::task::spawn_blocking(|| {
                    match crate::hooks::upgrade_installed_hooks(&HookPaths::default_system()) {
                        Ok(true) => tracing::info!("Claude Code hooks upgraded (speaker approval)"),
                        Ok(false) => {}
                        Err(e) => tracing::warn!("hook upgrade failed: {e}"),
                    }
                })
                .await;
                // A permission request arrived or was answered: the speaker shows it right away.
                let ctrl_ap = ctrl_http.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        crate::approvals::CHANGED.notified().await;
                        let _ = ctrl_ap.render_and_push(true).await;
                    }
                });
                match spawn_event_server(DEFAULT_EVENT_PORT, tx).await {
                    Ok(bound_port) => {
                        ctrl_http.core.write().await.hook_port = bound_port;
                    }
                    Err(err) => {
                        tracing::error!("Failed to start local hook HTTP server: {}", err);
                    }
                }
                while let Some(mut ev) = rx.recv().await {
                    // Reading a transcript is file I/O; keep it off the async workers.
                    ev = tokio::task::spawn_blocking(move || {
                        crate::agent_text::enrich_hook_event(&mut ev);
                        ev
                    })
                    .await
                    .unwrap_or_default();
                    if ev.agent.is_empty() {
                        continue;
                    }
                    ctrl_http.ingest_agent_event(ev, "hook").await;
                    emit_state_update(&app_http, ctrl_http.clone());
                }
            });

            // 3b. Snappy LCD debounced render & push loop (400ms coalesce)
            let ctrl_render = controller.clone();
            let app_render = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                ctrl_render.refresh_quotas().await;
                ctrl_render.push_runtime_config().await;
                let _ = ctrl_render.render_and_push(true).await;
                emit_state_update(&app_render, ctrl_render.clone());

                while let Some(mut force) = render_rx.recv().await {
                    if !force {
                        let deadline = tokio::time::Instant::now() + Duration::from_millis(400);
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

            // 3c. Device callbacks (LX04 touchscreen gestures + connect/disconnect events)
            let ctrl_dev = controller.clone();
            let app_dev = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut was_connected = false;
                while let Some(ev) = dev_ev_rx.recv().await {
                    match ev {
                        DeviceCallbackEvent::StateChanged(st) => {
                            let is_conn = st.status == DeviceLinkStatus::Connected;
                            if is_conn && st.transport.as_deref().is_some_and(|t| t != "ble") {
                                if let Some(id) = st.device_id.as_deref().filter(|d| !d.is_empty()) {
                                    ctrl_dev.remember_ble_speaker(id).await;
                                }
                            }
                            if is_conn && !was_connected {
                                ctrl_dev.push_runtime_config().await;
                                let _ = ctrl_dev.render_and_push(true).await;
                            }
                            was_connected = is_conn;
                            emit_state_update(&app_dev, ctrl_dev.clone());
                        }
                        DeviceCallbackEvent::TouchAction { action, value } => {
                            let has_gallery = !ctrl_dev.gallery.load_items().is_empty();
                            match action.as_str() {
                                "next_page" => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.current_page =
                                            core.current_page.cycle_next_with_gallery(has_gallery);
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                "prev_page" => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.current_page =
                                            core.current_page.cycle_prev_with_gallery(has_gallery);
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                "next_theme" => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.settings.theme = core.settings.theme.cycle_next();
                                        let _ = core.settings.save();
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                "prev_theme" => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.settings.theme = core.settings.theme.cycle_prev();
                                        let _ = core.settings.save();
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                "confirm" => {
                                    ctrl_dev.acknowledge_and_refresh().await;
                                }
                                "brightness" => {
                                    if let Some(v) = value {
                                        let clamped = (v as i32).clamp(5, 100) as u8;
                                        let mut core = ctrl_dev.core.write().await;
                                        core.settings.lx04_brightness = clamped;
                                        let _ = core.settings.save();
                                    }
                                }
                                a if a.starts_with("buddy:") => {
                                    ctrl_dev.set_buddy(&a["buddy:".len()..]).await;
                                }
                                a if a.starts_with("page:") => {
                                    // The speaker was turned to a page: the preview follows; no echo back.
                                    let key = a["page:".len()..].to_string();
                                    if valid_scene_page(&key) {
                                        {
                                            let mut core = ctrl_dev.core.write().await;
                                            core.scene_page = key.clone();
                                            if let Some(p) = legacy_page(&key) {
                                                core.current_page = p;
                                            }
                                        }
                                        let _ = app_dev.emit("lx04-page", &key);
                                    }
                                }
                                a if a.starts_with("sound:") || a.starts_with("volume:") => {
                                    // The cockpit's sound toggle and volume knob.
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        if let Some(v) = a.strip_prefix("sound:") {
                                            core.settings.sound_enabled = v == "on";
                                        } else if let Some(v) = a.strip_prefix("volume:").and_then(|v| v.parse::<u8>().ok()) {
                                            core.settings.sound_volume = v.min(100);
                                        }
                                        let _ = core.settings.save();
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                a if a.starts_with("approve:") => {
                                    let mut parts = a["approve:".len()..].splitn(2, ':');
                                    if let (Some(id), Some(d)) = (parts.next(), parts.next()) {
                                        let d = if d == "allow" {
                                            crate::approvals::Decision::Allow
                                        } else {
                                            crate::approvals::Decision::Deny
                                        };
                                        crate::approvals::answer(id, d);
                                    }
                                }
                                a if a.starts_with("ack:") => {
                                    let mut parts = a["ack:".len()..].splitn(3, ':');
                                    if let (Some(state), Some(updated_at), Some(id)) =
                                        (parts.next(), parts.next(), parts.next())
                                    {
                                        if let Ok(updated_at) = updated_at.parse() {
                                            ctrl_dev.acknowledge_task(id, state, updated_at).await;
                                        }
                                    }
                                }
                                "unbox_dismissed" => {
                                    {
                                        let mut core = ctrl_dev.core.write().await;
                                        core.current_page = PageKind::Overview;
                                    }
                                    let _ = ctrl_dev.render_and_push(true).await;
                                }
                                _ => {}
                            }
                            emit_state_update(&app_dev, ctrl_dev.clone());
                        }
                        DeviceCallbackEvent::FramePushed { .. } => {
                            emit_state_update(&app_dev, ctrl_dev.clone());
                        }
                    }
                }
            });

            // 3d. Quota polling + Codex & Cindy Watchers + Night-Dim schedule + Stale watchdog
            let ctrl_poll = controller.clone();
            let app_poll = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut codex_watcher = CodexSessionWatcher::new(home.join(".codex"));
                let mut cindy_watcher = CindySessionWatcher::new(home.clone());
                let mut agy_watcher =
                    crate::antigravity_watcher::AntigravityWatcher::new(home.join(".gemini/antigravity"));
                let mut wb_watcher = crate::workbuddy_watcher::WorkBuddyWatcher::new(home.join(".workbuddy"));
                let mut claude_watcher = crate::claude_watcher::ClaudeSessionWatcher::new(home.join(".claude"));
                // Claude Code's hooks, when installed, report the same sessions in more detail.
                let mut claude_hooked = false;
                // Today's earlier Cindy turns go into the work log once a day (and at start).
                let mut backfilled_day: i64 = -1;
                let mut last_hook_check: Option<tokio::time::Instant> = None;
                let mut last_quota_poll = tokio::time::Instant::now();
                let mut last_minute_tick = tokio::time::Instant::now();
                let mut last_night_dim: Option<bool> = None;
                let mut tick = tokio::time::interval(Duration::from_secs(4));

                loop {
                    tick.tick().await;

                    let (follow_codex, follow_cindy, follow_agy, follow_wb, follow_claude, poll_secs, night_now) = {
                        let core = ctrl_poll.core.read().await;
                        (
                            core.settings.codex_auto_follow,
                            core.settings.cindy_auto_follow,
                            core.settings.antigravity_auto_follow,
                            core.settings.workbuddy_auto_follow,
                            core.settings.claude_auto_follow,
                            core.settings.poll_interval_secs.max(30),
                            is_in_night_dim(&core.settings),
                        )
                    };

                    if last_night_dim != Some(night_now) {
                        last_night_dim = Some(night_now);
                        ctrl_poll.push_runtime_config().await;
                    }

                    if follow_codex {
                        let events = codex_watcher.scan();
                        for ev in events {
                            ctrl_poll.ingest_agent_event(ev, "codex_session").await;
                        }
                    }

                    if follow_claude {
                        if last_hook_check.map_or(true, |t| t.elapsed() >= Duration::from_secs(30)) {
                            last_hook_check = Some(tokio::time::Instant::now());
                            claude_hooked = crate::hooks::inspect_hooks(&HookPaths::default_system()).claude_hook_configured;
                        }
                        if !claude_hooked {
                            for ev in claude_watcher.scan() {
                                ctrl_poll.ingest_agent_event(ev, "claude_session").await;
                            }
                        }
                    }

                    if follow_cindy {
                        let day = chrono::Datelike::num_days_from_ce(&chrono::Local::now().date_naive()) as i64;
                        if day != backfilled_day {
                            backfilled_day = day;
                            let since = chrono::Local::now()
                                .date_naive()
                                .and_hms_opt(0, 0, 0)
                                .and_then(|d| d.and_local_timezone(chrono::Local).single())
                                .map(|d| d.timestamp())
                                .unwrap_or_else(|| Utc::now().timestamp() - 86_400);
                            let home_b = home.clone();
                            if let Ok(turns) = tokio::task::spawn_blocking(move || crate::cindy_watcher::turns_since(&home_b, since)).await {
                                crate::worklog::backfill("Cindy", &turns);
                            }
                        }
                        let events = cindy_watcher.scan();
                        for ev in events {
                            ctrl_poll.ingest_agent_event(ev, "cindy_session").await;
                        }
                    }

                    if follow_agy {
                        let events = agy_watcher.scan();
                        for ev in events {
                            ctrl_poll.ingest_agent_event(ev, "antigravity_session").await;
                        }
                    }

                    if follow_wb {
                        let events = wb_watcher.scan();
                        for ev in events {
                            ctrl_poll.ingest_agent_event(ev, "workbuddy_session").await;
                        }
                    }

                    if ctrl_poll.sweep_stale_working_tasks().await {
                        let _ = ctrl_poll.render_trigger_tx.send(false);
                    }
                    ctrl_poll.remind_waiting().await;

                    // Refresh clock & LAN discovery list every 30s
                    if last_minute_tick.elapsed() >= Duration::from_secs(30) {
                        last_minute_tick = tokio::time::Instant::now();
                        let _ = ctrl_poll.render_trigger_tx.send(false);
                        emit_state_update(&app_poll, ctrl_poll.clone());
                    }

                    if last_quota_poll.elapsed() >= Duration::from_secs(poll_secs) {
                        last_quota_poll = tokio::time::Instant::now();
                        ctrl_poll.refresh_quotas().await;
                        let _ = ctrl_poll.render_trigger_tx.send(false);
                        emit_state_update(&app_poll, ctrl_poll.clone());
                    }
                }
            });

            // (3e. The per-second "working" re-render loop is gone: the speaker and the window's
            // preview animate on their own, so the Mac only redraws when the data changes, plus
            // the 30 s clock tick below.)

            // 3f. Photo Wall Slideshow Loop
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

    let builder = builder.invoke_handler(tauri::generate_handler![
        get_snapshot,
        save_settings,
        connect_device,
        disconnect_device,
        set_lx04_brightness,
        probe_lx04_usb,
        provision_lx04_usb,
        launch_lx04_app,
        uninstall_lx04_usb,
        refresh_now,
        set_page,
        set_scene_page,
        forget_ble_speakers,
        get_scene_preview,
        get_scene_asset,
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
        list_gift_music_cmd,
        get_gift_music_preview_cmd,
        import_custom_gift_audio_cmd,
        rehearse_gift_on_lx04,
        seal_gift_card_to_lx04,
        clear_gift_card_on_lx04,
        get_gift_card_thumbnails,
        test_chime,
        set_demo_scenario,
        cycle_theme,
        get_theme_thumbnails,
        set_buddy,
        acknowledge_task,
        quit_app,
    ]);

    builder
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| match event {
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                show_and_activate_main_window(app_handle);
            }
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                if let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() {
                    ctrl.device.request_shutdown_now();
                }
            }
            _ => {}
        });
}
