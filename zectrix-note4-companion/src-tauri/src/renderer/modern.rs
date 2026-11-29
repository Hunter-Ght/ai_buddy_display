//! Modernist poster themes, where the data itself is the graphic:
//!
//! * `Rhythm` – after Josef Müller-Brockmann's Tonhalle concert posters: each AI allowance is a
//!   concentric arc whose length is the remaining share; the centre mark carries the agent state.
//!   With no allowance data the rings become an hour / minute clock.
//! * `Grid`   – after Wim Crouwel's Stedelijk posters and New Alphabet: numerals constructed from
//!   a stroke module on a visible registration grid; quotas shown as ten-module bars.
//!
//! Journal / Allowance pages reuse the shared Studio-style pages in `maison`.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::fmt::Write as _;

use chrono::{DateTime, Datelike, Local, Timelike, Utc};

use super::kit::{self, TextStyle};
use super::select_primary_and_active_tasks;
use crate::models::{AgentStatus, AgentTask, EInkTheme, PageKind, ProviderQuota, RenderContext};

const GROT: &str = "Inter, 'Noto Sans CJK SC'";
const CJK: &str = "'Noto Sans CJK SC'";
const INK: &str = "#111111";
const GREY: &str = "#7A7A7A";
const TRACK: &str = "#D2D2D2";

pub fn render(ctx: &RenderContext) -> Option<String> {
    if !matches!(ctx.theme, EInkTheme::Rhythm | EInkTheme::Grid) {
        return None;
    }
    Some(match ctx.page {
        PageKind::Timeline => super::maison::journal(ctx),
        PageKind::QuotaDetail => super::maison::allowance(ctx),
        _ if ctx.theme == EInkTheme::Rhythm => rhythm(ctx),
        _ => grid(ctx),
    })
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

fn hhmm(ts: i64) -> String {
    local(ts).format("%H:%M").to_string()
}

struct Hero<'a> {
    status: AgentStatus,
    task: Option<&'a AgentTask>,
    active: Vec<&'a AgentTask>,
    fresh: bool,
}

fn hero(ctx: &RenderContext) -> Hero<'_> {
    let (active, task) = select_primary_and_active_tasks(&ctx.tasks);
    let status = task.map(|t| t.status).unwrap_or(AgentStatus::Idle);
    Hero {
        status,
        task,
        active,
        fresh: status == AgentStatus::Done && task.is_some_and(|t| !t.acknowledged),
    }
}

fn pct(q: &ProviderQuota) -> u8 {
    q.primary
        .as_ref()
        .or(q.secondary.as_ref())
        .map(|w| w.remaining_rounded())
        .unwrap_or(0)
}

fn short(q: &ProviderQuota) -> &str {
    match q.id.as_str() {
        "claude_code" => "claude",
        "antigravity" => "antigravity",
        "codex" => "codex",
        _ => q.short_name.as_str(),
    }
}

fn minutes(t: &AgentTask, now: i64) -> i64 {
    (t.finished_at.unwrap_or(now) - t.started_at).max(0) / 60
}

fn done_at(t: &AgentTask) -> i64 {
    t.finished_at.unwrap_or(t.updated_at)
}

