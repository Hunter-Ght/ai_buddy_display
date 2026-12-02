//! Metaphor collection: agent state translated into objects everybody already knows how to read.
//!
//! * `Terminal`  – htop / systemd boot log: `[  OK  ]` tags, process table, `[|||| ]` meters.
//! * `Receipt`   – convenience-store receipt: tasks as line items, quotas as balance, rubber stamp.
//! * `FlapBoard` – airport split-flap departures board: 登机中 / 请确认 / 已到达 / 延误.
//! * `Metro`     – subway line map: 出发 → 写代码 → 等你确认 → 完成, quotas as transfer lines.
//! * `Weather`   – weather forecast: status as the sky, quotas as a multi-day forecast.
//!
//! Every theme owns all three pages (overview / journal / allowance). Shared rules from the other
//! collections still apply: text ≥ 10px, every number labelled, "等你确认" is the loudest element.

use std::f32::consts::TAU;
use std::fmt::Write as _;

use super::apple::{ago, date_cn, duration, event_ts, hero, hhmm, name, pct, refill, verb};
use super::kit::{self, TextStyle, MONO, SANS};
use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

pub(super) const INK: &str = "#111111";
pub(super) const GREY: &str = "#6E6E6E";
pub(super) const LIGHT: &str = "#D4D4D4";
pub(super) const CARD: &str = "#F2F2F2";
pub(super) const WHITE: &str = "#FFFFFF";

pub fn render(ctx: &RenderContext) -> Option<String> {
    let page = ctx.page;
    Some(match ctx.theme {
        EInkTheme::Terminal => match page {
            PageKind::Timeline => terminal_log(ctx),
            PageKind::QuotaDetail => terminal_df(ctx),
            _ => terminal(ctx),
        },
        EInkTheme::Receipt => match page {
            PageKind::Timeline => receipt_statement(ctx),
            PageKind::QuotaDetail => receipt_balance(ctx),
            _ => receipt(ctx),
        },
        EInkTheme::FlapBoard => match page {
            PageKind::Timeline => flap_arrivals(ctx),
            PageKind::QuotaDetail => flap_fuel(ctx),
            _ => flap_board(ctx),
        },
        EInkTheme::Metro => match page {
            PageKind::Timeline => metro_log(ctx),
            PageKind::QuotaDetail => metro_lines(ctx),
            _ => metro(ctx),
        },
        EInkTheme::Weather => match page {
            PageKind::Timeline => weather_history(ctx),
            PageKind::QuotaDetail => weather_outlook(ctx),
            _ => weather(ctx),
        },
        _ => return None,
    })
}

// ===========================================================================
// Shared helpers (also used by `utility` and `folk`)
// ===========================================================================

pub(super) fn tl(s: &mut String, x: f32, y: f32, f: &str, size: f32, w: u16, fill: &str, c: &str) {
    kit::text(s, x, y, TextStyle::new(f, size, w, fill), c);
}

pub(super) fn tm(s: &mut String, x: f32, y: f32, f: &str, size: f32, w: u16, fill: &str, c: &str) {
    kit::text(s, x, y, TextStyle::new(f, size, w, fill).middle(), c);
}

pub(super) fn tr(s: &mut String, x: f32, y: f32, f: &str, size: f32, w: u16, fill: &str, c: &str) {
    kit::text(s, x, y, TextStyle::new(f, size, w, fill).end(), c);
}

pub(super) fn path(s: &mut String, d: &str, fill: &str, stroke: &str, sw: f32) {
    let _ = write!(
        s,
        r##"<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round"/>"##
    );
}

pub(super) fn close(mut s: String) -> String {
    s.push_str("</svg>");
    s
}

pub(super) fn quotas(ctx: &RenderContext) -> Vec<&ProviderQuota> {
    ctx.active_quotas.iter().take(3).collect()
}

/// Compact refill countdown: "2h15m" / "55m" / "3d".
pub(super) fn short_refill(q: &ProviderQuota, now: i64) -> Option<String> {
    let reset = q.primary.as_ref().or(q.secondary.as_ref())?.resets_at?;
    let d = (reset - now).max(0);
    Some(if d >= 86_400 {
        format!("{}d", (d + 43_200) / 86_400)
    } else if d >= 3_600 {
        format!("{}h{:02}m", d / 3_600, d % 3_600 / 60)
    } else {
        format!("{}m", (d / 60).max(1))
    })
}

/// Short Chinese status for tables and chips.
pub(super) fn short_status(st: AgentStatus) -> &'static str {
    match st {
        AgentStatus::Working => "运行中",
        AgentStatus::Waiting => "待确认",
        AgentStatus::Done => "已完成",
        AgentStatus::Error => "出错",
        AgentStatus::Idle => "待机",
    }
}

/// Tasks in reading order: waiting → working → unseen done → everything else by recency.
pub(super) fn ordered_tasks(ctx: &RenderContext) -> Vec<&AgentTask> {
    let rank = |t: &AgentTask| match t.status {
        AgentStatus::Waiting => 0,
        AgentStatus::Working => 1,
        AgentStatus::Done if !t.acknowledged => 2,
        _ => 3,
    };
    let mut v: Vec<&AgentTask> = ctx.tasks.iter().collect();
    v.sort_by(|a, b| rank(a).cmp(&rank(b)).then(event_ts(b).cmp(&event_ts(a))));
    v
}

/// Stable "line number" for an agent / provider id, shared by Metro and FlapBoard.
pub(super) fn line_no(agent: &str) -> u32 {
    let a = agent.to_lowercase();
    if a.contains("codex") {
        1
    } else if a.contains("claude") {
        2
    } else if a.contains("antigravity") || a.contains("gemini") {
        3
    } else if a.contains("cindy") {
        4
    } else {
        5
    }
}

fn hash7(id: &str) -> String {
    format!("{:07x}", kit::seed(id) & 0xFFF_FFFF)
}

/// Compact quota columns (name, %, bar, refill) used at the bottom of several themes.
pub(super) fn quota_strip(s: &mut String, ctx: &RenderContext, y: f32, font: &str) {
    let qs = quotas(ctx);
    if qs.is_empty() {
        tl(s, 16.0, y + 18.0, font, 10.5, 400, GREY, "暂未检测到 AI 额度 · 未登录的平台会自动隐藏");
        return;
    }
    let col = 368.0 / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let x = 16.0 + i as f32 * col;
        let w = col - 12.0;
        let p = pct(q);
        tl(s, x, y + 10.0, font, 10.5, 600, INK, &kit::fit(name(q), 10.5, w - 40.0));
        tr(s, x + w, y + 11.0, font, 13.0, 700, INK, &format!("{p}%"));
        kit::rect(s, x, y + 17.0, w, 5.0, 2.5, LIGHT);
        if p > 0 {
            kit::rect(s, x, y + 17.0, (w * p.min(100) as f32 / 100.0).max(5.0), 5.0, 2.5, INK);
        }
        if let Some(r) = refill(q, ctx.now_ts) {
            tl(s, x, y + 35.0, font, 10.0, 400, GREY, &kit::fit(&r, 10.0, w));
        }
    }
}

// ===========================================================================
// A · TERMINAL (htop / systemd)
// ===========================================================================

fn term_tag(st: AgentStatus) -> &'static str {
    match st {
        AgentStatus::Working => "RUN",
        AgentStatus::Waiting => "WAIT",
        AgentStatus::Done => "DONE",
        AgentStatus::Error => "ERR",
        AgentStatus::Idle => "IDLE",
    }
}

fn sysd_tag(st: AgentStatus) -> &'static str {
    match st {
        AgentStatus::Working => "[ RUN  ]",
        AgentStatus::Waiting => "[ WAIT ]",
        AgentStatus::Done => "[  OK  ]",
        AgentStatus::Error => "[FAILED]",
        AgentStatus::Idle => "[ IDLE ]",
    }
}

fn pid_of(t: &AgentTask) -> u32 {
    t.pid.unwrap_or((kit::seed(&t.id) % 90_000) as u32 + 1_000)
}

