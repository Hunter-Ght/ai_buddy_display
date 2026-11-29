//! Glanceable layouts modelled on familiar iPhone surfaces, so they read in one second:
//!
//! * `LockScreen`   – date, big time, quota rings (number inside, name below) and one
//!   notification card telling you what the agent just did.
//! * `LiveActivity` – a delivery-tracker style card: one big verb, a 4-step progress bar,
//!   and quotas drawn as batteries ("2 小时后回满").
//!
//! Shared rules: status = icon + Chinese verb; every number is labelled; "等你确认" is always
//! the loudest element (inverted); text never below 10px.

use std::fmt::Write as _;

use chrono::{DateTime, Datelike, Local, Utc};

use super::kit::{self, TextStyle};
use super::select_primary_and_active_tasks;
use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

const UI: &str = "Inter, 'Noto Sans CJK SC'";
const INK: &str = "#111111";
const GREY: &str = "#6E6E6E";
const LIGHT: &str = "#D4D4D4";
const CARD: &str = "#F2F2F2";
const WHITE: &str = "#FFFFFF";

pub fn render(ctx: &RenderContext) -> Option<String> {
    if !matches!(
        ctx.theme,
        EInkTheme::LockScreen | EInkTheme::LiveActivity | EInkTheme::EditorialLock | EInkTheme::Note
    ) {
        return None;
    }
    Some(match ctx.page {
        PageKind::Timeline => journal(ctx),
        PageKind::QuotaDetail => allowance(ctx),
        _ => match ctx.theme {
            EInkTheme::LockScreen => lock_screen(ctx),
            EInkTheme::EditorialLock => editorial_lock(ctx),
            EInkTheme::Note => note(ctx),
            _ => live_activity(ctx),
        },
    })
}

// ---------------------------------------------------------------------------
// Shared vocabulary
// ---------------------------------------------------------------------------

pub(super) fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

pub(super) fn hhmm(ts: i64) -> String {
    local(ts).format("%H:%M").to_string()
}

const WEEK: [&str; 7] = ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"];

pub(super) fn date_cn(ts: i64) -> String {
    let d = local(ts);
    format!("{}月{}日 {}", d.month(), d.day(), WEEK[d.weekday().num_days_from_monday() as usize])
}

pub(super) struct Hero<'a> {
    pub(super) status: AgentStatus,
    pub(super) task: Option<&'a AgentTask>,
    pub(super) active: Vec<&'a AgentTask>,
    pub(super) fresh: bool,
}

pub(super) fn hero(ctx: &RenderContext) -> Hero<'_> {
    let (active, task) = select_primary_and_active_tasks(&ctx.tasks);
    let status = task.map(|t| t.status).unwrap_or(AgentStatus::Idle);
    Hero {
        status,
        task,
        active,
        fresh: status == AgentStatus::Done && task.is_some_and(|t| !t.acknowledged),
    }
}

/// The one Chinese verb for each state.
pub(super) fn verb(s: AgentStatus) -> &'static str {
    match s {
        AgentStatus::Working => "正在写代码",
        AgentStatus::Waiting => "等你确认",
        AgentStatus::Done => "完成了",
        AgentStatus::Error => "出错了",
        AgentStatus::Idle => "休息中",
    }
}

pub(super) fn pct(q: &ProviderQuota) -> u8 {
    q.primary
        .as_ref()
        .or(q.secondary.as_ref())
        .map(|w| w.remaining_rounded())
        .unwrap_or(0)
}

pub(super) fn name(q: &ProviderQuota) -> &str {
    if q.id == "claude_code" {
        "Claude"
    } else {
        q.name.as_str()
    }
}