fn notes(ctx: &RenderContext) -> String {
    let mut parts = Vec::new();
    if ctx.demo_mode {
        parts.push("demo".to_string());
    }
    if let Some(b) = ctx.device.battery_percent.filter(|b| *b < 20) {
        parts.push(format!("battery {b}%"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("  ·  {}", parts.join(" · "))
    }
}

fn txt(s: &mut String, x: f32, y: f32, size: f32, weight: u16, fill: &str, content: &str) {
    kit::text(s, x, y, TextStyle::new(GROT, size, weight, fill), content);
}

// ===========================================================================
// 1. RHYTHM
// ===========================================================================

/// Arc from 12 o'clock, clockwise, covering `frac` of the circle.
fn arc(s: &mut String, cx: f32, cy: f32, r: f32, frac: f32, sw: f32, stroke: &str) {
    let frac = frac.clamp(0.0, 1.0);
    if frac <= 0.004 {
        return;
    }
    if frac >= 0.996 {
        kit::ring(s, cx, cy, r, stroke, sw);
        return;
    }
    let a = frac * TAU - FRAC_PI_2;
    let (ex, ey) = (cx + r * a.cos(), cy + r * a.sin());
    let large = if frac > 0.5 { 1 } else { 0 };
    let _ = write!(
        s,
        r##"<path d="M{cx:.1} {:.1} A{r} {r} 0 {large} 1 {ex:.1} {ey:.1}" fill="none" stroke="{stroke}" stroke-width="{sw}"/>"##,
        cy - r
    );
}

fn rhythm(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(8_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let (cx, cy) = (284.0, 150.0);
    let radii = [112.0, 87.0, 62.0];
    let sw = 15.0;

    // Rings: allowances, or an hour / minute clock when there is no allowance data.
    let rings: Vec<(String, f32)> = if ctx.active_quotas.is_empty() {
        let t = local(ctx.now_ts);
        vec![
            (format!("h {}", t.format("%H")), (t.hour() % 12) as f32 / 12.0 + t.minute() as f32 / 720.0),
            (format!("m {}", t.format("%M")), t.minute() as f32 / 60.0),
        ]
    } else {
        ctx.active_quotas
            .iter()
            .take(3)
            .map(|q| (format!("{} {}", short(q), pct(q)), pct(q) as f32 / 100.0))
            .collect()
    };
    for (i, (label, frac)) in rings.iter().enumerate() {
        let r = radii[i];
        kit::ring(&mut s, cx, cy, r, TRACK, 1.0);
        arc(&mut s, cx, cy, r, *frac, sw, INK);
        // label sits just left of where the arc starts (12 o'clock)
        kit::text(
            &mut s,
            cx - 12.0,
            cy - r + 4.0,
            TextStyle::new(GROT, 9.5, 600, INK).end(),
            label,
        );
    }

    // Centre mark: the agent state
    match h.status {
        AgentStatus::Working => {
            let start = (ctx.anim_frame % 6) as f32 / 6.0;
            let a0 = start * TAU - FRAC_PI_2;
            let a1 = a0 + TAU / 6.0;
            let r = 30.0;
            kit::ring(&mut s, cx, cy, r, TRACK, 1.0);
            let _ = write!(
                s,
                r##"<path d="M{:.1} {:.1} A{r} {r} 0 0 1 {:.1} {:.1}" fill="none" stroke="{INK}" stroke-width="7"/>"##,
                cx + r * a0.cos(),
                cy + r * a0.sin(),
                cx + r * a1.cos(),
                cy + r * a1.sin()
            );
        }
        AgentStatus::Done if h.fresh => kit::circle(&mut s, cx, cy, 30.0, INK),
        AgentStatus::Done => kit::circle(&mut s, cx, cy, 9.0, INK),
        AgentStatus::Waiting => kit::ring(&mut s, cx, cy, 27.0, INK, 7.0),
        AgentStatus::Error => {
            kit::line(&mut s, cx - 18.0, cy - 18.0, cx + 18.0, cy + 18.0, INK, 6.0);
            kit::line(&mut s, cx - 18.0, cy + 18.0, cx + 18.0, cy - 18.0, INK, 6.0);
        }
        AgentStatus::Idle => kit::circle(&mut s, cx, cy, 4.0, INK),
    }

    // Left column: lowercase status word, the work, the time.
    let now = local(ctx.now_ts);
    txt(
        &mut s,
        24.0,
        32.0,
        9.5,
        400,
        GREY,
        &format!("{:02}.{:02}  —  {}{}", now.day(), now.month(), hhmm(ctx.now_ts), notes(ctx)),
    );
    let (word, cn) = match (h.status, h.task) {
        _ if h.active.len() > 1 => (format!("working ×{}", h.active.len()), "多个 Agent 运行中".to_string()),
        (AgentStatus::Working, Some(t)) => ("working".into(), format!("运行中 · {} 分钟", minutes(t, ctx.now_ts))),
        (AgentStatus::Done, Some(t)) => ("done".into(), format!("{} 完成 · 用时 {} 分钟", hhmm(done_at(t)), minutes(t, ctx.now_ts))),
        (AgentStatus::Waiting, _) => ("your turn".into(), "等你确认".into()),
        (AgentStatus::Error, Some(t)) => ("paused".into(), format!("{} 中断", hhmm(t.updated_at))),
        _ => ("at rest".into(), "静候下一项任务".into()),
    };
    // keep the status word clear of the outer ring (≈ 150px column)
    let word_size = (150.0 / (word.chars().count() as f32 * 0.56)).min(31.0);
    txt(&mut s, 22.0, 84.0, word_size, 600, INK, &word);
    kit::text(&mut s, 24.0, 106.0, TextStyle::new(CJK, 11.0, 400, GREY), &cn);

    if h.active.len() > 1 {
        for (i, t) in h.active.iter().take(3).enumerate() {
            let y = 214.0 + i as f32 * 30.0;
            txt(&mut s, 24.0, y, 11.0, 600, INK, &t.agent);
            kit::text(&mut s, 24.0, y + 13.0, TextStyle::new(CJK, 9.5, 400, GREY), &kit::fit(&t.title, 9.5, 134.0));
        }
    } else if let Some(t) = h.task.filter(|_| h.status != AgentStatus::Idle) {
        let attention = h.fresh || h.status == AgentStatus::Waiting;
        let ax = if attention {
            kit::rect(&mut s, 24.0, 228.0, 8.0, 8.0, 0.0, INK);
            38.0
        } else {
            24.0
        };
        txt(&mut s, ax, 236.0, 12.0, 600, INK, &t.agent);
        for (i, l) in kit::wrap(&t.title, 12.0, 134.0, 2).iter().enumerate() {
            kit::text(&mut s, 24.0, 256.0 + i as f32 * 17.0, TextStyle::new(CJK, 12.0, 400, INK), l);
        }
    } else {
        kit::text(&mut s, 24.0, 256.0, TextStyle::new(CJK, 11.0, 400, GREY), "启动 Codex 或 Claude Code");
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// 2. GRID — constructed numerals
// ===========================================================================

/// Stroke centre-lines on a 3 × 5 unit box (stroke = 1 unit → glyph occupies 4 × 6 units).
fn glyph(c: char) -> Vec<(Vec<(f32, f32)>, bool)> {
    let k = 0.6; // 45° chamfer
    match c {
        '0' => vec![(vec![(k, 0.0), (3.0 - k, 0.0), (3.0, k), (3.0, 5.0 - k), (3.0 - k, 5.0), (k, 5.0), (0.0, 5.0 - k), (0.0, k)], true)],
        '1' => vec![(vec![(0.4, 1.0), (1.5, 0.0), (1.5, 5.0)], false)],
        '2' => vec![(vec![(0.0, k), (k, 0.0), (3.0 - k, 0.0), (3.0, k), (3.0, 2.0), (0.0, 5.0), (3.0, 5.0)], false)],
        '3' => vec![(vec![(0.0, 0.0), (3.0, 0.0), (1.3, 2.1), (3.0 - k, 2.1), (3.0, 2.1 + k), (3.0, 5.0 - k), (3.0 - k, 5.0), (0.0, 5.0)], false)],
        '4' => vec![(vec![(2.2, 5.0), (2.2, 0.0), (0.0, 3.4), (3.0, 3.4)], false)],
        '5' => vec![(vec![(3.0, 0.0), (0.0, 0.0), (0.0, 2.1), (3.0 - k, 2.1), (3.0, 2.1 + k), (3.0, 5.0 - k), (3.0 - k, 5.0), (0.0, 5.0)], false)],
        '6' => vec![(vec![(2.6, 0.0), (0.0, 2.6), (0.0, 5.0 - k), (k, 5.0), (3.0 - k, 5.0), (3.0, 5.0 - k), (3.0, 2.6 + k), (3.0 - k, 2.6), (0.0, 2.6)], false)],
        '7' => vec![(vec![(0.0, 0.0), (3.0, 0.0), (3.0, k), (1.1, 5.0)], false)],
        '8' => vec![
            (vec![(k, 0.0), (3.0 - k, 0.0), (3.0, k), (3.0, 2.2 - k), (3.0 - k, 2.2), (k, 2.2), (0.0, 2.2 - k), (0.0, k)], true),
            (vec![(k, 2.2), (3.0 - k, 2.2), (3.0, 2.2 + k), (3.0, 5.0 - k), (3.0 - k, 5.0), (k, 5.0), (0.0, 5.0 - k), (0.0, 2.2 + k)], true),
        ],
        '9' => vec![(vec![(0.4, 5.0), (3.0, 2.4), (3.0, k), (3.0 - k, 0.0), (k, 0.0), (0.0, k), (0.0, 2.4 - k), (k, 2.4), (3.0, 2.4)], false)],
        '-' => vec![(vec![(0.0, 2.5), (3.0, 2.5)], false)],
        _ => vec![],
    }
}

fn advance(c: char, u: f32) -> f32 {
    if c == ':' {
        2.0 * u
    } else {
        5.0 * u
    }
}

fn constructed_width(text: &str, u: f32) -> f32 {
    text.chars().map(|c| advance(c, u)).sum::<f32>() - u
}

/// Draws constructed numerals; `hollow` renders them as outlines (stroke knocked out in white).
fn constructed(s: &mut String, x: f32, y: f32, u: f32, text: &str, hollow: bool) {
    let mut gx = x;
    for c in text.chars() {
        if c == ':' {
            kit::rect(s, gx, y + 1.6 * u, u, u, 0.0, INK);
            kit::rect(s, gx, y + 3.6 * u, u, u, 0.0, INK);
            if hollow {
                kit::rect(s, gx + 2.0, y + 1.6 * u + 2.0, u - 4.0, u - 4.0, 0.0, "#FFFFFF");
                kit::rect(s, gx + 2.0, y + 3.6 * u + 2.0, u - 4.0, u - 4.0, 0.0, "#FFFFFF");
            }
            gx += advance(c, u);
            continue;
        }
        let mut d = String::new();
        for (pts, closed) in glyph(c) {
            for (i, (px, py)) in pts.iter().enumerate() {
                let _ = write!(
                    d,
                    "{}{:.1} {:.1} ",
                    if i == 0 { "M" } else { "L" },
                    gx + u / 2.0 + px * u,
                    y + u / 2.0 + py * u
                );
            }
            if closed {
                d.push('Z');
            }
        }
        let _ = write!(
            s,
            r##"<path d="{d}" fill="none" stroke="{INK}" stroke-width="{u}" stroke-linecap="square" stroke-linejoin="miter" stroke-miterlimit="2"/>"##
        );
        if hollow {
            let _ = write!(
                s,
                r##"<path d="{d}" fill="none" stroke="#FFFFFF" stroke-width="{:.1}" stroke-linecap="square" stroke-linejoin="miter" stroke-miterlimit="2"/>"##,
                u - 4.0
            );
        }
        gx += advance(c, u);
    }
}

fn grid(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);

    // Registration grid: small crosses on a 20px module
    let mut y = 20.0;
    while y < 300.0 {
        let mut x = 20.0;
        while x < 400.0 {
            kit::line(&mut s, x - 2.0, y, x + 2.0, y, TRACK, 1.0);
            kit::line(&mut s, x, y - 2.0, x, y + 2.0, TRACK, 1.0);
            x += 20.0;
        }
        y += 20.0;
    }

    // Header row
    let head = match (h.status, h.task) {
        _ if h.active.len() > 1 => format!("{} AGENTS — 运行中", h.active.len()),
        (AgentStatus::Working, Some(t)) => format!("{} — 运行中", t.agent.to_uppercase()),
        (AgentStatus::Done, Some(t)) => format!("{} — 已完成", t.agent.to_uppercase()),
        (AgentStatus::Waiting, Some(t)) => format!("{} — 等你确认", t.agent.to_uppercase()),
        (AgentStatus::Error, Some(t)) => format!("{} — 已中断", t.agent.to_uppercase()),
        _ => "NOTE4 — 静候".into(),
    };
    let attention = h.fresh || h.status == AgentStatus::Waiting;
    if attention {
        let w = kit::width(&head, 10.0) + head.chars().count() as f32 * 1.0 + 16.0;
        kit::rect(&mut s, 20.0, 14.0, w, 18.0, 0.0, INK);
        kit::text(&mut s, 28.0, 27.0, TextStyle::new(GROT, 10.0, 600, "#FFFFFF").spacing(1.0), &head);
    } else {
        kit::text(&mut s, 24.0, 27.0, TextStyle::new(GROT, 10.0, 600, INK).spacing(1.0), &head);
    }
    let now = local(ctx.now_ts);
    kit::text(
        &mut s,
        376.0,
        27.0,
        TextStyle::new(GROT, 10.0, 400, GREY).end(),
        &format!("{:02}.{:02}{}", now.day(), now.month(), notes(ctx).to_uppercase()),
    );

    // Hero numerals
    let (figure, caption, hollow) = match (h.status, h.task) {
        (AgentStatus::Working, Some(t)) => {
            let m = minutes(t, ctx.now_ts);
            (format!("{}:{:02}", m / 60, m % 60), "ELAPSED  已运行", false)
        }
        (AgentStatus::Done, Some(t)) => (hhmm(done_at(t)), "FINISHED AT  完成于", false),
        (AgentStatus::Waiting, Some(t)) => (hhmm(t.updated_at), "WAITING SINCE  等待自", true),
        (AgentStatus::Error, Some(t)) => (hhmm(t.updated_at), "STOPPED AT  中断于", true),
        _ => (hhmm(ctx.now_ts), "LOCAL TIME  此刻", false),
    };
    let u = 14.0;
    let w = constructed_width(&figure, u);
    let hx = if w > 352.0 { 24.0 } else { 20.0 };
    constructed(&mut s, hx, 40.0, u, &figure, hollow);
    kit::text(&mut s, 24.0, 144.0, TextStyle::new(GROT, 8.5, 600, GREY).spacing(1.5), caption);
    if h.status == AgentStatus::Working {
        // a single module ticking along the caption line
        let x = 240.0 + (ctx.anim_frame % 6) as f32 * 20.0;
        kit::rect(&mut s, x - 4.0, 136.0, 8.0, 8.0, 0.0, INK);
    }

    // The work
    let (title, meta) = match h.task {
        _ if h.active.len() > 1 => (
            h.active.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(" / "),
            h.active.iter().map(|t| t.agent.to_uppercase()).collect::<Vec<_>>().join(" + "),
        ),
        Some(t) if h.status != AgentStatus::Idle => (t.title.clone(), format!("{} · {}", t.agent.to_uppercase(), t.workspace)),
        _ => ("下一项任务开始时，这里会亮起来".into(), "CODEX · CLAUDE CODE · ANTIGRAVITY".into()),
    };
    kit::text(&mut s, 24.0, 178.0, TextStyle::new(CJK, 14.0, 400, INK), &kit::fit(&title, 14.0, 352.0));
    kit::text(&mut s, 24.0, 196.0, TextStyle::new(GROT, 9.0, 400, GREY).spacing(0.6), &kit::fit(&meta, 9.0, 352.0));

    // Allowances: small constructed numerals + ten-module bars
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        kit::text(&mut s, 24.0, 262.0, TextStyle::new(GROT, 9.0, 600, GREY).spacing(1.5), "NO ALLOWANCE DATA  未检测到额度");
    } else {
        for (i, q) in qs.iter().enumerate() {
            let x = 24.0 + i as f32 * 126.0;
            let p = pct(q);
            constructed(&mut s, x - 4.0, 216.0, 6.0, &p.to_string(), false);
            let lit = ((p as f32) / 10.0).round() as i32;
            for k in 0..10 {
                let bx = x + k as f32 * 11.0;
                if k < lit {
                    kit::rect(&mut s, bx, 262.0, 8.0, 8.0, 0.0, INK);
                } else {
                    kit::rect_stroke(&mut s, bx + 0.5, 262.5, 7.0, 7.0, 0.0, INK, 1.0);
                }
            }
            kit::text(&mut s, x, 288.0, TextStyle::new(GROT, 8.5, 600, INK).spacing(1.2), &short(q).to_uppercase());
        }
    }
    s.push_str("</svg>");
    s
}