fn term_chrome(s: &mut String, ctx: &RenderContext, path: &str) {
    kit::rect(s, 0.0, 0.0, 400.0, 24.0, 0.0, INK);
    for i in 0..3 {
        kit::ring(s, 14.0 + i as f32 * 12.0, 12.0, 3.6, "#8A8A8A", 1.2);
    }
    tl(s, 52.0, 16.5, MONO, 10.5, 500, WHITE, &kit::fit(&format!("agent@note4: {path}"), 10.5, 270.0));
    tr(s, 388.0, 16.5, MONO, 10.5, 500, "#BDBDBD", &hhmm(ctx.now_ts));
}

fn term_footer(s: &mut String, ctx: &RenderContext) {
    kit::rect(s, 0.0, 280.0, 400.0, 20.0, 0.0, INK);
    let mut x = 8.0;
    for (k, label, page) in [
        ("F1", "总览", PageKind::Overview),
        ("F2", "记录", PageKind::Timeline),
        ("F3", "额度", PageKind::QuotaDetail),
    ] {
        tl(s, x, 294.0, MONO, 10.0, 700, WHITE, k);
        let bx = x + 15.0;
        let cur = ctx.page == page;
        if cur {
            kit::rect(s, bx, 283.0, 29.0, 14.0, 0.0, WHITE);
        }
        tl(s, bx + 4.5, 294.0, SANS, 10.0, 700, if cur { INK } else { "#BDBDBD" }, label);
        x = bx + 38.0;
    }
    let connected = ctx.device.status == DeviceLinkStatus::Connected;
    let right = match ctx.device.battery_percent {
        Some(b) => format!("bat {b}%"),
        None if connected => "online".into(),
        None => "offline".into(),
    };
    tr(s, 392.0, 294.0, MONO, 10.0, 500, "#BDBDBD", &right);
}

/// htop-style `[||||||    ]` meter.
fn term_meter(s: &mut String, x: f32, y: f32, w: f32, p: u8, cells: usize) {
    tl(s, x, y, MONO, 11.0, 700, INK, "[");
    let inner_x = x + 9.0;
    let inner_w = w - 18.0;
    let step = inner_w / cells as f32;
    let filled = ((p.min(100) as f32 / 100.0) * cells as f32).round() as usize;
    for i in 0..cells {
        let fill = if i < filled { INK } else { LIGHT };
        kit::rect(s, inner_x + i as f32 * step, y - 9.0, (step * 0.6).max(1.5), 10.0, 0.0, fill);
    }
    tl(s, x + w - 7.0, y, MONO, 11.0, 700, INK, "]");
}

fn terminal(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);
    let ws = h
        .task
        .map(|t| t.workspace.trim())
        .filter(|w| !w.is_empty())
        .map(|w| format!("~/{w}"))
        .unwrap_or_else(|| "~".into());
    term_chrome(&mut s, ctx, &ws);
    tl(&mut s, 14.0, 42.0, MONO, 10.5, 400, GREY, "$ agent status --watch");

    // Hero line
    if h.status == AgentStatus::Waiting {
        kit::rect(&mut s, 10.0, 50.0, 380.0, 54.0, 3.0, INK);
        tl(&mut s, 22.0, 74.0, MONO, 17.0, 700, WHITE, "? 等你确认 [y/N]");
        let blink = ctx.anim_frame % 2 == 0;
        let cx = 22.0 + kit::width("? 等你确认 [y/N]", 17.0) + 6.0;
        if blink {
            kit::rect(&mut s, cx, 60.0, 9.0, 17.0, 0.0, WHITE);
        }
        if let Some(t) = h.task {
            tl(&mut s, 22.0, 95.0, SANS, 11.5, 400, "#D0D0D0", &kit::fit(&t.title, 11.5, 350.0));
        }
    } else {
        let tag = sysd_tag(h.status);
        let tag_w = kit::width(tag, 15.0);
        if h.status == AgentStatus::Error {
            kit::rect(&mut s, 12.0, 61.0, tag_w + 4.0, 20.0, 0.0, INK);
            tl(&mut s, 14.0, 76.0, MONO, 15.0, 700, WHITE, tag);
        } else {
            tl(&mut s, 14.0, 76.0, MONO, 15.0, 700, INK, tag);
        }
        let v = if h.task.is_none() { "没有任务在跑" } else { verb(h.status) };
        let vx = 14.0 + tag_w + 10.0;
        tl(&mut s, vx, 77.0, SANS, 19.0, 700, INK, v);
        if h.status == AgentStatus::Working && ctx.anim_frame % 2 == 0 {
            kit::rect(&mut s, vx + kit::width(v, 19.0) + 5.0, 62.0, 9.0, 18.0, 0.0, INK);
        }
        if let Some(t) = h.task {
            tl(&mut s, 14.0, 98.0, SANS, 11.5, 400, INK, &kit::fit(&t.title, 11.5, 290.0));
            tr(&mut s, 386.0, 98.0, MONO, 10.5, 400, GREY, &format!("{} · {}", t.agent, t.elapsed_display(ctx.now_ts)));
        } else {
            tl(&mut s, 14.0, 98.0, MONO, 10.5, 400, GREY, "# 所有 Agent 都在休息");
        }
    }

    // Process table
    kit::rect(&mut s, 10.0, 110.0, 380.0, 15.0, 0.0, "#E4E4E4");
    for (x, label) in [(14.0, "PID"), (58.0, "AGENT"), (150.0, "S"), (190.0, "TIME"), (236.0, "TASK")] {
        tl(&mut s, x, 121.0, MONO, 10.0, 700, INK, label);
    }
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tl(&mut s, 14.0, 139.0, MONO, 10.5, 400, GREY, "(no processes)");
    }
    for (i, t) in tasks.iter().take(3).enumerate() {
        let y = 139.0 + i as f32 * 15.0;
        let loud = t.status == AgentStatus::Waiting;
        let fg = if loud { WHITE } else { INK };
        if loud {
            kit::rect(&mut s, 10.0, y - 11.0, 380.0, 15.0, 0.0, INK);
        }
        tl(&mut s, 14.0, y, MONO, 10.5, 400, fg, &pid_of(t).to_string());
        tl(&mut s, 58.0, y, MONO, 10.5, 400, fg, &kit::fit(&t.agent, 10.5, 86.0));
        tl(&mut s, 150.0, y, MONO, 10.5, 700, fg, term_tag(t.status));
        tl(&mut s, 190.0, y, MONO, 10.5, 400, fg, &t.elapsed_display(ctx.now_ts));
        tl(&mut s, 236.0, y, SANS, 10.5, 400, fg, &kit::fit(&t.title, 10.5, 150.0));
    }

    // Quota meters
    tl(&mut s, 14.0, 192.0, MONO, 10.5, 400, GREY, "$ quota --bars");
    let qs = quotas(ctx);
    if qs.is_empty() {
        tl(&mut s, 14.0, 212.0, MONO, 10.5, 400, INK, "no quota provider detected");
        tl(&mut s, 14.0, 228.0, SANS, 10.5, 400, GREY, "# 未登录的平台会自动隐藏");
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 212.0 + i as f32 * 20.0;
        let p = pct(q);
        tl(&mut s, 14.0, y, MONO, 10.5, 700, INK, &kit::fit(name(q), 10.5, 80.0));
        term_meter(&mut s, 98.0, y, 180.0, p, 30);
        tr(&mut s, 318.0, y, MONO, 11.0, 700, INK, &format!("{p}%"));
        if let Some(r) = short_refill(q, ctx.now_ts) {
            tr(&mut s, 386.0, y, MONO, 10.0, 400, GREY, &format!("↻{r}"));
        }
    }
    term_footer(&mut s, ctx);
    close(s)
}

