//! Tech-styled parallel-job boards: the lanes and roster layouts in three skins.
//!
//! * Console – dark terminal / observability dashboard, mono type, neon status colours.
//! * Clean   – light product UI (think Linear / Vercel): white cards, soft shadows, Inter.
//! * Bridge  – mission-control HUD: deep navy, grid, corner brackets, segmented meters.
//!
//! Each skin comes as `…Lanes` (a swimlane per job on a time axis, overlap visible) and
//! `…Roster` (four KPI counters, a dense job list, quotas on one line). Jobs use the same
//! priority as the 纸墨 boards: needs you → failed → done-unseen → running → seen today.

use std::fmt::Write as _;

use chrono::Datelike;

use super::ink::{board, hhmm, local, weekday, Board, Job, Lane};
use super::kit::{self, TextStyle};
use crate::models::{AgentStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

const W: f32 = 800.0;
const H: f32 = 480.0;

const MONO: &str = "JetBrains Mono, Noto Sans CJK SC";
const CJK: &str = "Noto Sans CJK SC";

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Console,
    Clean,
    Bridge,
}

struct Skin {
    style: Style,
    bg: &'static str,
    panel: &'static str,
    row: &'static str,
    line: &'static str,
    text: &'static str,
    soft: &'static str,
    muted: &'static str,
    track: &'static str,
    run: &'static str,
    wait: &'static str,
    err: &'static str,
    done: &'static str,
    radius: f32,
    dark: bool,
}

const CONSOLE: Skin = Skin {
    style: Style::Console,
    bg: "#0B0F14",
    panel: "#121922",
    row: "#0F151D",
    line: "#1F2A36",
    text: "#E6EDF3",
    soft: "#B4C0CC",
    muted: "#6B7A89",
    track: "#1C2631",
    run: "#38BDF8",
    wait: "#F5A524",
    err: "#F43F5E",
    done: "#22C55E",
    radius: 6.0,
    dark: true,
};

const CLEAN: Skin = Skin {
    style: Style::Clean,
    bg: "#F5F6F8",
    panel: "#FFFFFF",
    row: "#FAFBFC",
    line: "#E4E7EC",
    text: "#0F172A",
    soft: "#334155",
    muted: "#64748B",
    track: "#EEF0F4",
    run: "#6366F1",
    wait: "#F59E0B",
    err: "#EF4444",
    done: "#10B981",
    radius: 12.0,
    dark: false,
};

const BRIDGE: Skin = Skin {
    style: Style::Bridge,
    bg: "#050B1A",
    panel: "#0A1630",
    row: "#081329",
    line: "#18305A",
    text: "#DDE8FF",
    soft: "#A9BCE3",
    muted: "#5F78A8",
    track: "#0F2142",
    run: "#00E5FF",
    wait: "#FFB020",
    err: "#FF4D6D",
    done: "#3DFFA2",
    radius: 2.0,
    dark: true,
};

pub fn is_tech(theme: EInkTheme) -> bool {
    skin_for(theme).is_some()
}

fn skin_for(theme: EInkTheme) -> Option<(&'static Skin, bool)> {
    Some(match theme {
        EInkTheme::ConsoleLanes => (&CONSOLE, true),
        EInkTheme::ConsoleRoster => (&CONSOLE, false),
        EInkTheme::CleanLanes => (&CLEAN, true),
        EInkTheme::CleanRoster => (&CLEAN, false),
        EInkTheme::BridgeLanes => (&BRIDGE, true),
        EInkTheme::BridgeRoster => (&BRIDGE, false),
        _ => return None,
    })
}

pub fn render(ctx: &RenderContext) -> Option<String> {
    let (skin, lanes_layout) = skin_for(ctx.theme)?;
    Some(match ctx.page {
        // Journal / allowance: the speaker draws its own; the Mac fallback uses a modern page.
        PageKind::Timeline | PageKind::QuotaDetail => {
            let mut c = ctx.clone();
            c.theme = if skin.dark { EInkTheme::Terminal } else { EInkTheme::EditorialSwiss };
            super::build_svg(&c)
        }
        _ if lanes_layout => lanes(ctx, skin),
        _ => roster(ctx, skin),
    })
}

