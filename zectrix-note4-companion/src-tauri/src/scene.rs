//! Layered "scene" for the LX04: instead of only pushing one flat picture, the Mac sends the
//! overview as a background picture plus a small JSON description of everything that moves
//! (character, quotas, today's work, status). The speaker composes and animates it locally, so
//! swiping and motion never wait on the network.

use anyhow::Result;
use chrono::{Local, TimeZone};
use serde_json::{json, Value};

use crate::models::{AgentStatus, AgentTask, DisplayColorMode, PageKind, ProviderQuota, RenderContext};
use crate::renderer::{apply_display_color_mode, mascot, EInkRenderer};

/// Bumped when the JSON shape changes in a way old APKs cannot read.
pub const SCENE_VERSION: u32 = 1;

pub struct SceneOutput {
    pub json: Vec<u8>,
    /// Named background pictures (`hero`, `gallery`) referenced from the JSON.
    pub layers: Vec<(String, Vec<u8>)>,
    /// Content hash excluding the timestamp; unchanged scenes are not re-announced.
    pub fingerprint: u64,
}

/// Speaker-side behaviour switches: UI sounds follow the chime settings (and stay quiet during
/// do-not-disturb), and the characters go to sleep during the night-dim window.
pub fn prefs_value(settings: &crate::models::Settings) -> serde_json::Value {
    let window = |on: bool, a: u8, b: u8| if on { json!([a, b]) } else { serde_json::Value::Null };
    json!({
        "sound": settings.sound_enabled,
        "volume": settings.sound_volume,
        "dnd": window(settings.dnd_enabled, settings.dnd_start_hour, settings.dnd_end_hour),
        "night": window(settings.night_dim_enabled, settings.night_dim_start_hour, settings.night_dim_end_hour),
        // The Mac's UTC offset, so quiet hours follow the Mac's clock even if the speaker's
        // time zone is set differently.
        "tz": chrono::Local::now().offset().local_minus_utc(),
        // Light / dark / auto for layouts the speaker draws itself.
        "scheme": settings.color_scheme.key(),
    })
}

/// Builds the scene. `gallery` is the already-rendered active gallery picture, if any.
pub fn build(
    ctx: &RenderContext,
    renderer: &EInkRenderer,
    color_mode: DisplayColorMode,
    gallery: Option<Vec<u8>>,
    hero_hint: Option<Vec<u8>>,
    prefs: serde_json::Value,
) -> Result<SceneOutput> {
    let mut hero_ctx = ctx.clone();
    hero_ctx.page = PageKind::Overview;
    // The speaker animates locally; the Mac's 1 fps prop frames would only re-send the picture.
    hero_ctx.anim_frame = 0;
    let character = mascot::hero_character(&hero_ctx);
    // `hero_hint` is the overview frame just rendered for the legacy path; reuse it when the
    // overview has no character to lift out.
    let hero_png = match hero_hint {
        Some(png) if character.is_none() && ctx.anim_frame == 0 => png,
        _ => {
            let raw = if character.is_some() {
                mascot::with_layered_character(|| renderer.render_png(&hero_ctx))?
            } else {
                renderer.render_png(&hero_ctx)?
            };
            apply_display_color_mode(&raw, color_mode)?
        }
    };

    let dark = prefs.get("scheme").and_then(|v| v.as_str()) == Some("dark");
    let palette = crate::renderer::focus::palette_value(ctx.theme, dark)
        .or_else(|| mascot::theme_palette_value(ctx.theme))
        .unwrap_or_else(|| derive_palette(&hero_png));
    // One buddy for every layout; the old per-character themes only decide the overview art.
    let companion = mascot::theme_character(ctx.theme).unwrap_or_else(mascot::buddy_key);

    let mut pages = vec!["hero", "today", "quota", "companion"];
    if gallery.is_some() {
        pages.push("gallery");
    }

    let value = json!({
        "v": SCENE_VERSION,
        "now": ctx.now_ts,
        "theme": ctx.theme.key(),
        "theme_label": ctx.theme.label(),
        "palette": palette,
        "pages": pages,
        "status": status_value(ctx),
        "character": character,
        "companion": companion,
        "buddy": mascot::buddy_key(),
        // Which page the speaker draws for "hero": the Mac picture, or its own focus card.
        "hero_kind": crate::renderer::native::hero_kind(ctx.theme),
        "jobs": crate::renderer::focus::jobs_value(ctx),
        // 伙伴小屋 painted art available on this Mac.
        "room": if ctx.theme == crate::models::EInkTheme::Room { crate::room_art::scene_value() } else { Value::Null },
        // A permission request waiting for 允许 / 拒绝 on the speaker (null when none).
        "approval": crate::approvals::scene_value(),
        // Where each job sits on the hero picture, so its words can be tapped (classic themes).
        "hot": if crate::renderer::native::hero_kind(ctx.theme) != "picture" {
            json!([])
        } else {
            crate::renderer::hotspots::job_hotspots(renderer, &hero_ctx)
        },
        // Dense job boards: the speaker keeps its overlay pill off them.
        "dense": false,
        "characters": mascot::character_catalog(),
        "asset_rev": mascot::asset_rev(),
        // Minute resolution: the device extends running work with its own clock.
        "today": today_value(&ctx.tasks, ctx.now_ts - ctx.now_ts.rem_euclid(60)),
        "quotas": ctx.active_quotas.iter().map(quota_value).collect::<Vec<_>>(),
        "prefs": prefs,
    });

    let fingerprint = {
        use std::hash::{Hash, Hasher};
        let mut v = value.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove("now");
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        v.to_string().hash(&mut h);
        h.finish()
    };
    let mut layers = vec![("hero".to_string(), hero_png)];
    if let Some(g) = gallery {
        layers.push(("gallery".to_string(), g));
    }
    Ok(SceneOutput {
        json: serde_json::to_vec(&value)?,
        layers,
        fingerprint,
    })
}