fn terminal_log(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    term_chrome(&mut s, ctx, "~/agent.log");
    tl(&mut s, 14.0, 42.0, MONO, 10.5, 400, GREY, "$ git log --oneline --since=today");
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tl(&mut s, 14.0, 66.0, MONO, 10.5, 400, INK, "fatal: your current branch has no commits yet");
        tl(&mut s, 14.0, 84.0, SANS, 10.5, 400, GREY, "# 还没有任务记录");
    }
    for (i, t) in tasks.iter().take(6).enumerate() {
        let y = 50.0 + i as f32 * 38.0;
        let loud = t.status == AgentStatus::Waiting;
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        if loud {
            kit::rect(&mut s, 10.0, y, 380.0, 34.0, 3.0, INK);
        }
        tl(&mut s, 16.0, y + 14.0, MONO, 10.5, 700, if loud { WHITE } else { GREY }, &hash7(&t.id));
        tl(&mut s, 76.0, y + 14.0, SANS, 12.0, 600, fg, &kit::fit(&t.title, 12.0, 240.0));
        // tag box
        let tag = term_tag(t.status);
        let tw = kit::width(tag, 10.0) + 8.0;
        if loud {
            kit::rect_stroke(&mut s, 384.0 - tw, y + 4.0, tw, 14.0, 0.0, WHITE, 1.0);
        } else if t.status == AgentStatus::Error {
            kit::rect(&mut s, 384.0 - tw, y + 4.0, tw, 14.0, 0.0, INK);
        } else {
            kit::rect_stroke(&mut s, 384.0 - tw, y + 4.0, tw, 14.0, 0.0, INK, 1.0);
        }
        let tag_fg = if t.status == AgentStatus::Error && !loud { WHITE } else { fg };
        tm(&mut s, 384.0 - tw / 2.0, y + 14.5, MONO, 10.0, 700, tag_fg, tag);
        tl(
            &mut s,
            76.0,
            y + 29.0,
            MONO,
            10.0,
            400,
            sub,
            &kit::fit(&format!("{} · {} · {}", t.agent, duration(t, ctx.now_ts), ago(event_ts(t), ctx.now_ts)), 10.0, 300.0),
        );
    }
    term_footer(&mut s, ctx);
    close(s)
}

fn terminal_df(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    term_chrome(&mut s, ctx, "~/quota");
    tl(&mut s, 14.0, 42.0, MONO, 10.5, 400, GREY, "$ df -h ~/quota");
    kit::rect(&mut s, 10.0, 50.0, 380.0, 15.0, 0.0, "#E4E4E4");
    for (x, label) in [(14.0, "WINDOW"), (96.0, "USAGE"), (286.0, "AVAIL"), (386.0, "RESET")] {
        if x > 380.0 {
            tr(&mut s, x, 61.0, MONO, 10.0, 700, INK, label);
        } else {
            tl(&mut s, x, 61.0, MONO, 10.0, 700, INK, label);
        }
    }
    let qs = quotas(ctx);
    if qs.is_empty() {
        tl(&mut s, 14.0, 84.0, MONO, 10.5, 400, INK, "df: ~/quota: No such provider");
        tl(&mut s, 14.0, 102.0, SANS, 10.5, 400, GREY, "# 暂未检测到 AI 额度，未登录的平台会自动隐藏");
    }
    let mut y = 82.0;
    for q in qs {
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} ({plan})");
        }
        tl(&mut s, 14.0, y, MONO, 11.0, 700, INK, &kit::fit(&title, 11.0, 300.0));
        y += 17.0;
        for w in [q.primary.as_ref(), q.secondary.as_ref()].into_iter().flatten() {
            let p = w.remaining_rounded();
            tl(&mut s, 22.0, y, MONO, 10.5, 400, GREY, &kit::fit(&w.label, 10.5, 66.0));
            term_meter(&mut s, 96.0, y, 176.0, 100 - p, 26);
            tl(&mut s, 286.0, y, MONO, 10.5, 700, INK, &format!("{p}%"));
            let reset = w
                .resets_at
                .map(|r| {
                    let d = (r - ctx.now_ts).max(0);
                    if d >= 86_400 {
                        format!("{}d", (d + 43_200) / 86_400)
                    } else if d >= 3_600 {
                        format!("{}h{:02}m", d / 3_600, d % 3_600 / 60)
                    } else {
                        format!("{}m", (d / 60).max(1))
                    }
                })
                .unwrap_or_else(|| "-".into());
            tr(&mut s, 386.0, y, MONO, 10.5, 400, GREY, &reset);
            y += 16.0;
        }
        y += 8.0;
    }
    if y < 268.0 && !ctx.active_quotas.is_empty() {
        tl(&mut s, 14.0, 272.0, MONO, 10.0, 400, GREY, "# USAGE = 已用；AVAIL = 剩余");
    }
    term_footer(&mut s, ctx);
    close(s)
}

// ===========================================================================
// B · RECEIPT (购物小票)
// ===========================================================================

const PAPER_BG: &str = "#E6E6E6";

fn receipt_paper(s: &mut String, bottom: f32) {
    kit::svg_open(s, PAPER_BG);
    // Printer slot
    kit::rect(s, 52.0, 0.0, 296.0, 7.0, 3.0, "#2A2A2A");
    // Paper with zig-zag tear
    let (l, r) = (66.0, 334.0);
    let mut d = format!("M{l} 4 H{r} V{bottom}");
    let teeth = 24;
    let step = (r - l) / teeth as f32;
    for i in 0..teeth {
        let x1 = r - (i as f32 + 0.5) * step;
        let x2 = r - (i as f32 + 1.0) * step;
        let _ = write!(d, " L{x1:.1} {:.1} L{x2:.1} {bottom}", bottom + 6.0);
    }
    d.push_str(" Z");
    path(s, &d, WHITE, "none", 0.0);
}

fn dashed_rule(s: &mut String, y: f32) {
    kit::dashed(s, 80.0, y, 320.0, y, "#8A8A8A", 1.0, "3 3");
}

fn barcode(s: &mut String, seed_text: &str, x: f32, y: f32, w: f32, h: f32) {
    let mut rng = kit::Rng::new(kit::seed(seed_text));
    let mut cx = x;
    while cx < x + w {
        let bw = if rng.next_f() > 0.6 { 2.4 } else { 1.2 };
        kit::rect(s, cx, y, bw, h, 0.0, INK);
        cx += bw + 1.2 + rng.next_f() * 2.0;
    }
}