/// Colours for the speaker's own pages (today / quota / companion).
pub fn palette_value(theme: EInkTheme) -> Option<serde_json::Value> {
    let (k, _) = skin_for(theme)?;
    Some(serde_json::json!({
        "bg": k.bg, "surface": k.panel, "halo": k.track, "ink": k.text, "muted": k.muted,
        "line": k.line, "accent": k.run, "ok": k.done, "alert": k.wait, "error": k.err, "track": k.track,
    }))
}

pub fn backdrop(theme: EInkTheme) -> Option<(u8, u8, u8)> {
    let (k, _) = skin_for(theme)?;
    let hex = u32::from_str_radix(&k.bg[1..], 16).ok()?;
    Some(((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
}

// ---------------------------------------------------------------------------
// Wording & time
// ---------------------------------------------------------------------------

fn color(k: &Skin, j: &Job) -> &'static str {
    if j.lane == Lane::Seen {
        return k.muted;
    }
    match j.t.status {
        AgentStatus::Waiting => k.wait,
        AgentStatus::Error => k.err,
        AgentStatus::Done => k.done,
        _ => k.run,
    }
}

fn tag(j: &Job) -> &'static str {
    match j.lane {
        Lane::NeedsYou => "WAIT",
        Lane::Failed => "FAIL",
        Lane::Fresh => "DONE",
        Lane::Running => "RUN",
        Lane::Seen => "SEEN",
    }
}

fn verb(j: &Job) -> &'static str {
    match j.lane {
        Lane::NeedsYou => "等你处理",
        Lane::Failed => "执行失败",
        Lane::Fresh => "完成 · 未查看",
        Lane::Running => "运行中",
        Lane::Seen => {
            if j.t.status == AgentStatus::Error {
                "失败 · 已查看"
            } else {
                "已完成"
            }
        }
    }
}

fn verb_short(j: &Job) -> &'static str {
    match j.lane {
        Lane::Fresh => "完成未读",
        Lane::Seen if j.t.status == AgentStatus::Error => "已查看",
        _ => verb(j),
    }
}

/// Like [`when`] without the run time for finished work (narrow columns).
fn when_short(j: &Job, now: i64) -> String {
    match j.t.status {
        AgentStatus::Done => format!("{} 完成", hhmm(j.t.finished_at.unwrap_or(j.t.updated_at))),
        _ => when(j, now),
    }
}

/// Compact durations: 45s, 21m, 1h05m.
fn d(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else {
        format!("{}h{:02}m", s / 3600, (s % 3600) / 60)
    }
}

fn when(j: &Job, now: i64) -> String {
    let t = j.t;
    let end = t.finished_at.unwrap_or(t.updated_at);
    match t.status {
        AgentStatus::Working => format!("运行 {}", d(now - t.started_at)),
        AgentStatus::Waiting => format!("已等 {}", d(now - t.updated_at)),
        AgentStatus::Error => format!("{} 失败", hhmm(end)),
        _ => format!("{} 完成 · 用时 {}", hhmm(end), d(end - t.started_at)),
    }
}

// ---------------------------------------------------------------------------
// Shared drawing
// ---------------------------------------------------------------------------