fn status_value(ctx: &RenderContext) -> Value {
    let active: Vec<&AgentTask> = ctx
        .tasks
        .iter()
        .filter(|t| matches!(t.status, AgentStatus::Working | AgentStatus::Waiting))
        .collect();
    let hero = ctx
        .tasks
        .iter()
        .find(|t| t.status == AgentStatus::Waiting)
        .or_else(|| ctx.tasks.iter().find(|t| t.status == AgentStatus::Working))
        .or_else(|| {
            ctx.tasks.iter().find(|t| {
                matches!(t.status, AgentStatus::Done | AgentStatus::Error) && !t.acknowledged
            })
        });
    match hero {
        Some(t) => json!({
            "state": mascot::status_key(t.status),
            "agent": t.agent,
            "title": t.title,
            "detail": t.detail,
            "since": t.started_at,
            "active": active.len(),
        }),
        None => json!({ "state": "idle", "active": 0 }),
    }
}

fn day_start(now: i64) -> i64 {
    let local = Local.timestamp_opt(now, 0).single().unwrap_or_else(Local::now);
    local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| Local.from_local_datetime(&d).single())
        .map(|d| d.timestamp())
        .unwrap_or(now - 86_400)
}

fn task_end(t: &AgentTask, now: i64) -> i64 {
    match t.status {
        AgentStatus::Working | AgentStatus::Waiting => now,
        _ => t.finished_at.unwrap_or(t.updated_at),
    }
}

/// Today's work from the recent task list: a 0–24 h ribbon of segments and headline numbers.
fn today_value(tasks: &[AgentTask], now: i64) -> Value {
    let start = day_start(now);
    let mut segments = Vec::new();
    let mut done = 0u32;
    let mut work_secs = 0i64;
    let mut longest = 0i64;
    for t in tasks {
        // Only real finishes: quick replies and stops halfway are not "完成".
        if t.status == AgentStatus::Done && crate::finish::is_real_done(&t.outcome) && task_end(t, now) >= start {
            done += 1;
        }
    }
    // Hours come from the work log: every turn counts, not only each session's latest one, and
    // a restart of this app keeps the day.
    crate::worklog::reconcile(tasks);
    for turn in crate::worklog::between(start, now) {
        let end = turn.end.unwrap_or(now);
        let dur = (end - turn.start).clamp(0, crate::worklog::MAX_TURN_SECS);
        work_secs += dur;
        longest = longest.max(dur);
        segments.push(json!({
            "agent": turn.agent,
            "state": mascot::status_key(turn.status),
            "start": turn.start,
            "end": end.max(turn.start + 60),
        }));
    }
    let recent: Vec<Value> = tasks
        .iter()
        .take(4)
        .map(|t| {
            json!({
                "agent": t.agent,
                "title": t.title,
                "state": mascot::status_key(t.status),
                "ts": task_end(t, now),
            })
        })
        .collect();
    json!({
        "day_start": start,
        "done": done,
        "count": segments.len(),
        "work_secs": work_secs,
        "longest_secs": longest,
        "segments": segments,
        "recent": recent,
    })
}