/// "2 小时后回满" / "55 分钟后回满" / "3 天后回满".
pub(super) fn refill(q: &ProviderQuota, now: i64) -> Option<String> {
    let reset = q.primary.as_ref().or(q.secondary.as_ref())?.resets_at?;
    let d = reset - now;
    Some(if d <= 60 {
        "马上回满".into()
    } else if d >= 86_400 {
        format!("{} 天后回满", (d + 43_200) / 86_400)
    } else if d >= 3_600 {
        let (h, m) = (d / 3_600, d % 3_600 / 60);
        if m >= 10 { format!("{h} 小时 {m} 分后回满") } else { format!("{h} 小时后回满") }
    } else {
        format!("{} 分钟后回满", d / 60)
    })
}

pub(super) fn duration(t: &AgentTask, now: i64) -> String {
    let m = (t.finished_at.unwrap_or(now) - t.started_at).max(0) / 60;
    if m < 1 {
        "不到 1 分钟".into()
    } else if m < 60 {
        format!("{m} 分钟")
    } else {
        format!("{} 小时 {} 分", m / 60, m % 60)
    }
}

pub(super) fn ago(ts: i64, now: i64) -> String {
    let d = now - ts;
    if d < 60 {
        "刚刚".into()
    } else if d < 3_600 {
        format!("{} 分钟前", d / 60)
    } else {
        hhmm(ts)
    }
}

pub(super) fn event_ts(t: &AgentTask) -> i64 {
    if t.status.is_terminal() {
        t.finished_at.unwrap_or(t.updated_at)
    } else {
        t.updated_at
    }
}

pub(super) fn t(s: &mut String, x: f32, y: f32, size: f32, weight: u16, fill: &str, content: &str) {
    kit::text(s, x, y, TextStyle::new(UI, size, weight, fill), content);
}

pub(super) fn tc(s: &mut String, x: f32, y: f32, size: f32, weight: u16, fill: &str, content: &str) {
    kit::text(s, x, y, TextStyle::new(UI, size, weight, fill).middle(), content);
}

pub(super) fn te(s: &mut String, x: f32, y: f32, size: f32, weight: u16, fill: &str, content: &str) {
    kit::text(s, x, y, TextStyle::new(UI, size, weight, fill).end(), content);
}

/// Status glyph inside a circle of radius `r`: ⋯ ! ✓ ✕ ☾.
pub(super) fn status_icon(s: &mut String, cx: f32, cy: f32, r: f32, status: AgentStatus, frame: usize, ink: &str, bg: &str) {
    let sw = (r * 0.16).max(2.0);
    kit::ring(s, cx, cy, r, ink, sw);
    match status {
        AgentStatus::Working => {
            for i in 0..3 {
                let lit = i == frame % 3;
                let dx = (i as f32 - 1.0) * r * 0.45;
                kit::circle(s, cx + dx, cy, r * 0.14, if lit { ink } else { LIGHT });
            }
        }
        AgentStatus::Waiting => {
            kit::line(s, cx, cy - r * 0.45, cx, cy + r * 0.12, ink, sw);
            kit::circle(s, cx, cy + r * 0.42, sw * 0.6, ink);
        }
        AgentStatus::Done => {
            let _ = write!(
                s,
                r##"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}" fill="none" stroke="{ink}" stroke-width="{sw:.1}" stroke-linecap="round" stroke-linejoin="round"/>"##,
                cx - r * 0.42,
                cy + r * 0.02,
                cx - r * 0.1,
                cy + r * 0.34,
                cx + r * 0.45,
                cy - r * 0.32
            );
        }
        AgentStatus::Error => {
            let k = r * 0.36;
            kit::line(s, cx - k, cy - k, cx + k, cy + k, ink, sw);
            kit::line(s, cx - k, cy + k, cx + k, cy - k, ink, sw);
        }
        AgentStatus::Idle => {
            kit::circle(s, cx - r * 0.05, cy, r * 0.46, ink);
            kit::circle(s, cx + r * 0.18, cy - r * 0.16, r * 0.4, bg);
        }
    }
}