/// Rubber stamp (rotated double ring + text).
fn stamp(s: &mut String, cx: f32, cy: f32, label: &str, sub: &str) {
    let _ = write!(s, r##"<g transform="rotate(-14 {cx} {cy})" opacity="0.92">"##);
    kit::ring(s, cx, cy, 30.0, INK, 2.4);
    kit::ring(s, cx, cy, 25.5, INK, 0.9);
    let size = if label.chars().count() > 2 { 13.0 } else { 17.0 };
    tm(s, cx, cy + size * 0.36, SANS, size, 900, INK, label);
    tm(s, cx, cy + 19.0, MONO, 7.0, 700, INK, sub);
    s.push_str("</g>");
}

fn receipt(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    receipt_paper(&mut s, 284.0);
    let h = hero(ctx);
    let tasks = ordered_tasks(ctx);
    let qs = quotas(ctx);

    let no = kit::seed(&date_cn(ctx.now_ts)) % 10_000;
    kit::text(&mut s, 200.0, 26.0, TextStyle::new(SANS, 16.0, 900, INK).middle().spacing(4.0), "AI 便利店");
    tm(&mut s, 200.0, 40.0, MONO, 10.0, 400, GREY, &format!("AGENT MART · No.{no:04}"));
    dashed_rule(&mut s, 48.0);
    let cashier = h.task.map(|t| t.agent.as_str()).unwrap_or("NOTE4");
    tl(&mut s, 80.0, 62.0, MONO, 10.0, 400, INK, &format!("{} {}", super::apple::local(ctx.now_ts).format("%m/%d"), hhmm(ctx.now_ts)));
    tr(&mut s, 320.0, 62.0, SANS, 10.0, 400, INK, &kit::fit(&format!("收银员 {cashier}"), 10.0, 140.0));
    dashed_rule(&mut s, 70.0);

    let tn = tasks.len().min(3);
    let rows = tn + qs.len();
    let step = if rows > 5 { 15.0 } else { 17.0 };
    let mut y = 86.0;
    if tn == 0 {
        tl(&mut s, 80.0, y, SANS, 11.0, 400, GREY, "（今日暂无订单）");
        y += step;
    }
    for t in tasks.iter().take(3) {
        tl(&mut s, 80.0, y, SANS, 11.0, 500, INK, &kit::fit(&t.title, 11.0, 172.0));
        tr(&mut s, 320.0, y, SANS, 10.5, 700, INK, short_status(t.status));
        y += step;
    }
    if !qs.is_empty() {
        kit::dashed(&mut s, 80.0, y - step + 5.0, 320.0, y - step + 5.0, LIGHT, 0.8, "1 2");
        y += 2.0;
    }
    for q in &qs {
        tl(&mut s, 80.0, y, SANS, 10.5, 400, INK, &kit::fit(&format!("{} 余额", name(q)), 10.5, 160.0));
        tr(&mut s, 320.0, y, MONO, 10.5, 700, INK, &format!("{}%", pct(q)));
        y += step;
    }
    let rule_y = y - step + 8.0;
    dashed_rule(&mut s, rule_y);

    let total_y = rule_y + 24.0;
    let done_n = ctx.tasks.iter().filter(|t| t.status == AgentStatus::Done).count();
    if h.status == AgentStatus::Waiting {
        kit::rect(&mut s, 76.0, rule_y + 6.0, 248.0, 26.0, 2.0, INK);
        tm(&mut s, 200.0, rule_y + 24.0, SANS, 14.0, 900, WHITE, "待签字 · 请确认后继续");
        tl(&mut s, 80.0, rule_y + 52.0, SANS, 10.5, 400, INK, "顾客签字");
        kit::line(&mut s, 132.0, rule_y + 53.0, 320.0, rule_y + 53.0, INK, 1.0);
    } else {
        tl(&mut s, 80.0, total_y, SANS, 13.0, 900, INK, "合计");
        let total = if done_n > 0 { format!("完成 {done_n} 件") } else { verb(h.status).to_string() };
        tr(&mut s, 320.0, total_y, SANS, 15.0, 900, INK, &total);
        let (label, sub) = match h.status {
            AgentStatus::Working => ("制作中", "IN PROGRESS"),
            AgentStatus::Done => ("已完成", "PAID · THANKS"),
            AgentStatus::Error => ("退单", "REFUNDED"),
            _ => ("打烊", "CLOSED"),
        };
        stamp(&mut s, 284.0, total_y + 44.0, label, sub);
    }
    let bar_y = total_y + if h.status == AgentStatus::Waiting { 46.0 } else { 24.0 };
    if bar_y + 22.0 < 280.0 {
        let key = h.task.map(|t| t.id.as_str()).unwrap_or("note4");
        barcode(&mut s, key, 92.0, bar_y, 150.0, 18.0);
        tl(&mut s, 92.0, bar_y + 30.0, MONO, 10.0, 400, GREY, &format!("*{}*", hash7(key).to_uppercase()));
    }
    tm(&mut s, 200.0, 279.0, SANS, 10.0, 400, GREY, "谢谢惠顾 · 欢迎再来");
    close(s)
}

fn receipt_statement(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    receipt_paper(&mut s, 284.0);
    kit::text(&mut s, 200.0, 26.0, TextStyle::new(SANS, 15.0, 900, INK).middle().spacing(4.0), "交易流水");
    tm(&mut s, 200.0, 40.0, MONO, 10.0, 400, GREY, &format!("STATEMENT · {}", date_cn(ctx.now_ts)));
    dashed_rule(&mut s, 48.0);
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tm(&mut s, 200.0, 140.0, SANS, 11.5, 400, GREY, "今日暂无交易");
    }
    let mut y = 66.0;
    for t in tasks.iter().take(8) {
        let loud = t.status == AgentStatus::Waiting;
        if loud {
            kit::rect(&mut s, 76.0, y - 13.0, 248.0, 18.0, 0.0, INK);
        }
        let fg = if loud { WHITE } else { INK };
        tl(&mut s, 80.0, y, MONO, 10.0, 400, if loud { WHITE } else { GREY }, &hhmm(event_ts(t)));
        tl(&mut s, 116.0, y, SANS, 11.0, 500, fg, &kit::fit(&t.title, 11.0, 150.0));
        tr(&mut s, 320.0, y, SANS, 10.5, 700, fg, short_status(t.status));
        y += 22.0;
    }
    let rule_y = (y - 8.0).max(80.0);
    dashed_rule(&mut s, rule_y);
    let done = ctx.tasks.iter().filter(|t| t.status == AgentStatus::Done).count();
    let err = ctx.tasks.iter().filter(|t| t.status == AgentStatus::Error).count();
    tl(&mut s, 80.0, rule_y + 20.0, SANS, 12.0, 900, INK, &format!("共 {} 笔", ctx.tasks.len()));
    tr(&mut s, 320.0, rule_y + 20.0, SANS, 11.0, 400, INK, &format!("完成 {done} · 退单 {err}"));
    close(s)
}

fn receipt_balance(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    receipt_paper(&mut s, 284.0);
    kit::text(&mut s, 200.0, 26.0, TextStyle::new(SANS, 15.0, 900, INK).middle().spacing(4.0), "余额查询");
    tm(&mut s, 200.0, 40.0, MONO, 10.0, 400, GREY, &format!("BALANCE · {}", hhmm(ctx.now_ts)));
    dashed_rule(&mut s, 48.0);
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 130.0, SANS, 11.5, 400, GREY, "暂未检测到 AI 额度");
        tm(&mut s, 200.0, 148.0, SANS, 10.5, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    let mut y = 66.0;
    for q in qs {
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        tl(&mut s, 80.0, y, SANS, 12.0, 900, INK, &kit::fit(&title, 12.0, 160.0));
        tr(&mut s, 320.0, y + 1.0, MONO, 16.0, 700, INK, &format!("{}%", pct(q)));
        y += 15.0;
        for w in [q.primary.as_ref(), q.secondary.as_ref()].into_iter().flatten() {
            let p = w.remaining_rounded();
            tl(&mut s, 86.0, y, MONO, 10.0, 400, GREY, &kit::fit(&w.label, 10.0, 70.0));
            // ▇▇▇▇░░ style bar from blocks
            let cells = 16;
            let filled = (p as usize * cells + 50) / 100;
            for i in 0..cells {
                let fill = if i < filled { INK } else { LIGHT };
                kit::rect(&mut s, 160.0 + i as f32 * 7.5, y - 8.0, 6.0, 8.0, 0.0, fill);
            }
            tr(&mut s, 320.0, y, MONO, 10.0, 400, INK, &format!("{p}%"));
            y += 13.0;
        }
        if let Some(r) = refill(q, ctx.now_ts) {
            tl(&mut s, 86.0, y, SANS, 10.0, 400, GREY, &r);
            y += 12.0;
        }
        kit::dashed(&mut s, 80.0, y - 3.0, 320.0, y - 3.0, LIGHT, 0.8, "1 2");
        y += 14.0;
    }
    tm(&mut s, 200.0, 279.0, SANS, 10.0, 400, GREY, "本凭条仅供参考 · 请妥善保管");
    close(s)
}

// ===========================================================================
// C · FLAP BOARD (机场翻牌屏)
// ===========================================================================

const BOARD: &str = "#111111";
const TILE: &str = "#2B2B2B";
const TILE_DIM: &str = "#9A9A9A";

fn flap_tile(s: &mut String, x: f32, y: f32, w: f32, h: f32, inv: bool) {
    kit::rect(s, x, y, w, h, 2.0, if inv { WHITE } else { TILE });
    kit::rect(s, x, y + h / 2.0 - 0.5, w, 1.0, 0.0, if inv { "#BDBDBD" } else { BOARD });
}

/// One tile per character.
fn flap_chars(s: &mut String, x: f32, y: f32, w: f32, h: f32, gap: f32, text: &str, f: &str, size: f32, inv: bool) -> f32 {
    let mut cx = x;
    for c in text.chars() {
        flap_tile(s, cx, y, w, h, inv);
        tm(s, cx + w / 2.0, y + h / 2.0 + size * 0.36, f, size, 700, if inv { INK } else { WHITE }, &c.to_string());
        cx += w + gap;
    }
    cx
}

