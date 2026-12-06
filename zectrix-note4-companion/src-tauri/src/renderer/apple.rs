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
use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, ProviderQuota, RenderContext};

const UI: &str = "Inter, 'Noto Sans CJK SC'";
const INK: &str = "#111111";
const GREY: &str = "#6E6E6E";
const LIGHT: &str = "#D4D4D4";
const CARD: &str = "#F2F2F2";
const WHITE: &str = "#FFFFFF";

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

// ===========================================================================
// B · LIVE ACTIVITY
// ===========================================================================

// ===========================================================================
// C · EDITORIAL LOCK SCREEN — same skeleton as A, magazine typography
// ===========================================================================

// ===========================================================================
// D · NOTE — the agent leaves a handwritten note, one plain sentence
// ===========================================================================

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