/// Mini status bar: device + battery, like the top of an iPhone screen.
fn status_bar(s: &mut String, ctx: &RenderContext) {
    let connected = ctx.device.status == DeviceLinkStatus::Connected;
    t(s, 18.0, 20.0, 10.0, 600, if connected { INK } else { GREY }, if connected { "NOTE4" } else { "NOTE4 · 未连接" });
    if let Some(b) = ctx.device.battery_percent {
        let x = 362.0;
        kit::rect_stroke(s, x, 11.0, 20.0, 10.0, 2.5, INK, 1.2);
        kit::rect(s, x + 21.0, 14.0, 2.0, 4.0, 1.0, INK);
        kit::rect(s, x + 2.0, 13.0, (16.0 * b.min(100) as f32 / 100.0).max(1.5), 6.0, 1.2, INK);
        te(s, x - 5.0, 20.0, 10.0, 600, INK, &format!("{b}%"));
    }
    if ctx.demo_mode {
        tc(s, 200.0, 20.0, 10.0, 600, GREY, "演示");
    }
}

/// Activity-style ring: track + arc from 12 o'clock.
fn ring(s: &mut String, cx: f32, cy: f32, r: f32, sw: f32, p: u8) {
    kit::ring(s, cx, cy, r, LIGHT, sw);
    let frac = (p.min(100) as f32 / 100.0).clamp(0.0, 1.0);
    if frac >= 0.995 {
        kit::ring(s, cx, cy, r, INK, sw);
    } else if frac > 0.005 {
        let a = frac * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let _ = write!(
            s,
            r##"<path d="M{cx:.1} {:.1} A{r} {r} 0 {} 1 {:.1} {:.1}" fill="none" stroke="{INK}" stroke-width="{sw}" stroke-linecap="round"/>"##,
            cy - r,
            if frac > 0.5 { 1 } else { 0 },
            cx + r * a.cos(),
            cy + r * a.sin()
        );
    }
}

/// Horizontal battery: body, tip and fill.
fn battery(s: &mut String, x: f32, y: f32, w: f32, h: f32, p: u8) {
    kit::rect_stroke(s, x, y, w, h, 6.0, INK, 1.8);
    kit::rect(s, x + w + 2.0, y + h * 0.32, 3.5, h * 0.36, 1.5, INK);
    let inner = (w - 6.0) * p.min(100) as f32 / 100.0;
    if inner > 0.5 {
        kit::rect(s, x + 3.0, y + 3.0, inner.max(3.0), h - 6.0, 3.5, INK);
    }
}

// ===========================================================================
// A · LOCK SCREEN
// ===========================================================================