/// One wide tile holding a string.
fn flap_cell(s: &mut String, x: f32, y: f32, w: f32, h: f32, text: &str, f: &str, size: f32, inv: bool) {
    flap_tile(s, x, y, w, h, inv);
    tl(s, x + 5.0, y + h / 2.0 + size * 0.36, f, size, 700, if inv { INK } else { WHITE }, &kit::fit(text, size, w - 10.0));
}

fn flight_no(t: &AgentTask) -> String {
    let code = match line_no(&t.agent) {
        1 => "CX",
        2 => "CC",
        3 => "AG",
        4 => "CY",
        _ => "AI",
    };
    format!("{code} {}", kit::seed(&t.id) % 9_000 + 1_000)
}

fn flap_word(st: AgentStatus) -> &'static str {
    match st {
        AgentStatus::Working => "登机中",
        AgentStatus::Waiting => "请确认",
        AgentStatus::Done => "已到达",
        AgentStatus::Error => "延误",
        AgentStatus::Idle => "候机",
    }
}

fn flap_header(s: &mut String, ctx: &RenderContext, zh: &str, en: &str) {
    // Tiny plane glyph
    path(
        s,
        "M18 18 L30 15 L36 7 L39 7 L36 15 L44 14 L46 11 L48 11 L47 16 L48 21 L46 21 L44 18 L36 17 L39 25 L36 25 L30 17 L18 18 Z",
        "#BDBDBD",
        "none",
        0.0,
    );
    tl(s, 56.0, 23.0, SANS, 16.0, 700, WHITE, zh);
    kit::text(s, 56.0 + kit::width(zh, 16.0) + 8.0, 22.0, TextStyle::new(MONO, 10.0, 700, TILE_DIM).spacing(1.5), en);
    let time = hhmm(ctx.now_ts);
    let w = 14.0;
    let total = time.chars().count() as f32 * (w + 2.0) - 2.0;
    flap_chars(s, 388.0 - total, 8.0, w, 20.0, 2.0, &time, MONO, 13.0, false);
}

fn flap_row(s: &mut String, y: f32, t: &AgentTask, show_ts: i64) {
    let inv = t.status == AgentStatus::Waiting;
    flap_cell(s, 16.0, y, 70.0, 20.0, &flight_no(t), MONO, 10.5, false);
    flap_cell(s, 90.0, y, 168.0, 20.0, &t.title, SANS, 11.0, false);
    flap_cell(s, 262.0, y, 46.0, 20.0, &hhmm(show_ts), MONO, 10.5, false);
    flap_cell(s, 312.0, y, 72.0, 20.0, flap_word(t.status), SANS, 11.0, inv);
}

fn flap_board(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, BOARD);
    flap_header(&mut s, ctx, "出发", "DEPARTURES");
    let h = hero(ctx);

    let word = if h.task.is_none() { "候机" } else { flap_word(h.status) };
    let inv = h.status == AgentStatus::Waiting;
    flap_chars(&mut s, 16.0, 42.0, 44.0, 52.0, 4.0, word, SANS, 30.0, inv);
    let x = 168.0;
    if let Some(t) = h.task {
        tl(&mut s, x, 56.0, MONO, 16.0, 700, WHITE, &flight_no(t));
        for (i, l) in kit::wrap(&t.title, 12.0, 216.0, 2).iter().enumerate() {
            tl(&mut s, x, 76.0 + i as f32 * 16.0, SANS, 12.0, 500, WHITE, l);
        }
        let sub = match t.status {
            AgentStatus::Working | AgentStatus::Waiting => format!("起飞 {} · 已飞 {}", hhmm(t.started_at), duration(t, ctx.now_ts)),
            AgentStatus::Done => format!("{} 到达 · 全程 {}", hhmm(event_ts(t)), duration(t, ctx.now_ts)),
            AgentStatus::Error => "航班延误 · 请查看日志".to_string(),
            AgentStatus::Idle => format!("{} 已落地", hhmm(event_ts(t))),
        };
        tl(&mut s, x, 112.0, SANS, 10.5, 400, TILE_DIM, &kit::fit(&sub, 10.5, 216.0));
    } else {
        tl(&mut s, x, 62.0, MONO, 16.0, 700, WHITE, "— — —");
        tl(&mut s, x, 84.0, SANS, 12.0, 500, WHITE, "暂无航班");
        tl(&mut s, x, 104.0, SANS, 10.5, 400, TILE_DIM, "NOTE4 国际机场 · 本日运营正常");
    }

    // Board
    for (x, label) in [(16.0, "航班"), (90.0, "目的地"), (262.0, "时间"), (312.0, "状态")] {
        tl(&mut s, x, 136.0, SANS, 10.0, 400, TILE_DIM, label);
    }
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        flap_cell(&mut s, 16.0, 142.0, 368.0, 20.0, "—— 暂无航班信息 ——", SANS, 11.0, false);
    }
    for (i, t) in tasks.iter().take(3).enumerate() {
        flap_row(&mut s, 142.0 + i as f32 * 24.0, t, if t.status.is_terminal() { event_ts(t) } else { t.started_at });
    }

    // Fuel
    let qs = quotas(ctx);
    tl(&mut s, 16.0, 226.0, SANS, 10.0, 400, TILE_DIM, "燃油 FUEL");
    if qs.is_empty() {
        tl(&mut s, 80.0, 226.0, SANS, 10.0, 400, TILE_DIM, "暂未检测到额度");
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 242.0 + i as f32 * 18.0;
        let p = pct(q);
        tl(&mut s, 16.0, y, SANS, 10.5, 600, WHITE, &kit::fit(name(q), 10.5, 70.0));
        let cells = 12;
        let filled = (p as usize * cells + 50) / 100;
        for c in 0..cells {
            kit::rect(&mut s, 92.0 + c as f32 * 12.0, y - 9.0, 10.0, 11.0, 1.5, if c < filled { WHITE } else { "#3A3A3A" });
        }
        tl(&mut s, 244.0, y, MONO, 11.0, 700, WHITE, &format!("{p}%"));
        if let Some(r) = refill(q, ctx.now_ts) {
            tr(&mut s, 384.0, y, SANS, 10.0, 400, TILE_DIM, &kit::fit(&r, 10.0, 100.0));
        }
    }
    if qs.len() < 3 {
        tr(&mut s, 384.0, 292.0, SANS, 10.0, 400, "#5A5A5A", "NOTE4 国际机场 · 祝您旅途愉快");
    }
    close(s)
}

fn flap_arrivals(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, BOARD);
    flap_header(&mut s, ctx, "到达", "ARRIVALS");
    for (x, label) in [(16.0, "航班"), (90.0, "来自"), (262.0, "时间"), (312.0, "状态")] {
        tl(&mut s, x, 50.0, SANS, 10.0, 400, TILE_DIM, label);
    }
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        flap_cell(&mut s, 16.0, 58.0, 368.0, 20.0, "—— 暂无航班信息 ——", SANS, 11.0, false);
    }
    for (i, t) in tasks.iter().take(9).enumerate() {
        flap_row(&mut s, 58.0 + i as f32 * 25.0, t, event_ts(t));
    }
    close(s)
}