fn quota_value(q: &ProviderQuota) -> Value {
    let win = |w: &Option<crate::models::QuotaWindow>| {
        w.as_ref().map(|w| {
            json!({
                "label": w.label,
                "pct": w.remaining_percent.clamp(0.0, 100.0),
                "reset": w.resets_at,
            })
        })
    };
    json!({
        "id": q.id,
        "name": q.name,
        "short": q.short_name,
        "plan": q.plan,
        "primary": win(&q.primary),
        "secondary": win(&q.secondary),
    })
}

// ---------------------------------------------------------------------------
// Palette derivation for non-character themes
// ---------------------------------------------------------------------------

fn hex(c: [f32; 3]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        c[0].round().clamp(0.0, 255.0) as u8,
        c[1].round().clamp(0.0, 255.0) as u8,
        c[2].round().clamp(0.0, 255.0) as u8
    )
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn lum(c: [f32; 3]) -> f32 {
    (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) / 255.0
}

/// Reads the theme's own colours off its rendered overview so the device-drawn pages match:
/// paper from the border, ink from the darkest (or lightest) common tone, accent from the most
/// common saturated hue.
pub fn derive_palette(png: &[u8]) -> Value {
    let fallback = json!({
        "bg": "#F7F5F0", "surface": "#FFFFFF", "halo": "#F1E6D6", "ink": "#1A1A18",
        "muted": "#77736C", "line": "#DEDAD2", "accent": "#E36E1E", "ok": "#2E8458",
        "alert": "#D9480F", "error": "#C93B3B", "track": "#ECE8E0",
    });
    let Ok(img) = image::load_from_memory(png) else {
        return fallback;
    };
    let img = img.to_rgb8();
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return fallback;
    }

    // Paper: most common 4-bit-quantised colour along the border.
    let mut bins: std::collections::HashMap<u16, (u32, [f32; 3])> = Default::default();
    let mut add_border = |x: u32, y: u32| {
        let p = img.get_pixel(x, y).0;
        let key = ((p[0] as u16 >> 4) << 8) | ((p[1] as u16 >> 4) << 4) | (p[2] as u16 >> 4);
        let e = bins.entry(key).or_insert((0, [0.0; 3]));
        e.0 += 1;
        for i in 0..3 {
            e.1[i] += p[i] as f32;
        }
    };
    for x in (0..w).step_by(2) {
        for y in [2, 5, h - 3, h - 6] {
            add_border(x, y);
        }
    }
    for y in (0..h).step_by(2) {
        for x in [2, 5, w - 3, w - 6] {
            add_border(x, y);
        }
    }
    let Some((_, (n, sum))) = bins.into_iter().max_by_key(|(_, (n, _))| *n) else {
        return fallback;
    };
    let bg = [sum[0] / n as f32, sum[1] / n as f32, sum[2] / n as f32];
    let light = lum(bg) > 0.5;

    // Ink and accent from a sparse sample of the whole picture.
    let mut ink_sum = [0.0f32; 3];
    let mut ink_n = 0u32;
    let mut hue_bins = [(0u32, [0.0f32; 3]); 24];
    for y in (0..h).step_by(3) {
        for x in (0..w).step_by(3) {
            let p = img.get_pixel(x, y).0;
            let c = [p[0] as f32, p[1] as f32, p[2] as f32];
            let l = lum(c);
            if (light && l < 0.22) || (!light && l > 0.82) {
                ink_n += 1;
                for i in 0..3 {
                    ink_sum[i] += c[i];
                }
            }
            let max = c[0].max(c[1]).max(c[2]);
            let min = c[0].min(c[1]).min(c[2]);
            if max < 60.0 || max - min < 0.38 * max {
                continue;
            }
            let d = max - min;
            let hue = if max == c[0] {
                ((c[1] - c[2]) / d).rem_euclid(6.0)
            } else if max == c[1] {
                (c[2] - c[0]) / d + 2.0
            } else {
                (c[0] - c[1]) / d + 4.0
            } * 60.0;
            let b = ((hue / 15.0) as usize).min(23);
            hue_bins[b].0 += 1;
            for i in 0..3 {
                hue_bins[b].1[i] += c[i];
            }
        }
    }
    let ink = if ink_n > 20 {
        [ink_sum[0] / ink_n as f32, ink_sum[1] / ink_n as f32, ink_sum[2] / ink_n as f32]
    } else if light {
        [26.0, 26.0, 24.0]
    } else {
        [240.0, 240.0, 236.0]
    };
    let accent = hue_bins
        .iter()
        .max_by_key(|(n, _)| *n)
        .filter(|(n, _)| *n > 40)
        .map(|(n, s)| [s[0] / *n as f32, s[1] / *n as f32, s[2] / *n as f32])
        .unwrap_or([227.0, 110.0, 30.0]);

    let white = [255.0, 255.0, 255.0];
    let surface = if light { mix(bg, white, 0.65) } else { mix(bg, white, 0.07) };
    json!({
        "bg": hex(bg),
        "surface": hex(surface),
        "halo": hex(mix(bg, accent, 0.14)),
        "ink": hex(ink),
        "muted": hex(mix(ink, bg, 0.45)),
        "line": hex(mix(ink, bg, 0.84)),
        "accent": hex(accent),
        "ok": if light { "#2E8458" } else { "#3FB950" },
        "alert": if light { "#D9480F" } else { "#F0883E" },
        "error": if light { "#C93B3B" } else { "#F85149" },
        "track": hex(mix(ink, bg, 0.9)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(status: AgentStatus, start: i64, end: Option<i64>) -> AgentTask {
        AgentTask {
            id: format!("t{start}"),
            agent: "Codex".into(),
            workspace: "w".into(),
            title: "做点事".into(),
            detail: String::new(),
            status,
            started_at: start,
            updated_at: end.unwrap_or(start),
            finished_at: end,
            acknowledged: false,
            pid: None,
            source: "test".into(),
            ..Default::default()
        }
    }

    #[test]
    fn today_counts_only_todays_work() {
        let now = Local::now().timestamp();
        let start = day_start(now);
        let _g = crate::worklog::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::worklog::reset_for_test(std::env::temp_dir().join(format!("lx04-today-{}.json", std::process::id())));
        let tasks = vec![
            task(AgentStatus::Done, start + 600, Some(start + 1800)),
            task(AgentStatus::Done, start - 7200, Some(start - 3600)),
        ];
        // What ingest records: the turn of the first task, and yesterday's turn of the second.
        crate::worklog::record("t", "Codex", AgentStatus::Working, start + 600, Some(start + 600));
        crate::worklog::record("t", "Codex", AgentStatus::Done, start + 1800, Some(start + 600));
        crate::worklog::record("y", "Codex", AgentStatus::Working, start - 7200, Some(start - 7200));
        crate::worklog::record("y", "Codex", AgentStatus::Done, start - 3600, Some(start - 7200));
        let v = today_value(&tasks, now.max(start + 1800));
        assert_eq!(v["done"], 1);
        assert_eq!(v["work_secs"], 1200);
        assert_eq!(v["segments"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn every_catalog_asset_is_served() {
        let cat = mascot::character_catalog();
        let mut n = 0;
        for (_, c) in cat.as_object().unwrap() {
            for (_, f) in c["sprites"].as_object().unwrap() {
                assert!(mascot::asset_bytes(f.as_str().unwrap()).is_some(), "{f}");
                n += 1;
            }
            for (_, patches) in c["blink"].as_object().unwrap() {
                for p in patches.as_array().unwrap() {
                    assert!(mascot::asset_bytes(p["file"].as_str().unwrap()).is_some());
                }
            }
        }
        assert_eq!(n, (crate::models::BUDDIES.len() + crate::models::HIDDEN_BUDDIES.len()) * 5);
        assert_eq!(cat["clawd"]["sprites"]["working"], "clawd_working.png");
        assert!(cat["clawd"]["blink"]["clawd_idle.png"].is_array());
        assert_eq!(cat["codex"]["sprites"]["idle"], "codex_idle.png");
        assert_eq!(cat["codex"]["blink"]["codex_waiting.png"].as_array().map(Vec::len), Some(2));
        assert!(cat["lulu"]["blink"]["lulu.png"].is_array());
    }

    #[test]
    fn derived_palette_reads_light_paper() {
        let mut img = image::RgbImage::from_pixel(80, 48, image::Rgb([250, 248, 240]));
        for x in 20..60 {
            for y in 10..20 {
                img.put_pixel(x, y, image::Rgb([20, 20, 20]));
            }
            for y in 25..40 {
                img.put_pixel(x, y, image::Rgb([220, 60, 30]));
            }
        }
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        let p = derive_palette(&buf);
        assert_eq!(p["bg"], "#FAF8F0");
        assert_eq!(p["ink"], "#141414");
        assert_eq!(p["accent"], "#DC3C1E");
    }

    #[test]
    fn prefs_follow_sound_and_quiet_hour_settings() {
        let mut st = crate::models::Settings::default();
        st.sound_enabled = false;
        st.night_dim_enabled = true;
        let v = prefs_value(&st);
        assert_eq!(v["sound"], false);
        assert_eq!(v["night"], serde_json::json!([st.night_dim_start_hour, st.night_dim_end_hour]));
        assert!(v["dnd"].is_null() == !st.dnd_enabled);
        assert!(v["tz"].is_i64());
    }
}