fn lock_screen(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(9_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);
    status_bar(&mut s, ctx);

    tc(&mut s, 200.0, 40.0, 13.0, 600, GREY, &date_cn(ctx.now_ts));
    tc(&mut s, 200.0, 104.0, 66.0, 600, INK, &hhmm(ctx.now_ts));

    // Quota rings — number inside, name below
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    let xs: &[f32] = match qs.len() {
        1 => &[200.0],
        2 => &[148.0, 252.0],
        _ => &[106.0, 200.0, 294.0],
    };
    for (q, cx) in qs.iter().zip(xs) {
        let p = pct(q);
        ring(&mut s, *cx, 148.0, 22.0, 6.0, p);
        tc(&mut s, *cx, 153.0, 14.0, 600, INK, &format!("{p}"));
        tc(&mut s, *cx, 189.0, 10.0, 400, GREY, &format!("{} 剩余", name(q)));
    }
    if qs.is_empty() {
        tc(&mut s, 200.0, 160.0, 11.0, 400, GREY, "暂未检测到 AI 额度");
    }

    // Notification card
    let (x, y, w, hgt) = (16.0, 206.0, 368.0, 80.0);
    let loud = h.status == AgentStatus::Waiting;
    let (bg, fg, sub) = if loud { (INK, WHITE, "#CFCFCF") } else { (CARD, INK, GREY) };
    kit::rect(&mut s, x, y, w, hgt, 16.0, bg);
    status_icon(&mut s, x + 30.0, y + hgt / 2.0, 15.0, h.status, ctx.anim_frame, fg, bg);

    let (app, when, title, body) = notification(&h, ctx.now_ts);
    let tx = x + 58.0;
    t(&mut s, tx, y + 23.0, 10.5, 600, sub, &app);
    te(&mut s, x + w - 14.0, y + 23.0, 10.0, 400, sub, &when);
    t(&mut s, tx, y + 46.0, 15.0, 700, fg, &title);
    t(&mut s, tx, y + 66.0, 11.0, 400, sub, &kit::fit(&body, 11.0, w - 72.0));
    if h.fresh {
        // unread dot, like an unseen notification
        kit::circle(&mut s, x + w - 16.0, y + 42.0, 4.5, INK);
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// B · LIVE ACTIVITY
// ===========================================================================

fn live_activity(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(9_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);

    // Header: who + how long
    let (who, right) = match h.task {
        _ if h.active.len() > 1 => (
            h.active.iter().map(|t| t.agent.as_str()).collect::<Vec<_>>().join(" · "),
            hhmm(ctx.now_ts),
        ),
        Some(t) if h.status == AgentStatus::Done => (t.agent.clone(), format!("{} 完成", hhmm(event_ts(t)))),
        Some(t) if h.status != AgentStatus::Idle => (t.agent.clone(), format!("已 {}", duration(t, ctx.now_ts))),
        _ => ("NOTE4".into(), hhmm(ctx.now_ts)),
    };
    status_icon(&mut s, 28.0, 30.0, 10.0, h.status, ctx.anim_frame, INK, WHITE);
    t(&mut s, 46.0, 35.0, 13.0, 600, GREY, &kit::fit(&who, 13.0, 220.0));
    te(&mut s, 382.0, 35.0, 13.0, 600, GREY, &right);

    // The one big verb
    let big = if h.active.len() > 1 {
        format!("{} 个 Agent 在工作", h.active.len())
    } else if h.status == AgentStatus::Working {
        "正在写代码…".to_string()
    } else {
        verb(h.status).to_string()
    };
    if h.status == AgentStatus::Waiting {
        let w = kit::width(&big, 30.0) + 28.0;
        kit::rect(&mut s, 18.0, 56.0, w, 44.0, 12.0, INK);
        t(&mut s, 32.0, 89.0, 30.0, 700, WHITE, &big);
    } else {
        t(&mut s, 18.0, 89.0, 30.0, 700, INK, &big);
        if h.fresh {
            kit::circle(&mut s, 18.0 + kit::width(&big, 30.0) + 12.0, 70.0, 5.0, INK);
        }
    }
    let task_line = match h.task {
        _ if h.active.len() > 1 => h.active.iter().map(|t| t.title.as_str()).collect::<Vec<_>>().join(" / "),
        Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
        _ => "启动 Codex 或 Claude Code 后，这里会实时显示进度".into(),
    };
    t(&mut s, 20.0, 120.0, 14.0, 400, GREY, &kit::fit(&task_line, 14.0, 360.0));

    // 4-step progress
    let steps = ["开始", "进行中", "等你确认", "完成"];
    let current: i32 = match h.status {
        AgentStatus::Working | AgentStatus::Error => 1,
        AgentStatus::Waiting => 2,
        AgentStatus::Done => 3,
        AgentStatus::Idle => -1,
    };
    let xs = [40.0, 146.0, 254.0, 360.0];
    let y = 160.0;
    kit::rect(&mut s, xs[0], y - 1.5, xs[3] - xs[0], 3.0, 1.5, LIGHT);
    if current > 0 {
        kit::rect(&mut s, xs[0], y - 2.5, xs[current as usize] - xs[0], 5.0, 2.5, INK);
    }
    for (i, (label, x)) in steps.iter().zip(xs).enumerate() {
        let i = i as i32;
        if i == current {
            if h.status == AgentStatus::Error {
                kit::circle(&mut s, x, y, 11.0, INK);
                kit::line(&mut s, x - 4.5, y - 4.5, x + 4.5, y + 4.5, WHITE, 2.4);
                kit::line(&mut s, x - 4.5, y + 4.5, x + 4.5, y - 4.5, WHITE, 2.4);
            } else if h.status == AgentStatus::Done {
                kit::circle(&mut s, x, y, 11.0, INK);
                let _ = write!(
                    s,
                    r##"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}" fill="none" stroke="{WHITE}" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
                    x - 5.0, y, x - 1.5, y + 4.0, x + 5.5, y - 4.0
                );
            } else {
                kit::circle(&mut s, x, y, 11.0, INK);
                kit::circle(&mut s, x, y, 4.0, WHITE);
            }
        } else if i < current {
            kit::circle(&mut s, x, y, 7.0, INK);
        } else {
            kit::circle(&mut s, x, y, 7.0, WHITE);
            kit::ring(&mut s, x, y, 6.0, LIGHT, 2.0);
        }
        let label = if i == current && h.status == AgentStatus::Error { "出错了" } else { label };
        tc(&mut s, x, y + 28.0, 11.0, if i == current { 700 } else { 400 }, if i == current { INK } else { GREY }, label);
    }

    // Quotas as batteries
    kit::rect(&mut s, 18.0, 208.0, 364.0, 1.0, 0.0, LIGHT);
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        t(&mut s, 20.0, 254.0, 12.0, 400, GREY, "暂未检测到 AI 额度");
    } else {
        let col = 364.0 / 3.0;
        for (i, q) in qs.iter().enumerate() {
            let x = 20.0 + i as f32 * col;
            let p = pct(q);
            battery(&mut s, x, 224.0, 64.0, 24.0, p);
            t(&mut s, x, 268.0, 12.0, 600, INK, &format!("{} {p}%", name(q)));
            if let Some(r) = refill(q, ctx.now_ts) {
                t(&mut s, x, 284.0, 10.0, 400, GREY, &r);
            }
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// C · EDITORIAL LOCK SCREEN — same skeleton as A, magazine typography
// ===========================================================================

fn editorial_lock(ctx: &RenderContext) -> String {
    use super::maison::DIDONE;
    let mut s = String::with_capacity(9_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);

    kit::text(&mut s, 200.0, 34.0, TextStyle::new(UI, 11.0, 400, GREY).middle().spacing(3.0), &date_cn(ctx.now_ts));
    kit::text(&mut s, 200.0, 122.0, TextStyle::new(DIDONE, 88.0, 400, INK).middle(), &hhmm(ctx.now_ts));

    // Thin labelled rings
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    let xs: &[f32] = match qs.len() {
        1 => &[200.0],
        2 => &[160.0, 240.0],
        _ => &[124.0, 200.0, 276.0],
    };
    for (q, cx) in qs.iter().zip(xs) {
        let p = pct(q);
        thin_ring(&mut s, *cx, 160.0, 17.0, p);
        tc(&mut s, *cx, 164.5, 12.0, 600, INK, &format!("{p}"));
        tc(&mut s, *cx, 194.0, 10.0, 400, GREY, &format!("{} 剩余", name(q)));
    }
    if qs.is_empty() {
        tc(&mut s, 200.0, 170.0, 10.5, 400, GREY, "暂未检测到 AI 额度");
    }

    kit::line(&mut s, 150.0, 211.0, 250.0, 211.0, INK, 1.0);

    // Notification as a centred magazine caption
    let (app, when, title, body) = notification(&h, ctx.now_ts);
    let kicker = if when.is_empty() { app.to_uppercase() } else { format!("{} · {}", app.to_uppercase(), when) };
    let kicker = kit::fit(&kicker, 10.0, 330.0);
    kit::text(&mut s, 200.0, 232.0, TextStyle::new(UI, 10.0, 600, GREY).middle().spacing(2.0), &kicker);
    if h.fresh {
        let kw = kit::width(&kicker, 10.0) + kicker.chars().count() as f32 * 2.0;
        kit::circle(&mut s, 200.0 - kw / 2.0 - 10.0, 228.5, 3.5, INK);
    }
    let size = 16.0;
    let tw = kit::width(&title, size);
    let iw = 22.0; // icon + gap
    let x0 = 200.0 - (tw + iw) / 2.0;
    if h.status == AgentStatus::Waiting {
        kit::rect(&mut s, x0 - 14.0, 241.0, tw + iw + 28.0, 26.0, 13.0, INK);
        status_icon(&mut s, x0 + 8.0, 254.0, 8.0, h.status, ctx.anim_frame, WHITE, INK);
        t(&mut s, x0 + iw, 260.0, size, 700, WHITE, &title);
    } else {
        status_icon(&mut s, x0 + 8.0, 254.0, 8.0, h.status, ctx.anim_frame, INK, WHITE);
        t(&mut s, x0 + iw, 260.0, size, 700, INK, &title);
    }
    tc(&mut s, 200.0, 284.0, 11.0, 400, GREY, &kit::fit(&body, 11.0, 360.0));
    s.push_str("</svg>");
    s
}

fn thin_ring(s: &mut String, cx: f32, cy: f32, r: f32, p: u8) {
    kit::ring(s, cx, cy, r, LIGHT, 1.5);
    let frac = (p.min(100) as f32 / 100.0).clamp(0.0, 1.0);
    if frac >= 0.995 {
        kit::ring(s, cx, cy, r, INK, 2.5);
    } else if frac > 0.005 {
        let a = frac * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let _ = write!(
            s,
            r##"<path d="M{cx:.1} {:.1} A{r} {r} 0 {} 1 {:.1} {:.1}" fill="none" stroke="{INK}" stroke-width="2.5" stroke-linecap="round"/>"##,
            cy - r,
            if frac > 0.5 { 1 } else { 0 },
            cx + r * a.cos(),
            cy + r * a.sin()
        );
    }
}

/// (app, when, title, body) for the notification on both lock screens.
fn notification(h: &Hero, now: i64) -> (String, String, String, String) {
    match h.task {
        _ if h.active.len() > 1 => (
            h.active.iter().map(|t| t.agent.as_str()).collect::<Vec<_>>().join(" · "),
            "现在".to_string(),
            format!("{} 个 Agent 正在工作", h.active.len()),
            h.active.iter().map(|t| t.title.as_str()).collect::<Vec<_>>().join(" / "),
        ),
        Some(t) if h.status != AgentStatus::Idle => {
            let title = match h.status {
                AgentStatus::Done => "任务完成了",
                AgentStatus::Waiting => "需要你确认一下",
                AgentStatus::Error => "任务出错了",
                _ => "正在写代码",
            };
            let body = match h.status {
                AgentStatus::Done => format!("{} · 用时 {}", t.title, duration(t, now)),
                AgentStatus::Waiting => format!("{} · 回到电脑点一下", t.title),
                AgentStatus::Error => format!("{} · 回电脑看看", t.title),
                _ => format!("{} · 已 {}", t.title, duration(t, now)),
            };
            (t.agent.clone(), ago(event_ts(t), now), title.to_string(), body)
        }
        _ => (
            "NOTE4".into(),
            String::new(),
            "休息中".into(),
            "启动 Codex 或 Claude Code，有进展会在这里提醒你".into(),
        ),
    }
}

// ===========================================================================
// D · NOTE — the agent leaves a handwritten note, one plain sentence
// ===========================================================================

fn note(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(9_000);
    let h = hero(ctx);
    let loud = h.status == AgentStatus::Waiting;
    let (bg, ink, sub, rule) = if loud { (INK, WHITE, "#C8C8C8", "#5A5A5A") } else { (WHITE, INK, GREY, LIGHT) };
    kit::svg_open(&mut s, bg);

    // Header: 便签 · time, device battery
    t(&mut s, 30.0, 34.0, 11.0, 600, sub, &format!("便签 · {} {}", date_cn(ctx.now_ts), hhmm(ctx.now_ts)));
    if let Some(b) = ctx.device.battery_percent {
        te(&mut s, 370.0, 34.0, 10.0, 400, sub, &format!("NOTE4 {b}%"));
    }
    kit::line(&mut s, 30.0, 46.0, 370.0, 46.0, ink, 1.5);

    let who = super::gifts::card_name(&ctx.gift_card);
    let greeting = if who == "你" { "你好，".to_string() } else { format!("{who}，") };
    kit::text(&mut s, 30.0, 92.0, TextStyle::new(kit::KAI, 28.0, 400, ink), &kit::fit(&greeting, 28.0, 340.0));

    let q = |t: &AgentTask| kit::fit(&t.title, 24.0, 300.0);
    let (sentence, sign) = match h.task {
        _ if h.active.len() > 1 => (
            {
                let names: Vec<&str> = h.active.iter().map(|t| t.agent.as_str()).collect();
                format!("{} 正在一起帮你忙。", names.join(" 和 "))
            },
            format!("—— {}", h.active.iter().map(|t| t.agent.as_str()).collect::<Vec<_>>().join("、")),
        ),
        Some(t) if h.status != AgentStatus::Idle => {
            let line = match h.status {
                AgentStatus::Working => format!("我正在忙「{}」，已经 {}了。", q(t), duration(t, ctx.now_ts)),
                AgentStatus::Waiting => format!("「{}」有一步要你确认一下！", q(t)),
                AgentStatus::Done => format!("「{}」做好了，有空来看看。", q(t)),
                AgentStatus::Error => format!("「{}」出了点问题，回电脑看看吧。", q(t)),
                AgentStatus::Idle => unreachable!(),
            };
            let sign = match h.status {
                AgentStatus::Done => format!("—— {}", t.agent),
                _ => format!("—— {}，{}", t.agent, hhmm(event_ts(t))),
            };
            (line, sign)
        }
        _ => (
            "现在没有进行中的任务，好好休息一下吧。".to_string(),
            "—— NOTE4".to_string(),
        ),
    };

    let lines = kit::wrap(&sentence, 24.0, 318.0, 3);
    for (i, l) in lines.iter().enumerate() {
        let y = 138.0 + i as f32 * 40.0;
        kit::text(&mut s, 30.0, y, TextStyle::new(kit::KAI, 24.0, 400, ink), l);
        kit::line(&mut s, 30.0, y + 10.0, 370.0, y + 10.0, rule, 1.0);
    }
    let sign_y = 138.0 + lines.len().max(2) as f32 * 40.0 + 2.0;

    // Status label on the left (icon + verb), signature on the right
    status_icon(&mut s, 39.0, sign_y - 5.0, 9.0, h.status, ctx.anim_frame, ink, bg);
    let v = match h.task {
        _ if h.active.len() > 1 => "一起工作中".to_string(),
        Some(t) if h.status == AgentStatus::Done => format!("完成了 · 用时 {}", duration(t, ctx.now_ts)),
        _ => verb(h.status).to_string(),
    };
    let v = v.as_str();
    t(&mut s, 54.0, sign_y, 12.0, 600, ink, v);
    if h.fresh {
        // badge on the icon, like an unread notification
        kit::circle(&mut s, 47.0, sign_y - 13.0, 5.0, bg);
        kit::circle(&mut s, 47.0, sign_y - 13.0, 3.5, ink);
    }
    let sign = kit::fit(&sign, 15.0, 230.0);
    kit::text(&mut s, 370.0, sign_y, TextStyle::new(kit::KAI, 15.0, 400, ink).end(), &sign);
    // Error detail, if the hook gave one
    if h.status == AgentStatus::Error {
        if let Some(d) = h.task.map(|t| t.detail.trim()).filter(|d| !d.is_empty() && sign_y < 250.0) {
            t(&mut s, 30.0, sign_y + 20.0, 10.5, 400, sub, &kit::fit(d, 10.5, 340.0));
        }
    }

    // Footer: quotas in words
    let qs: Vec<String> = ctx
        .active_quotas
        .iter()
        .take(3)
        .map(|q| format!("{} 剩余 {}%", name(q), pct(q)))
        .collect();
    if !qs.is_empty() {
        t(&mut s, 30.0, 286.0, 10.5, 400, sub, &kit::fit(&qs.join(" · "), 10.5, 340.0));
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Shared pages — Notification-Center list and battery list
// ===========================================================================

fn page_title(s: &mut String, ctx: &RenderContext, title: &str) {
    status_bar(s, ctx);
    t(s, 18.0, 52.0, 22.0, 700, INK, title);
    te(s, 382.0, 52.0, 11.0, 400, GREY, &date_cn(ctx.now_ts));
}

pub(super) fn journal(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(9_000);
    kit::svg_open(&mut s, WHITE);
    page_title(&mut s, ctx, "最近任务");
    if ctx.tasks.is_empty() {
        tc(&mut s, 200.0, 170.0, 13.0, 400, GREY, "还没有任务记录");
        s.push_str("</svg>");
        return s;
    }
    for (i, task) in ctx.tasks.iter().take(5).enumerate() {
        let y = 68.0 + i as f32 * 45.0;
        let loud = task.status == AgentStatus::Waiting;
        let bg = if loud { INK } else { CARD };
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        kit::rect(&mut s, 16.0, y, 368.0, 39.0, 12.0, bg);
        status_icon(&mut s, 38.0, y + 19.5, 10.0, task.status, ctx.anim_frame, fg, bg);
        t(&mut s, 58.0, y + 17.0, 12.5, 600, fg, &kit::fit(&task.title, 12.5, 240.0));
        t(&mut s, 58.0, y + 32.0, 10.0, 400, sub, &format!("{} · {} · {}", task.agent, verb(task.status), duration(task, ctx.now_ts)));
        te(&mut s, 372.0, y + 17.0, 10.0, 400, sub, &ago(event_ts(task), ctx.now_ts));
        if task.status == AgentStatus::Done && !task.acknowledged {
            kit::circle(&mut s, 366.0, y + 29.0, 3.5, INK);
        }
    }
    s.push_str("</svg>");
    s
}

pub(super) fn allowance(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(9_000);
    kit::svg_open(&mut s, WHITE);
    page_title(&mut s, ctx, "AI 额度");
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        tc(&mut s, 200.0, 160.0, 13.0, 400, GREY, "暂未检测到 AI 额度");
        tc(&mut s, 200.0, 180.0, 11.0, 400, GREY, "未登录的平台会自动隐藏");
        s.push_str("</svg>");
        return s;
    }
    let row = 72.0;
    for (i, q) in qs.iter().enumerate() {
        let y = 70.0 + i as f32 * row;
        let p = pct(q);
        kit::rect(&mut s, 16.0, y, 368.0, row - 8.0, 14.0, CARD);
        battery(&mut s, 30.0, y + 18.0, 60.0, 26.0, p);
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        t(&mut s, 108.0, y + 26.0, 13.0, 600, INK, &title);
        let mut detail = refill(q, ctx.now_ts).unwrap_or_else(|| "额度充足".into());
        if let Some(sec) = &q.secondary {
            detail.push_str(&format!(" · {} 剩 {}%", sec.label, sec.remaining_rounded()));
        }
        t(&mut s, 108.0, y + 45.0, 10.5, 400, GREY, &kit::fit(&detail, 10.5, 200.0));
        te(&mut s, 370.0, y + 42.0, 26.0, 700, INK, &format!("{p}%"));
    }
    s.push_str("</svg>");
    s
}