fn flap_fuel(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, BOARD);
    flap_header(&mut s, ctx, "燃油", "FUEL STATUS");
    let qs = quotas(ctx);
    if qs.is_empty() {
        flap_cell(&mut s, 16.0, 60.0, 368.0, 22.0, "暂未检测到额度 · 未登录的平台会自动隐藏", SANS, 11.0, false);
        return close(s);
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 46.0 + i as f32 * 82.0;
        let p = pct(q);
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        tl(&mut s, 16.0, y + 14.0, SANS, 12.0, 700, WHITE, &kit::fit(&title, 12.0, 200.0));
        let digits = format!("{p:>3}");
        let end = flap_chars(&mut s, 16.0, y + 22.0, 26.0, 36.0, 3.0, &digits.replace(' ', "0"), MONO, 22.0, p < 15);
        tl(&mut s, end + 2.0, y + 52.0, MONO, 16.0, 700, WHITE, "%");
        let cells = 16;
        let filled = (p as usize * cells + 50) / 100;
        for c in 0..cells {
            kit::rect(&mut s, 150.0 + c as f32 * 14.6, y + 28.0, 12.0, 16.0, 1.5, if c < filled { WHITE } else { "#3A3A3A" });
        }
        let mut detail = refill(q, ctx.now_ts).unwrap_or_else(|| "燃油充足".into());
        if let Some(sec) = &q.secondary {
            detail.push_str(&format!(" · {} 剩 {}%", sec.label, sec.remaining_rounded()));
        }
        tl(&mut s, 150.0, y + 60.0, SANS, 10.5, 400, TILE_DIM, &kit::fit(&detail, 10.5, 234.0));
    }
    close(s)
}

// ===========================================================================
// D · METRO (地铁线路)
// ===========================================================================

const STATIONS: [&str; 4] = ["出发", "写代码", "等你确认", "完成"];

fn metro_badge(s: &mut String, cx: f32, cy: f32, r: f32, n: u32, inv: bool) {
    kit::circle(s, cx, cy, r, if inv { WHITE } else { INK });
    // 0 = network-wide pages (log / line map): show the metro "M" mark instead of a number
    let label = if n == 0 { "M".to_string() } else { n.to_string() };
    tm(s, cx, cy + r * 0.42, MONO, r * 1.15, 700, if inv { INK } else { WHITE }, &label);
}

fn metro_band(s: &mut String, ctx: &RenderContext, n: u32, title: &str, sub: &str) {
    kit::rect(s, 0.0, 0.0, 400.0, 44.0, 0.0, INK);
    metro_badge(s, 30.0, 22.0, 14.0, n, true);
    tl(s, 54.0, 20.0, SANS, 14.0, 700, WHITE, &kit::fit(title, 14.0, 240.0));
    tl(s, 54.0, 36.0, SANS, 10.0, 400, "#BDBDBD", &kit::fit(sub, 10.0, 260.0));
    tr(s, 386.0, 28.0, MONO, 16.0, 700, WHITE, &hhmm(ctx.now_ts));
}

fn metro(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(14_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);
    let n = h.task.map(|t| line_no(&t.agent)).unwrap_or(1);
    let agent = h.task.map(|t| t.agent.as_str()).unwrap_or("NOTE4");
    metro_band(&mut s, ctx, n, &format!("{n} 号线 · {agent}"), "开往「完成」方向 · Towards Done");

    let (station, en) = match (h.task.is_some(), h.status) {
        (false, _) => ("暂停运营", "Out of Service"),
        (_, AgentStatus::Working) => ("写代码", "Coding"),
        (_, AgentStatus::Waiting) => ("等你确认", "Awaiting You · Transfer"),
        (_, AgentStatus::Done) => ("完成", "Terminus"),
        (_, AgentStatus::Error) => ("临时停运", "Service Suspended"),
        (_, AgentStatus::Idle) => ("暂停运营", "Out of Service"),
    };
    let loud = h.status == AgentStatus::Waiting;
    let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
    if loud {
        kit::rect(&mut s, 10.0, 52.0, 380.0, 68.0, 6.0, INK);
    }
    tl(&mut s, 20.0, 68.0, SANS, 10.5, 400, sub, "当前站 Current");
    tl(&mut s, 20.0, 97.0, SANS, 26.0, 700, fg, station);
    tl(&mut s, 20.0, 113.0, MONO, 10.5, 400, sub, en);
    let next = match h.status {
        AgentStatus::Working | AgentStatus::Waiting if h.task.is_some() => "完成",
        _ => "—",
    };
    tl(&mut s, 262.0, 68.0, SANS, 10.5, 400, sub, "下一站 Next");
    tl(&mut s, 262.0, 92.0, SANS, 16.0, 700, fg, if h.status == AgentStatus::Done { "本次列车终点站" } else { next });

    // Line diagram
    let xs = [44.0, 150.0, 256.0, 356.0];
    let ly = 150.0;
    let cur: Option<usize> = match (h.task.is_some(), h.status) {
        (true, AgentStatus::Working) => Some(1),
        (true, AgentStatus::Waiting) => Some(2),
        (true, AgentStatus::Done) => Some(3),
        (true, AgentStatus::Error) => Some(1),
        _ => None,
    };
    kit::rect(&mut s, xs[0], ly - 4.0, xs[3] - xs[0], 8.0, 4.0, LIGHT);
    if let Some(c) = cur {
        if c > 0 {
            kit::rect(&mut s, xs[0], ly - 4.0, xs[c] - xs[0], 8.0, 4.0, INK);
        }
    }
    for (i, x) in xs.iter().enumerate() {
        let passed = cur.is_some_and(|c| i < c);
        let here = cur == Some(i);
        if here {
            kit::circle(&mut s, *x, ly, 12.0, WHITE);
            kit::ring(&mut s, *x, ly, 11.0, INK, 4.0);
            if h.status == AgentStatus::Error {
                kit::line(&mut s, x - 4.5, ly - 4.5, x + 4.5, ly + 4.5, INK, 2.4);
                kit::line(&mut s, x - 4.5, ly + 4.5, x + 4.5, ly - 4.5, INK, 2.4);
            } else if h.status != AgentStatus::Working || ctx.anim_frame % 2 == 0 {
                kit::circle(&mut s, *x, ly, 4.5, INK);
            }
        } else if i == 2 {
            // Transfer station: double ring
            kit::circle(&mut s, *x, ly, 9.0, WHITE);
            kit::ring(&mut s, *x, ly, 8.0, if passed { INK } else { "#9A9A9A" }, 2.5);
            kit::ring(&mut s, *x, ly, 3.5, if passed { INK } else { "#9A9A9A" }, 1.6);
        } else if passed {
            kit::circle(&mut s, *x, ly, 7.0, INK);
            kit::circle(&mut s, *x, ly, 3.0, WHITE);
        } else {
            kit::circle(&mut s, *x, ly, 7.0, WHITE);
            kit::ring(&mut s, *x, ly, 6.0, "#9A9A9A", 2.5);
        }
        let label = if here && h.status == AgentStatus::Error { "停运" } else { STATIONS[i] };
        tm(&mut s, *x, ly + 28.0, SANS, if here { 11.5 } else { 10.5 }, if here { 700 } else { 400 }, if here || passed { INK } else { GREY }, label);
    }

    if let Some(t) = h.task {
        tl(&mut s, 16.0, 206.0, SANS, 12.0, 500, INK, &kit::fit(&format!("本次列车 · {}", t.title), 12.0, 280.0));
        tr(&mut s, 384.0, 206.0, SANS, 10.5, 400, GREY, &format!("已运行 {}", duration(t, ctx.now_ts)));
    } else {
        tl(&mut s, 16.0, 206.0, SANS, 12.0, 500, GREY, "今日暂无列车 · 祝您出行愉快");
    }
    if h.active.len() > 1 {
        let other = h.active.iter().find(|t| Some(t.id.as_str()) != h.task.map(|x| x.id.as_str()));
        if let Some(o) = other {
            tl(
                &mut s,
                16.0,
                222.0,
                SANS,
                10.5,
                400,
                GREY,
                &kit::fit(&format!("另有 {} 趟列车运行中：{} · {}", h.active.len() - 1, o.agent, o.title), 10.5, 368.0),
            );
        }
    }

    // Transfer lines = quotas
    kit::line(&mut s, 16.0, 232.0, 384.0, 232.0, LIGHT, 1.0);
    let qs = quotas(ctx);
    if qs.is_empty() {
        tl(&mut s, 16.0, 256.0, SANS, 10.5, 400, GREY, "换乘信息 · 暂未检测到 AI 额度");
    }
    let col = 368.0 / qs.len().max(1) as f32;
    for (i, q) in qs.iter().enumerate() {
        let x = 16.0 + i as f32 * col;
        let w = col - 12.0;
        let p = pct(q);
        metro_badge(&mut s, x + 9.0, 250.0, 9.0, line_no(&q.id), false);
        tl(&mut s, x + 24.0, 254.0, SANS, 11.0, 700, INK, &kit::fit(name(q), 11.0, w - 64.0));
        tr(&mut s, x + w, 255.0, MONO, 13.0, 700, INK, &format!("{p}%"));
        kit::rect(&mut s, x, 264.0, w, 5.0, 2.5, LIGHT);
        if p > 0 {
            kit::rect(&mut s, x, 264.0, (w * p as f32 / 100.0).max(5.0), 5.0, 2.5, INK);
        }
        if let Some(r) = refill(q, ctx.now_ts) {
            tl(&mut s, x, 286.0, SANS, 10.0, 400, GREY, &kit::fit(&r, 10.0, w));
        }
    }
    close(s)
}