fn open(s: &mut String, k: &Skin) {
    s.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" viewBox="0 0 800 480">"##);
    let _ = write!(
        s,
        r##"<defs><pattern id="hatch" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="3" height="8" fill="{}" fill-opacity="0.35"/></pattern></defs>"##,
        if k.dark { "#000000" } else { "#FFFFFF" }
    );
    kit::rect(s, 0.0, 0.0, W, H, 0.0, k.bg);
    match k.style {
        Style::Console => {
            // Faint dot grid.
            let mut y = 20.0;
            while y < H {
                let mut x = 20.0;
                while x < W {
                    let _ = write!(s, r##"<circle cx="{x}" cy="{y}" r="0.8" fill="{}"/>"##, k.line);
                    x += 24.0;
                }
                y += 24.0;
            }
        }
        Style::Bridge => {
            // Grid + corner brackets + a top scan line.
            let mut x = 0.0;
            while x <= W {
                let _ = write!(s, r##"<line x1="{x}" y1="0" x2="{x}" y2="480" stroke="{}" stroke-opacity="0.35" stroke-width="0.6"/>"##, k.line);
                x += 40.0;
            }
            let mut y = 0.0;
            while y <= H {
                let _ = write!(s, r##"<line x1="0" y1="{y}" x2="800" y2="{y}" stroke="{}" stroke-opacity="0.35" stroke-width="0.6"/>"##, k.line);
                y += 40.0;
            }
            let c = k.run;
            let _ = write!(
                s,
                r##"<g stroke="{c}" stroke-width="2" fill="none" stroke-opacity="0.8"><path d="M6 20 V6 H20"/><path d="M780 6 H794 V20"/><path d="M6 460 V474 H20"/><path d="M780 474 H794 V460"/></g>"##
            );
        }
        Style::Clean => {}
    }
}

/// A card/panel; Clean gets a soft shadow, Bridge a cyan hairline.
fn panel(s: &mut String, k: &Skin, x: f32, y: f32, w: f32, h: f32) {
    if k.style == Style::Clean {
        let _ = write!(
            s,
            r##"<rect x="{x:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" rx="{}" fill="#0F172A" fill-opacity="0.05"/>"##,
            y + 2.0,
            k.radius
        );
    }
    kit::rect(s, x, y, w, h, k.radius, k.panel);
    kit::rect_stroke(s, x, y, w, h, k.radius, k.line, 1.0);
}

/// Status icon: spinner ring (running), pause (waiting), × (failed), ✓ (done).
fn icon(s: &mut String, k: &Skin, j: &Job, cx: f32, cy: f32, r: f32) {
    let c = color(k, j);
    let seen = j.lane == Lane::Seen;
    match j.t.status {
        AgentStatus::Working => {
            let _ = write!(
                s,
                r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="none" stroke="{c}" stroke-opacity="0.25" stroke-width="{sw:.1}"/><path d="M{cx:.1} {:.1} A{r:.1} {r:.1} 0 1 1 {:.1} {cy:.1}" fill="none" stroke="{c}" stroke-width="{sw:.1}" stroke-linecap="round"/>"##,
                cy - r,
                cx - r,
                sw = r * 0.34
            );
        }
        _ if seen => {
            kit::ring(s, cx, cy, r, c, 1.6);
            glyph(s, j.t.status, cx, cy, r * 0.8, c);
        }
        st => {
            kit::circle(s, cx, cy, r, c);
            glyph(s, st, cx, cy, r * 0.8, if k.dark { k.bg } else { "#FFFFFF" });
        }
    }
}

fn glyph(s: &mut String, st: AgentStatus, cx: f32, cy: f32, g: f32, c: &str) {
    let sw = (g * 0.28).max(1.6);
    match st {
        AgentStatus::Waiting => {
            let _ = write!(
                s,
                r##"<g stroke="{c}" stroke-width="{sw:.1}" stroke-linecap="round"><line x1="{a:.1}" y1="{t:.1}" x2="{a:.1}" y2="{b:.1}"/><line x1="{e:.1}" y1="{t:.1}" x2="{e:.1}" y2="{b:.1}"/></g>"##,
                a = cx - g * 0.3,
                e = cx + g * 0.3,
                t = cy - g * 0.45,
                b = cy + g * 0.45
            );
        }
        AgentStatus::Error => {
            let o = g * 0.42;
            let _ = write!(
                s,
                r##"<g stroke="{c}" stroke-width="{sw:.1}" stroke-linecap="round"><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/></g>"##,
                cx - o, cy - o, cx + o, cy + o, cx + o, cy - o, cx - o, cy + o
            );
        }
        _ => {
            let _ = write!(
                s,
                r##"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}" fill="none" stroke="{c}" stroke-width="{sw:.1}" stroke-linecap="round" stroke-linejoin="round"/>"##,
                cx - g * 0.5, cy + g * 0.02, cx - g * 0.12, cy + g * 0.4, cx + g * 0.52, cy - g * 0.38
            );
        }
    }
}

/// Small mono tag like `RUN`, outlined in the status colour.
fn tag_pill(s: &mut String, k: &Skin, j: &Job, x: f32, y: f32) -> f32 {
    let t = tag(j);
    let c = color(k, j);
    let w = kit::width_r(t, 11.0, 0.62) + 12.0;
    let _ = write!(
        s,
        r##"<rect x="{x:.1}" y="{:.1}" width="{w:.1}" height="17" rx="{}" fill="{c}" fill-opacity="0.14" stroke="{c}" stroke-opacity="0.6" stroke-width="1"/>"##,
        y - 13.0,
        if k.style == Style::Clean { 8.5 } else { 3.0 }
    );
    kit::text(s, x + 6.0, y, TextStyle::new(MONO, 11.0, 700, c).spacing(0.5), t);
    w
}

/// Title row + KPI chips. Returns nothing; occupies y ∈ [18, 70].
fn header(s: &mut String, k: &Skin, ctx: &RenderContext, b: &Board, title: &str, code: &str) {
    let now = ctx.now_ts;
    let live = b.running + b.waiting > 0;
    let dot_c = if b.waiting + b.failed > 0 { k.wait } else if live { k.run } else { k.muted };
    kit::circle(s, 38.0, 44.0, 5.0, dot_c);
    let _ = write!(s, r##"<circle cx="38" cy="44" r="9" fill="none" stroke="{dot_c}" stroke-opacity="0.35" stroke-width="2"/>"##);
    kit::text(s, 54.0, 52.0, TextStyle::new(CJK, 24.0, 700, k.text), title);
    let tw = kit::width(title, 24.0);
    let date = format!("{} · {}/{} {} {}", code, local(now).month(), local(now).day(), weekday(now), hhmm(now));
    kit::text(s, 54.0 + tw + 12.0, 51.0, TextStyle::new(MONO, 12.5, 400, k.muted).spacing(0.4), &date);

    let chips: [(usize, &str, &str); 4] = [
        (b.waiting, "等你", k.wait),
        (b.failed, "失败", k.err),
        (b.fresh, "未读", k.done),
        (b.running, "运行", k.run),
    ];
    let mut x = W - 30.0;
    for (n, label, c) in chips.iter().rev() {
        let num = n.to_string();
        let nw = kit::width_r(&num, 18.0, 0.62);
        let w = 14.0 + nw + 5.0 + kit::width(label, 13.0) + 12.0;
        x -= w;
        let on = *n > 0;
        let rx = if k.style == Style::Clean { 15.0 } else { 4.0 };
        if on {
            let _ = write!(
                s,
                r##"<rect x="{x:.1}" y="29" width="{w:.1}" height="30" rx="{rx}" fill="{c}" fill-opacity="{}" stroke="{c}" stroke-opacity="0.7" stroke-width="1"/>"##,
                if k.dark { 0.16 } else { 0.12 }
            );
        } else {
            kit::rect_stroke(s, x, 29.0, w, 30.0, rx, k.line, 1.0);
        }
        kit::circle(s, x + 10.0, 44.0, 3.0, if on { c } else { k.line });
        kit::text(s, x + 17.0, 50.5, TextStyle::new(MONO, 18.0, 700, if on { c } else { k.muted }), &num);
        kit::text(s, x + 17.0 + nw + 4.0, 49.0, TextStyle::new(CJK, 13.0, 400, if on { k.soft } else { k.muted }), label);
        x -= 6.0;
    }
}

fn empty(s: &mut String, k: &Skin, b: &Board) {
    let cx = W / 2.0;
    kit::ring(s, cx, 210.0, 34.0, k.done, 3.0);
    glyph(s, AgentStatus::Done, cx, 210.0, 28.0, k.done);
    kit::text(s, cx, 282.0, TextStyle::new(CJK, 24.0, 700, k.text).middle(), "全部空闲");
    let sub = if b.done_today > 0 {
        format!("今天完成 {} 个任务 · 都已查看", b.done_today)
    } else {
        "有 Agent 开始运行后会出现在这里".into()
    };
    kit::text(s, cx, 312.0, TextStyle::new(CJK, 15.0, 400, k.muted).middle(), &sub);
}

// ---------------------------------------------------------------------------
// Lanes
// ---------------------------------------------------------------------------

fn lanes(ctx: &RenderContext, k: &Skin) -> String {
    let b = board(ctx);
    let now = ctx.now_ts;
    let mut s = String::with_capacity(30_000);
    open(&mut s, k);
    header(&mut s, k, ctx, &b, "并行任务", "LANES");
    if b.jobs.is_empty() {
        empty(&mut s, k, &b);
        s.push_str("</svg>");
        return s;
    }
    let oldest = b.jobs.iter().map(|j| j.t.started_at).min().unwrap_or(now);
    let span = (now - oldest).clamp(3 * 3600, 8 * 3600) as f32;
    let start = now as f32 - span;
    let left = 30.0;
    let right = W - 30.0;
    let name_w = 232.0;
    let ax0 = left + name_w + 14.0;
    let ax1 = 596.0;
    let top = 80.0;
    let max_rows = 7usize;
    let rows = b.jobs.len().min(max_rows);
    let foot = H - 46.0;
    let row_h = ((foot - top - 28.0) / rows.max(5) as f32).min(54.0);
    let x_of = |ts: i64| ax0 + ((ts as f32 - start) / span).clamp(0.0, 1.0) * (ax1 - ax0);
    let body_h = row_h * rows as f32;

    // The panel always fills the space; spare room says the rest are idle.
    panel(&mut s, k, left - 8.0, top, right - left + 16.0, foot - top);
    // Axis
    let ay = top + 20.0;
    let hours = (span / 3600.0).round() as i64;
    for h in 0..=hours {
        let x = x_of(now - h * 3600);
        let label = if h == 0 { "NOW".to_string() } else { format!("-{h}h") };
        kit::text(&mut s, x, ay, TextStyle::new(MONO, 11.0, 700, if h == 0 { k.run } else { k.muted }).middle(), &label);
        if h > 0 {
            kit::dashed(&mut s, x, ay + 8.0, x, top + 28.0 + body_h, k.line, 1.0, "2 4");
        }
    }
    kit::text(&mut s, left + 4.0, ay, TextStyle::new(MONO, 11.0, 700, k.muted).spacing(0.6), "AGENT / TASK");
    kit::text(&mut s, right - 4.0, ay, TextStyle::new(MONO, 11.0, 700, k.muted).end().spacing(0.6), "STATUS");

    for (i, j) in b.jobs.iter().take(rows).enumerate() {
        let y = top + 28.0 + i as f32 * row_h;
        let cy = y + row_h / 2.0;
        let c = color(k, j);
        if i % 2 == 1 {
            kit::rect(&mut s, left - 7.0, y, right - left + 14.0, row_h, 0.0, k.row);
        }
        if i > 0 {
            kit::line(&mut s, left, y, right, y, k.line, 1.0);
        }
        if matches!(j.lane, Lane::NeedsYou | Lane::Failed) {
            kit::rect(&mut s, left - 8.0, y + 4.0, 3.0, row_h - 8.0, 1.5, c);
        }
        icon(&mut s, k, j, left + 12.0, cy, 9.0);
        let seen = j.lane == Lane::Seen;
        kit::text(&mut s, left + 30.0, cy - 3.0, TextStyle::new(CJK, 15.0, 700, if seen { k.muted } else { k.text }), &kit::fit(j.title(), 15.0, name_w - 30.0));
        let sub = if j.detail().is_empty() { j.who() } else { format!("{} · {}", j.who(), j.detail()) };
        kit::text(&mut s, left + 30.0, cy + 15.0, TextStyle::new(CJK, 12.0, 400, if j.lane == Lane::Failed { k.err } else { k.muted }), &kit::fit(&sub, 12.0, name_w - 30.0));

        // Bar
        let end_ts = match j.t.status {
            AgentStatus::Working | AgentStatus::Waiting => now,
            _ => j.t.finished_at.unwrap_or(j.t.updated_at),
        };
        let bx0 = x_of(j.t.started_at);
        let bx1 = x_of(end_ts).max(bx0 + 6.0);
        let bh = if k.style == Style::Bridge { 10.0 } else { 12.0 };
        kit::rect(&mut s, ax0, cy - bh / 2.0, ax1 - ax0, bh, bh / 2.0, k.track);
        if k.style == Style::Bridge {
            // Segmented meter.
            let mut x = bx0;
            while x < bx1 {
                let w = (bx1 - x).min(6.0);
                kit::rect(&mut s, x, cy - bh / 2.0, w, bh, 0.0, c);
                x += 8.0;
            }
        } else {
            let _ = write!(
                s,
                r##"<rect x="{bx0:.1}" y="{:.1}" width="{:.1}" height="{bh}" rx="{}" fill="{c}" fill-opacity="{}"/>"##,
                cy - bh / 2.0,
                bx1 - bx0,
                bh / 2.0,
                if seen { 0.5 } else { 1.0 }
            );
            if j.t.status == AgentStatus::Working {
                let _ = write!(s, r##"<rect x="{bx0:.1}" y="{:.1}" width="{:.1}" height="{bh}" rx="{}" fill="url(#hatch)"/>"##, cy - bh / 2.0, bx1 - bx0, bh / 2.0);
            }
        }
        if j.t.status == AgentStatus::Working || j.t.status == AgentStatus::Waiting {
            let _ = write!(s, r##"<circle cx="{bx1:.1}" cy="{cy:.1}" r="9" fill="{c}" fill-opacity="0.22"/>"##);
            kit::circle(&mut s, bx1, cy, 4.5, c);
        } else {
            kit::circle(&mut s, bx1, cy, 7.0, k.panel);
            icon(&mut s, k, j, bx1, cy, 7.0);
        }
        // Status column: tag + verb on one line, the time that matters below.
        let tx = ax1 + 20.0;
        let tw = tag_pill(&mut s, k, j, tx, cy - 2.0);
        kit::text(&mut s, tx + tw + 7.0, cy - 2.0, TextStyle::new(CJK, 13.0, 700, c), &kit::fit(verb_short(j), 13.0, right - tx - tw - 7.0));
        kit::text(&mut s, tx, cy + 16.0, TextStyle::new(MONO, 11.5, 400, k.muted), &kit::fit(&when_short(j, now), 11.5, right - tx));
    }
    // NOW line
    let nx = x_of(now);
    let _ = write!(s, r##"<line x1="{nx:.1}" y1="{:.1}" x2="{nx:.1}" y2="{:.1}" stroke="{}" stroke-width="1.4" stroke-opacity="0.9"/>"##, ay + 6.0, top + 28.0 + body_h, k.run);
    if b.jobs.len() > rows {
        kit::text(&mut s, left, foot - 10.0, TextStyle::new(CJK, 12.0, 400, k.muted), &format!("另有 {} 个已查看的任务未列出", b.jobs.len() - rows));
    } else if foot - (top + 28.0 + body_h) > 70.0 {
        let cy = (top + 28.0 + body_h + foot) / 2.0;
        kit::text(&mut s, W / 2.0, cy, TextStyle::new(CJK, 14.0, 400, k.muted).middle(), &format!("其他 Agent 空闲中 · 今天已完成 {} 个任务", b.done_today));
    }
    quotas(&mut s, k, &ctx.active_quotas, 30.0, H - 20.0, W - 60.0);
    s.push_str("</svg>");
    s
}

// ---------------------------------------------------------------------------
// Roster
// ---------------------------------------------------------------------------

fn roster(ctx: &RenderContext, k: &Skin) -> String {
    let b = board(ctx);
    let now = ctx.now_ts;
    let mut s = String::with_capacity(28_000);
    open(&mut s, k);
    header(&mut s, k, ctx, &b, "Agent 状态", "ROSTER");

    // KPI cards
    let cells: [(usize, &str, &str, &str, &str); 4] = [
        (b.waiting, "WAITING", "等你处理", k.wait, if b.waiting > 0 { "回电脑看一眼" } else { "无需操作" }),
        (b.failed, "FAILED", "执行失败", k.err, if b.failed > 0 { "需要排查" } else { "一切正常" }),
        (b.fresh, "DONE", "完成未读", k.done, if b.fresh > 0 { "可以回去看了" } else { "暂无" }),
        (b.running, "RUNNING", "运行中", k.run, if b.running > 0 { "安心等待" } else { "全部空闲" }),
    ];
    let gx = 10.0;
    let cw = (W - 60.0 - gx * 3.0) / 4.0;
    let ky = 74.0;
    let kh = 70.0;
    for (i, (n, code, label, c, hint)) in cells.iter().enumerate() {
        let x = 30.0 + i as f32 * (cw + gx);
        panel(&mut s, k, x, ky, cw, kh);
        let on = *n > 0;
        if on {
            let _ = write!(s, r##"<rect x="{x:.1}" y="{ky}" width="{cw:.1}" height="3" rx="1.5" fill="{c}"/>"##);
        }
        kit::text(&mut s, x + 14.0, ky + 22.0, TextStyle::new(MONO, 10.5, 700, if on { c } else { k.muted }).spacing(1.0), code);
        kit::text(&mut s, x + 14.0, ky + 58.0, TextStyle::new(MONO, 34.0, 700, if on { k.text } else { k.muted }), &n.to_string());
        let nx = x + 14.0 + kit::width_r(&n.to_string(), 34.0, 0.62) + 10.0;
        kit::text(&mut s, nx, ky + 42.0, TextStyle::new(CJK, 13.0, 700, if on { k.soft } else { k.muted }), label);
        kit::text(&mut s, nx, ky + 59.0, TextStyle::new(CJK, 11.5, 400, if on { c } else { k.muted }), hint);
    }

    // List
    let top = ky + kh + 12.0;
    let foot = H - 46.0;
    panel(&mut s, k, 30.0, top, W - 60.0, foot - top);
    if b.jobs.is_empty() {
        kit::text(&mut s, W / 2.0, top + (foot - top) / 2.0, TextStyle::new(CJK, 20.0, 700, k.text).middle(), "全部空闲");
        kit::text(&mut s, W / 2.0, top + (foot - top) / 2.0 + 26.0, TextStyle::new(CJK, 13.0, 400, k.muted).middle(), &format!("今天完成 {} 个任务", b.done_today));
    } else {
        let max = 5usize;
        let rows = if b.jobs.len() > max { max - 1 } else { b.jobs.len() };
        let row_h = (foot - top) / max as f32;
        for (i, j) in b.jobs.iter().take(rows).enumerate() {
            let y = top + i as f32 * row_h;
            let cy = y + row_h / 2.0;
            let c = color(k, j);
            if i > 0 {
                kit::line(&mut s, 44.0, y, W - 44.0, y, k.line, 1.0);
            }
            if matches!(j.lane, Lane::NeedsYou | Lane::Failed) {
                kit::rect(&mut s, 30.0, y + 6.0, 3.0, row_h - 12.0, 1.5, c);
            }
            icon(&mut s, k, j, 58.0, cy, 11.0);
            let seen = j.lane == Lane::Seen;
            kit::text(&mut s, 80.0, cy - 3.0, TextStyle::new(CJK, 16.0, 700, if seen { k.muted } else { k.text }), &kit::fit(j.title(), 16.0, 400.0));
            let sub = if j.detail().is_empty() { j.who() } else { format!("{} · {}", j.who(), j.detail()) };
            kit::text(&mut s, 80.0, cy + 16.0, TextStyle::new(CJK, 12.5, 400, if j.lane == Lane::Failed { k.err } else { k.muted }), &kit::fit(&sub, 12.5, 420.0));
            let tw = tag_pill(&mut s, k, j, 520.0, cy - 2.0);
            kit::text(&mut s, 520.0 + tw + 8.0, cy - 2.0, TextStyle::new(CJK, 13.0, 700, c), verb(j));
            kit::text(&mut s, 520.0, cy + 16.0, TextStyle::new(MONO, 11.5, 400, k.muted), &kit::fit(&when(j, now), 11.5, W - 44.0 - 520.0));
        }
        if b.jobs.len() > rows {
            let rest = &b.jobs[rows..];
            let y = top + rows as f32 * row_h;
            kit::line(&mut s, 44.0, y, W - 44.0, y, k.line, 1.0);
            let cy = y + row_h / 2.0 + 5.0;
            let names: Vec<String> = rest.iter().map(|j| format!("{} {}", j.t.agent, verb_short(j))).collect();
            kit::text(&mut s, 80.0, cy, TextStyle::new(CJK, 12.5, 400, k.muted), &kit::fit(&format!("还有 {} 个：{}", rest.len(), names.join(" · ")), 12.5, W - 124.0));
        }
    }
    quotas(&mut s, k, &ctx.active_quotas, 30.0, H - 20.0, W - 60.0);
    s.push_str("</svg>");
    s
}

fn quotas(s: &mut String, k: &Skin, qs: &[ProviderQuota], x: f32, y: f32, w: f32) {
    let qs: Vec<&ProviderQuota> = qs.iter().filter(|q| q.primary.is_some()).take(4).collect();
    kit::text(s, x, y, TextStyle::new(MONO, 11.0, 700, k.muted).spacing(0.8), "QUOTA");
    if qs.is_empty() {
        kit::text(s, x + 54.0, y, TextStyle::new(CJK, 12.0, 400, k.muted), "未检测到额度");
        return;
    }
    let x0 = x + 54.0;
    let cell = (w - 54.0) / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let pct = q.primary.as_ref().map(|p| p.remaining_percent).unwrap_or(0.0).clamp(0.0, 100.0);
        let c = if pct <= 15.0 { k.err } else if pct <= 40.0 { k.wait } else { k.done };
        let cx = x0 + i as f32 * cell;
        let name = kit::fit(&q.name, 12.0, cell * 0.42);
        kit::text(s, cx, y, TextStyle::new(CJK, 12.0, 400, k.soft), &name);
        let bx = cx + kit::width(&name, 12.0) + 8.0;
        let bw = (cell - (bx - cx) - 50.0).max(24.0);
        kit::rect(s, bx, y - 8.0, bw, 6.0, 3.0, k.track);
        kit::rect(s, bx, y - 8.0, (bw * pct / 100.0).max(3.0), 6.0, 3.0, c);
        kit::text(s, bx + bw + 6.0, y, TextStyle::new(MONO, 12.0, 700, c), &format!("{}%", pct.round() as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AgentTask, DeviceState, GiftCardConfig};

    #[test]
    fn every_tech_board_renders_empty_single_and_crowded() {
        let now = 1_800_000_000 + 12 * 3600;
        let task = |i: usize| AgentTask {
            id: i.to_string(),
            agent: "Codex".into(),
            workspace: format!("ws{i}"),
            title: format!("任务 {i}"),
            detail: "运行 cargo test".into(),
            status: [AgentStatus::Working, AgentStatus::Waiting, AgentStatus::Done, AgentStatus::Error][i % 4],
            started_at: now - 600 - i as i64 * 1200,
            updated_at: now - 60,
            finished_at: (i % 4 >= 2).then_some(now - 60),
            acknowledged: i > 5,
            pid: None,
            source: "test".into(),
        };
        let crowded: Vec<AgentTask> = (0..10).map(task).collect();
        for theme in [
            EInkTheme::ConsoleLanes,
            EInkTheme::ConsoleRoster,
            EInkTheme::CleanLanes,
            EInkTheme::CleanRoster,
            EInkTheme::BridgeLanes,
            EInkTheme::BridgeRoster,
        ] {
            assert!(palette_value(theme).is_some() && backdrop(theme).is_some());
            for tasks in [vec![], crowded[..1].to_vec(), crowded.clone()] {
                let ctx = RenderContext {
                    page: PageKind::Overview,
                    theme,
                    anim_frame: 0,
                    now_ts: now,
                    device: DeviceState::default(),
                    tasks,
                    active_quotas: vec![],
                    gift_card: GiftCardConfig::default(),
                    demo_mode: false,
                };
                let svg = render(&ctx).expect("tech theme renders");
                resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).expect("valid SVG");
            }
        }
    }
}