fn metro_log(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    metro_band(&mut s, ctx, 0, "运营日志", &format!("Service Log · {}", date_cn(ctx.now_ts)));
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tm(&mut s, 200.0, 170.0, SANS, 12.0, 400, GREY, "今日暂无列车");
        return close(s);
    }
    // Vertical line through the rows like a strip map
    let n = tasks.len().min(6);
    kit::rect(&mut s, 34.0, 66.0, 5.0, (n as f32 - 1.0) * 38.0 + 2.0, 2.5, INK);
    for (i, t) in tasks.iter().take(6).enumerate() {
        let y = 66.0 + i as f32 * 38.0;
        let loud = t.status == AgentStatus::Waiting;
        metro_badge(&mut s, 36.5, y, 10.0, line_no(&t.agent), false);
        if loud {
            kit::rect(&mut s, 56.0, y - 15.0, 330.0, 32.0, 6.0, INK);
        }
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        tl(&mut s, 64.0, y - 1.0, SANS, 12.0, 600, fg, &kit::fit(&t.title, 12.0, 230.0));
        tl(&mut s, 64.0, y + 13.0, SANS, 10.0, 400, sub, &format!("{} · {} · {}", t.agent, short_status(t.status), duration(t, ctx.now_ts)));
        tr(&mut s, 380.0, y - 1.0, MONO, 10.5, 400, sub, &hhmm(event_ts(t)));
    }
    close(s)
}

fn metro_lines(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    metro_band(&mut s, ctx, 0, "额度线路图", "剩余越多，列车离终点越远");
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 160.0, SANS, 13.0, 400, GREY, "暂未检测到 AI 额度");
        tm(&mut s, 200.0, 180.0, SANS, 11.0, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 62.0 + i as f32 * 76.0;
        let p = pct(q);
        metro_badge(&mut s, 28.0, y + 8.0, 11.0, line_no(&q.id), false);
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        tl(&mut s, 46.0, y + 13.0, SANS, 13.0, 700, INK, &kit::fit(&title, 13.0, 220.0));
        tr(&mut s, 384.0, y + 15.0, MONO, 20.0, 700, INK, &format!("{p}%"));
        let (x0, x1, ly) = (28.0, 372.0, y + 36.0);
        kit::rect(&mut s, x0, ly - 3.5, x1 - x0, 7.0, 3.5, LIGHT);
        let px = x0 + (x1 - x0) * p as f32 / 100.0;
        kit::rect(&mut s, x0, ly - 3.5, (px - x0).max(7.0), 7.0, 3.5, INK);
        for k in 0..5 {
            let sx = x0 + (x1 - x0) * k as f32 / 4.0;
            kit::circle(&mut s, sx, ly, 5.0, WHITE);
            kit::ring(&mut s, sx, ly, 4.5, if sx <= px { INK } else { "#9A9A9A" }, 2.0);
        }
        kit::circle(&mut s, px, ly, 8.0, INK);
        kit::circle(&mut s, px, ly, 3.0, WHITE);
        let mut detail = refill(q, ctx.now_ts).unwrap_or_else(|| "额度充足".into());
        if let Some(sec) = &q.secondary {
            detail.push_str(&format!(" · {} 剩 {}%", sec.label, sec.remaining_rounded()));
        }
        tl(&mut s, 28.0, y + 60.0, SANS, 10.5, 400, GREY, &kit::fit(&detail, 10.5, 344.0));
    }
    close(s)
}

// ===========================================================================
// E · WEATHER (天气预报)
// ===========================================================================

#[derive(Clone, Copy)]
pub(super) enum Sky {
    Sun,
    PartCloud,
    Cloud,
    Rain,
    Storm,
    Night,
}

fn sun(s: &mut String, cx: f32, cy: f32, r: f32) {
    kit::circle(s, cx, cy, r * 0.45, INK);
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0;
        let (c, sn) = (a.cos(), a.sin());
        kit::line(s, cx + c * r * 0.64, cy + sn * r * 0.64, cx + c * r * 0.92, cy + sn * r * 0.92, INK, (r * 0.1).max(1.4));
    }
}

fn cloud(s: &mut String, cx: f32, cy: f32, r: f32, fill: &str) {
    let parts = [(-0.45, 0.1, 0.36), (0.0, -0.14, 0.5), (0.45, 0.1, 0.36)];
    let sw = (r * 0.09).max(1.3);
    for (dx, dy, rr) in parts {
        kit::circle(s, cx + dx * r, cy + dy * r, rr * r + sw, INK);
    }
    kit::rect(s, cx - 0.45 * r - sw, cy + 0.1 * r - sw, 0.9 * r + 2.0 * sw, 0.36 * r + 2.0 * sw, 0.0, INK);
    for (dx, dy, rr) in parts {
        kit::circle(s, cx + dx * r, cy + dy * r, rr * r, fill);
    }
    kit::rect(s, cx - 0.45 * r, cy + 0.1 * r, 0.9 * r, 0.36 * r, 0.0, fill);
}

pub(super) fn sky_icon(s: &mut String, sky: Sky, cx: f32, cy: f32, r: f32, bg: &str) {
    match sky {
        Sky::Sun => sun(s, cx, cy, r),
        Sky::PartCloud => {
            sun(s, cx + r * 0.28, cy - r * 0.28, r * 0.66);
            cloud(s, cx - r * 0.12, cy + r * 0.18, r * 0.82, bg);
        }
        Sky::Cloud => cloud(s, cx, cy, r, bg),
        Sky::Rain | Sky::Storm => {
            cloud(s, cx, cy - r * 0.22, r * 0.9, bg);
            if matches!(sky, Sky::Rain) {
                for i in 0..3 {
                    let x = cx - r * 0.4 + i as f32 * r * 0.4;
                    kit::line(s, x, cy + r * 0.42, x - r * 0.14, cy + r * 0.78, INK, (r * 0.1).max(1.4));
                }
            } else {
                let _ = write!(
                    s,
                    r##"<polygon points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}" fill="{INK}"/>"##,
                    cx + r * 0.08, cy + r * 0.3,
                    cx - r * 0.24, cy + r * 0.68,
                    cx - r * 0.02, cy + r * 0.68,
                    cx - r * 0.16, cy + r * 1.0,
                    cx + r * 0.28, cy + r * 0.56,
                    cx + r * 0.06, cy + r * 0.56,
                );
            }
        }
        Sky::Night => {
            kit::circle(s, cx, cy, r * 0.62, INK);
            kit::circle(s, cx + r * 0.3, cy - r * 0.22, r * 0.54, bg);
            kit::circle(s, cx + r * 0.62, cy + r * 0.3, r * 0.07, INK);
            kit::circle(s, cx + r * 0.42, cy + r * 0.62, r * 0.05, INK);
        }
    }
}

pub(super) fn quota_sky(p: u8) -> Sky {
    match p {
        60..=100 => Sky::Sun,
        30..=59 => Sky::PartCloud,
        10..=29 => Sky::Rain,
        _ => Sky::Storm,
    }
}

fn status_sky(st: AgentStatus) -> (Sky, &'static str) {
    match st {
        AgentStatus::Working => (Sky::PartCloud, "多云"),
        AgentStatus::Waiting => (Sky::Cloud, "阴"),
        AgentStatus::Done => (Sky::Sun, "晴"),
        AgentStatus::Error => (Sky::Storm, "雷暴"),
        AgentStatus::Idle => (Sky::Night, "晴夜"),
    }
}

fn pin(s: &mut String, x: f32, y: f32) {
    path(s, &format!("M{x} {y} m0 7 c-4 -5 -6 -8 -6 -11 a6 6 0 0 1 12 0 c0 3 -2 6 -6 11 z"), INK, "none", 0.0);
    kit::circle(s, x, y - 4.0, 2.2, WHITE);
}

fn weather(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(14_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);
    let place = h
        .task
        .map(|t| t.workspace.trim())
        .filter(|w| !w.is_empty())
        .unwrap_or("我的工作台");
    pin(&mut s, 22.0, 18.0);
    tl(&mut s, 34.0, 23.0, SANS, 13.0, 700, INK, &kit::fit(place, 13.0, 200.0));
    tr(&mut s, 384.0, 23.0, SANS, 11.0, 400, GREY, &date_cn(ctx.now_ts));

    let status = if h.task.is_some() { h.status } else { AgentStatus::Idle };
    let (sky, cond) = status_sky(status);
    sky_icon(&mut s, sky, 64.0, 84.0, 36.0, WHITE);
    tl(&mut s, 116.0, 92.0, SANS, 36.0, 700, INK, cond);
    let vx = 116.0 + kit::width(cond, 36.0) + 10.0;
    tl(&mut s, vx, 91.0, SANS, 14.0, 600, INK, if h.task.is_some() { verb(status) } else { "没有任务" });
    if let Some(t) = h.task {
        tl(&mut s, 116.0, 114.0, SANS, 11.5, 400, INK, &kit::fit(&t.title, 11.5, 268.0));
        tl(&mut s, 116.0, 131.0, SANS, 10.5, 400, GREY, &kit::fit(&format!("{} · 用时 {}", t.agent, duration(t, ctx.now_ts)), 10.5, 268.0));
    } else {
        tl(&mut s, 116.0, 114.0, SANS, 11.5, 400, GREY, "风平浪静，适合休息");
    }

    // Alert / summary band
    let done = ctx.tasks.iter().filter(|t| t.status == AgentStatus::Done).count();
    let running = h.active.len();
    match status {
        AgentStatus::Waiting => {
            kit::rect(&mut s, 12.0, 144.0, 376.0, 26.0, 6.0, INK);
            path(&mut s, "M30 150 L38 164 L22 164 Z", "none", WHITE, 1.6);
            kit::line(&mut s, 30.0, 155.0, 30.0, 159.0, WHITE, 1.6);
            tl(&mut s, 46.0, 162.0, SANS, 12.5, 700, WHITE, "确认预警 · 有一项操作等你确认");
        }
        AgentStatus::Error => {
            kit::rect_stroke(&mut s, 12.0, 144.0, 376.0, 26.0, 6.0, INK, 1.6);
            tl(&mut s, 24.0, 162.0, SANS, 12.0, 700, INK, "雷暴提示 · 任务出错，建议查看日志");
        }
        _ => {
            kit::line(&mut s, 12.0, 150.0, 388.0, 150.0, LIGHT, 1.0);
            tl(&mut s, 16.0, 166.0, SANS, 10.5, 400, GREY, &format!("今日概况：完成 {done} 项 · 运行中 {running} 项"));
        }
    }

    // Forecast cards
    let qs = quotas(ctx);
    tl(&mut s, 16.0, 188.0, SANS, 10.5, 600, GREY, "额度预报");
    if qs.is_empty() {
        kit::rect(&mut s, 12.0, 196.0, 376.0, 90.0, 10.0, CARD);
        tm(&mut s, 200.0, 238.0, SANS, 12.0, 400, GREY, "暂无额度预报");
        tm(&mut s, 200.0, 256.0, SANS, 10.5, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    let gap = 8.0;
    let w = (376.0 - gap * (qs.len() as f32 - 1.0)) / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let x = 12.0 + i as f32 * (w + gap);
        let p = pct(q);
        kit::rect(&mut s, x, 196.0, w, 92.0, 10.0, CARD);
        let cx = x + w / 2.0;
        tm(&mut s, cx, 212.0, SANS, 11.0, 700, INK, &kit::fit(name(q), 11.0, w - 12.0));
        sky_icon(&mut s, quota_sky(p), cx, 234.0, 13.0, CARD);
        tm(&mut s, cx, 268.0, SANS, 18.0, 700, INK, &format!("{p}%"));
        if let Some(r) = refill(q, ctx.now_ts) {
            tm(&mut s, cx, 283.0, SANS, 10.0, 400, GREY, &kit::fit(&r, 10.0, w - 8.0));
        }
    }
    close(s)
}

fn weather_title(s: &mut String, ctx: &RenderContext, title: &str) {
    pin(s, 22.0, 18.0);
    tl(s, 34.0, 23.0, SANS, 13.0, 700, INK, title);
    tr(s, 384.0, 23.0, SANS, 11.0, 400, GREY, &date_cn(ctx.now_ts));
    kit::line(s, 12.0, 34.0, 388.0, 34.0, LIGHT, 1.0);
}

fn weather_history(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    weather_title(&mut s, ctx, "过去 24 小时");
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tm(&mut s, 200.0, 160.0, SANS, 12.0, 400, GREY, "过去 24 小时无天气变化");
        return close(s);
    }
    for (i, t) in tasks.iter().take(6).enumerate() {
        let y = 44.0 + i as f32 * 41.0;
        let loud = t.status == AgentStatus::Waiting;
        let bg = if loud { INK } else { CARD };
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        kit::rect(&mut s, 12.0, y, 376.0, 36.0, 8.0, bg);
        tl(&mut s, 22.0, y + 22.0, MONO, 11.0, 700, fg, &hhmm(event_ts(t)));
        let (sky, cond) = status_sky(t.status);
        if loud {
            kit::circle(&mut s, 80.0, y + 18.0, 13.0, WHITE);
        }
        sky_icon(&mut s, sky, 80.0, y + 18.0, 11.0, if loud { WHITE } else { CARD });
        tl(&mut s, 102.0, y + 16.0, SANS, 12.0, 600, fg, &kit::fit(&t.title, 12.0, 220.0));
        tl(&mut s, 102.0, y + 30.0, SANS, 10.0, 400, sub, &format!("{} · {}", t.agent, duration(t, ctx.now_ts)));
        tr(&mut s, 378.0, y + 23.0, SANS, 13.0, 700, fg, cond);
    }
    close(s)
}

fn weather_outlook(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    weather_title(&mut s, ctx, "额度预报");
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 160.0, SANS, 13.0, 400, GREY, "暂无额度预报");
        tm(&mut s, 200.0, 180.0, SANS, 11.0, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 44.0 + i as f32 * 80.0;
        let p = pct(q);
        kit::rect(&mut s, 12.0, y, 376.0, 72.0, 12.0, CARD);
        sky_icon(&mut s, quota_sky(p), 50.0, y + 34.0, 22.0, CARD);
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        tl(&mut s, 88.0, y + 24.0, SANS, 13.0, 700, INK, &kit::fit(&title, 13.0, 200.0));
        let windows: Vec<String> = [q.primary.as_ref(), q.secondary.as_ref()]
            .into_iter()
            .flatten()
            .map(|w| format!("{} {}%", w.label, w.remaining_rounded()))
            .collect();
        tl(&mut s, 88.0, y + 42.0, SANS, 10.5, 400, INK, &kit::fit(&windows.join(" · "), 10.5, 200.0));
        tl(&mut s, 88.0, y + 58.0, SANS, 10.0, 400, GREY, &refill(q, ctx.now_ts).unwrap_or_else(|| "额度充足".into()));
        tr(&mut s, 376.0, y + 46.0, SANS, 30.0, 700, INK, &format!("{p}%"));
    }
    close(s)
}
