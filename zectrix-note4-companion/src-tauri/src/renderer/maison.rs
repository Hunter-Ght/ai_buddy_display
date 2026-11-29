//! "Maison" collection — e-ink layouts in the visual grammar of contemporary European luxury and
//! tech brand posters: tracked uppercase wordmarks, Didone display numerals, thin grotesks,
//! one hero element per screen and a lot of white (or black) space.
//!
//! * `Maison` – centred fragrance-poster composition around one huge Didone figure.
//! * `Noir`   – black campaign block with a bold tracked wordmark (the agent), white details below.
//! * `Cover`  – fashion-magazine cover: Didone masthead, italic cover lines, quota "headlines".
//! * `Studio` – product-page minimalism: two-tone headline, ultra-thin giant numerals.
//!
//! All four also share a matching Journal (记事) and Allowance (余量) page.

use std::fmt::Write as _;

use chrono::{DateTime, Datelike, Local, Utc};

use super::esc;
use super::kit::{self, TextStyle};
use super::select_primary_and_active_tasks;
use crate::models::{AgentStatus, AgentTask, EInkTheme, PageKind, ProviderQuota, RenderContext};

pub const DIDONE: &str = "'Bodoni Moda', 'Noto Serif SC'";
/// Small-optical-size cut with sturdier hairlines; e-ink loses the display cut's hairlines < ~50px.
pub const DIDONE_T: &str = "'Bodoni Moda Text', 'Noto Serif SC'";
pub const GROT: &str = "Inter, 'Noto Sans SC Light', 'Noto Sans CJK SC'";
pub const GROT_DISPLAY: &str = "'Inter Display', Inter";
pub const HEI: &str = "'Noto Sans SC Light', 'Noto Sans CJK SC'";

const INK: &str = "#111111";
const SOFT: &str = "#4A4A4A";
const MUTED: &str = "#8A8A8A";
const HAIR: &str = "#CFCFCF";

pub fn render(ctx: &RenderContext) -> Option<String> {
    if !matches!(
        ctx.theme,
        EInkTheme::Maison | EInkTheme::Noir | EInkTheme::Cover | EInkTheme::Studio
    ) {
        return None;
    }
    Some(match ctx.page {
        PageKind::Timeline => journal(ctx),
        PageKind::QuotaDetail => allowance(ctx),
        _ => match ctx.theme {
            EInkTheme::Maison => maison(ctx),
            EInkTheme::Noir => noir(ctx),
            EInkTheme::Cover => cover(ctx),
            _ => studio(ctx),
        },
    })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

/// Approximate advance width of Inter / Bodoni text including letter-spacing.
fn tw(text: &str, size: f32, ls: f32) -> f32 {
    text.chars()
        .map(|c| {
            let w = if !c.is_ascii() {
                1.0
            } else if c == ' ' {
                0.28
            } else if c.is_ascii_uppercase() {
                0.68
            } else if c.is_ascii_digit() {
                0.6
            } else if ".,:;'′″·".contains(c) {
                0.3
            } else {
                0.53
            };
            w * size + ls
        })
        .sum()
}

#[derive(Clone, Copy, PartialEq)]
enum Al {
    L,
    C,
    R,
}

/// Tracked text. SVG letter-spacing also trails the last glyph, so centred / right-aligned
/// runs are nudged by the trailing space to sit optically where intended.
#[allow(clippy::too_many_arguments)]
fn tt(s: &mut String, x: f32, y: f32, size: f32, weight: u16, family: &str, fill: &str, ls: f32, al: Al, text: &str) {
    let (anchor, dx) = match al {
        Al::L => ("start", 0.0),
        Al::C => ("middle", ls / 2.0),
        Al::R => ("end", ls),
    };
    let _ = write!(
        s,
        r##"<text x="{:.1}" y="{y:.1}" font-family="{family}" font-weight="{weight}" font-size="{size}" fill="{fill}" text-anchor="{anchor}" letter-spacing="{ls}">{}</text>"##,
        x + dx,
        esc(text)
    );
}

fn italic(s: &mut String, x: f32, y: f32, size: f32, family: &str, fill: &str, al: Al, text: &str) {
    let st = TextStyle::new(family, size, 400, fill).italic();
    let st = match al {
        Al::L => st,
        Al::C => st.middle(),
        Al::R => st.end(),
    };
    kit::text(s, x, y, st, text);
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

fn short_name(q: &ProviderQuota) -> String {
    match q.id.as_str() {
        "claude_code" => "CLAUDE".into(),
        "antigravity" => "ANTIGRAVITY".into(),
        _ => q.name.to_uppercase(),
    }
}

fn minutes(t: &AgentTask, now: i64) -> i64 {
    ((t.finished_at.unwrap_or(now) - t.started_at).max(0)) / 60
}

fn dur_en(t: &AgentTask, now: i64) -> String {
    let m = minutes(t, now);
    if m < 1 {
        "<1 MIN".into()
    } else if m < 60 {
        format!("{m} MIN")
    } else {
        format!("{}H {:02}", m / 60, m % 60)
    }
}

fn hhmm(ts: i64) -> String {
    local(ts).format("%H:%M").to_string()
}

fn done_at(t: &AgentTask) -> i64 {
    t.finished_at.unwrap_or(t.updated_at)
}

fn status_en(h: &Hero) -> &'static str {
    match h.status {
        _ if h.active.len() > 1 => "IN PROGRESS",
        AgentStatus::Working => "IN PROGRESS",
        AgentStatus::Waiting => "AWAITING YOU",
        AgentStatus::Done => "COMPLETE",
        AgentStatus::Error => "INTERRUPTED",
        AgentStatus::Idle => "AT REST",
    }
}

fn status_cn(h: &Hero) -> &'static str {
    match h.status {
        _ if h.active.len() > 1 => "进行中",
        AgentStatus::Working => "进行中",
        AgentStatus::Waiting => "等你确认",
        AgentStatus::Done => "已完成",
        AgentStatus::Error => "已中断",
        AgentStatus::Idle => "静候",
    }
}

fn recipient(ctx: &RenderContext) -> Option<String> {
    let name = ctx.gift_card.title.trim().strip_prefix('致')?.trim().to_string();
    (!name.is_empty() && name.chars().count() <= 6).then_some(name)
}

fn date_en(ts: i64) -> String {
    let d = local(ts);
    format!("{:02}.{:02}.{}", d.day(), d.month(), d.year())
}

fn notes(ctx: &RenderContext) -> Option<String> {
    let mut parts = Vec::new();
    if ctx.demo_mode {
        parts.push("DEMO".to_string());
    }
    if let Some(b) = ctx.device.battery_percent.filter(|b| *b < 20) {
        parts.push(format!("BATTERY {b}%"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Black label with white tracked text — used to flag "new" / "your turn" like a price tag.
fn tag(s: &mut String, cx: f32, y: f32, size: f32, ls: f32, text: &str) {
    let w = tw(text, size, ls) + 16.0;
    kit::rect(s, cx - w / 2.0, y - size - 5.0, w, size + 10.0, 0.0, INK);
    tt(s, cx, y, size, 600, GROT, "#FFFFFF", ls, Al::C, text);
}

/// 1px hairline track with a 2.4px ink segment for the remaining share.
fn meter(s: &mut String, x: f32, y: f32, w: f32, p: u8, on_black: bool) {
    let (track, ink) = if on_black { ("#555555", "#FFFFFF") } else { (HAIR, INK) };
    kit::rect(s, x, y, w, 1.0, 0.0, track);
    kit::rect(s, x, y - 0.7, (w * p.min(100) as f32 / 100.0).max(1.0), 2.4, 0.0, ink);
}

// ===========================================================================
// 1. MAISON — centred fragrance-poster composition
// ===========================================================================

fn maison(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);

    // Masthead
    let house = recipient(ctx)
        .map(|n| format!("ATELIER  {n}"))
        .unwrap_or_else(|| "ATELIER".into());
    tt(&mut s, 200.0, 30.0, 9.0, 600, GROT, INK, 4.5, Al::C, &house);
    let corner = notes(ctx).unwrap_or_else(|| date_en(ctx.now_ts));
    tt(&mut s, 24.0, 30.0, 7.0, 400, GROT, MUTED, 1.8, Al::L, &corner);
    tt(&mut s, 376.0, 30.0, 7.0, 400, GROT, MUTED, 1.8, Al::R, &hhmm(ctx.now_ts));

    // Hero figure
    let (figure, is_word) = match (h.status, h.task) {
        _ if h.active.len() > 1 => (format!("{}", h.active.len()), false),
        (AgentStatus::Working, Some(t)) => {
            let m = minutes(t, ctx.now_ts);
            (if m < 60 { format!("{m}′") } else { format!("{}h{:02}", m / 60, m % 60) }, false)
        }
        (AgentStatus::Done, Some(t)) => (hhmm(done_at(t)), false),
        (AgentStatus::Waiting, _) => ("À vous".into(), true),
        (AgentStatus::Error, _) => ("Pause".into(), true),
        _ => (hhmm(ctx.now_ts), false),
    };
    if is_word {
        italic(&mut s, 200.0, 138.0, 66.0, DIDONE, INK, Al::C, &figure);
    } else {
        tt(&mut s, 200.0, 146.0, 92.0, 400, DIDONE, INK, -2.0, Al::C, &figure);
    }

    // Status line (tagged when it needs attention)
    let status = format!("{}  ·  {}", status_en(&h), status_cn(&h));
    if h.fresh || h.status == AgentStatus::Waiting {
        tag(&mut s, 200.0, 178.0, 8.0, 3.0, &status);
    } else {
        tt(&mut s, 200.0, 178.0, 8.0, 600, GROT, INK, 3.0, Al::C, &status);
    }
    if h.status == AgentStatus::Working {
        // a hairline with a travelling segment
        kit::rect(&mut s, 160.0, 188.0, 80.0, 1.0, 0.0, HAIR);
        let x = 160.0 + (ctx.anim_frame % 6) as f32 * 13.0;
        kit::rect(&mut s, x, 187.3, 15.0, 2.4, 0.0, INK);
    }

    // Work title + credit
    match (h.task, h.active.len() > 1) {
        (_, true) => {
            let names: Vec<String> = h.active.iter().map(|t| t.agent.to_uppercase()).collect();
            tt(&mut s, 200.0, 212.0, 12.0, 400, HEI, INK, 1.5, Al::C, &kit::fit(&h.active[0].title, 12.0, 320.0));
            tt(&mut s, 200.0, 229.0, 7.0, 400, GROT, MUTED, 2.2, Al::C, &names.join("  &  "));
        }
        (Some(t), false) if h.status != AgentStatus::Idle => {
            tt(&mut s, 200.0, 212.0, 12.5, 400, HEI, INK, 1.5, Al::C, &kit::fit(&t.title, 12.5 * 1.1, 320.0));
            let credit = format!("{}  —  {}  —  {}", t.agent.to_uppercase(), t.workspace.to_uppercase(), dur_en(t, ctx.now_ts));
            tt(&mut s, 200.0, 229.0, 7.0, 400, GROT, MUTED, 2.0, Al::C, &kit::fit(&credit, 7.0 * 1.55, 340.0));
        }
        _ => {
            tt(&mut s, 200.0, 212.0, 12.0, 400, HEI, SOFT, 3.0, Al::C, "下一件作品，静候开幕");
        }
    }

    // Allowances: centred row of "NAME  84"
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if !qs.is_empty() {
        let col = 352.0 / qs.len() as f32;
        for (i, q) in qs.iter().enumerate() {
            let cx = 24.0 + col * (i as f32 + 0.5);
            if i > 0 {
                kit::rect(&mut s, 24.0 + col * i as f32, 256.0, 0.8, 24.0, 0.0, HAIR);
            }
            tt(&mut s, cx, 262.0, 6.5, 600, GROT, MUTED, 2.2, Al::C, &short_name(q));
            tt(&mut s, cx, 284.0, 20.0, 400, DIDONE_T, INK, 0.0, Al::C, &pct(q).to_string());
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// 2. NOIR — black campaign block + white detail panel
// ===========================================================================

fn noir(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let top_h = 186.0;
    kit::rect(&mut s, 0.0, 0.0, 400.0, top_h, 0.0, "#0B0B0B");

    let house = recipient(ctx).map(|n| format!("ATELIER  {n}")).unwrap_or_else(|| "ATELIER".into());
    tt(&mut s, 22.0, 28.0, 7.5, 600, GROT, "#FFFFFF", 3.5, Al::L, &house);
    tt(&mut s, 378.0, 28.0, 7.5, 400, GROT, "#BDBDBD", 2.0, Al::R, &notes(ctx).unwrap_or_else(|| date_en(ctx.now_ts)));

    // Wordmark: the agent(s), or the time when nothing runs
    let (mark, display) = match h.task {
        _ if h.active.len() > 1 => (
            h.active.iter().map(|t| t.agent.to_uppercase()).collect::<Vec<_>>().join(" & "),
            false,
        ),
        Some(t) if h.status != AgentStatus::Idle => (t.agent.to_uppercase(), false),
        _ => (hhmm(ctx.now_ts), true),
    };
    if display {
        tt(&mut s, 200.0, 128.0, 84.0, 200, GROT_DISPLAY, "#FFFFFF", -2.0, Al::C, &mark);
    } else {
        let ls = 7.0;
        let size = (344.0 / mark.chars().map(|c| if c == ' ' { 0.3 } else { 0.7 } + ls / 50.0).sum::<f32>()).clamp(18.0, 50.0);
        let ls = size * 0.14;
        tt(&mut s, 200.0, 112.0, size, 600, GROT, "#FFFFFF", ls, Al::C, &mark);
    }
    let line = match h.status {
        _ if h.active.len() > 1 => "ARE WORKING",
        AgentStatus::Working => "IS WORKING",
        AgentStatus::Waiting => "IS WAITING FOR YOU",
        AgentStatus::Done => "HAS FINISHED",
        AgentStatus::Error => "HAS STOPPED",
        AgentStatus::Idle => "NOTHING ON THE TABLE",
    };
    tt(&mut s, 200.0, 150.0, 8.0, 400, GROT, "#D9D9D9", 4.0, Al::C, line);
    if h.fresh || h.status == AgentStatus::Waiting {
        kit::circle(&mut s, 200.0 - tw(line, 8.0, 4.0) / 2.0 - 10.0, 147.0, 2.6, "#FFFFFF");
    }
    if h.status == AgentStatus::Working {
        for i in 0..5 {
            let lit = i == ctx.anim_frame % 5;
            kit::rect(&mut s, 180.0 + i as f32 * 9.0, 164.0, 5.0, if lit { 2.4 } else { 1.0 }, 0.0, if lit { "#FFFFFF" } else { "#666666" });
        }
    }

    // Lower panel: work on the left, allowances on the right
    let y0 = top_h + 26.0;
    match h.task {
        Some(t) if h.status != AgentStatus::Idle => {
            tt(&mut s, 22.0, y0 - 2.0, 6.5, 600, GROT, MUTED, 2.2, Al::L, &format!("{}  ·  {}", status_en(&h), status_cn(&h)));
            for (i, l) in kit::wrap(&t.title, 14.0, 196.0, 2).iter().enumerate() {
                tt(&mut s, 22.0, y0 + 22.0 + i as f32 * 21.0, 14.0, 400, HEI, INK, 0.6, Al::L, l);
            }
            let when = if h.status == AgentStatus::Done { format!("{} · {}", hhmm(done_at(t)), dur_en(t, ctx.now_ts)) } else { dur_en(t, ctx.now_ts) };
            tt(&mut s, 22.0, 286.0, 6.5, 400, GROT, MUTED, 2.0, Al::L, &kit::fit(&format!("{}  —  {}", t.workspace.to_uppercase(), when), 6.5 * 1.55, 206.0));
        }
        _ => {
            tt(&mut s, 22.0, y0 - 2.0, 6.5, 600, GROT, MUTED, 2.2, Al::L, "AT REST  ·  静候");
            tt(&mut s, 22.0, y0 + 22.0, 14.0, 400, HEI, INK, 1.0, Al::L, "下一件作品，静候开幕");
        }
    }
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if !qs.is_empty() {
        kit::rect(&mut s, 238.0, top_h + 18.0, 0.8, 82.0, 0.0, HAIR);
        for (i, q) in qs.iter().enumerate() {
            let y = top_h + 34.0 + i as f32 * 28.0;
            tt(&mut s, 252.0, y, 6.5, 600, GROT, SOFT, 2.0, Al::L, &short_name(q));
            tt(&mut s, 378.0, y + 1.0, 15.0, 300, GROT, INK, 0.0, Al::R, &pct(q).to_string());
            meter(&mut s, 252.0, y + 8.0, 126.0, pct(q), false);
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// 3. COVER — fashion-magazine cover
// ===========================================================================

fn cover(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let now = local(ctx.now_ts);

    // Masthead
    tt(&mut s, 200.0, 66.0, 64.0, 400, DIDONE, INK, 4.0, Al::C, "ATELIER");
    kit::rect(&mut s, 20.0, 78.0, 360.0, 0.8, 0.0, INK);
    let today = now.date_naive();
    let issue = ctx
        .tasks
        .iter()
        .filter(|t| t.status == AgentStatus::Done && t.finished_at.is_some_and(|f| local(f).date_naive() == today))
        .count()
        + usize::from(!h.active.is_empty());
    tt(&mut s, 20.0, 91.0, 6.5, 600, GROT, INK, 2.2, Al::L, &format!("NO. {:02}", issue.max(1)));
    let edition = recipient(ctx).map(|n| format!("THE {n} ISSUE")).unwrap_or_else(|| "THE STUDIO ISSUE".into());
    tt(&mut s, 200.0, 91.0, 6.5, 600, GROT, INK, 2.2, Al::C, &edition);
    tt(
        &mut s,
        380.0,
        91.0,
        6.5,
        600,
        GROT,
        INK,
        2.2,
        Al::R,
        &format!("{} {}", now.format("%B").to_string().to_uppercase(), now.year()),
    );

    // Lead story (left)
    let kicker = match h.status {
        _ if h.active.len() > 1 => "Ensemble",
        AgentStatus::Working => "Work in Progress",
        AgentStatus::Waiting => "Your Move",
        AgentStatus::Done => "Just Finished",
        AgentStatus::Error => "A Pause",
        AgentStatus::Idle => "Quiet Days",
    };
    italic(&mut s, 20.0, 128.0, 25.0, DIDONE_T, INK, Al::L, kicker);
    let title = match h.task {
        _ if h.active.len() > 1 => format!("{} 位协作者同时在场", h.active.len()),
        Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
        _ => "留白，也是作品的一部分".into(),
    };
    let lines = kit::wrap(&title, 14.0, 190.0, 2);
    for (i, l) in lines.iter().enumerate() {
        tt(&mut s, 20.0, 152.0 + i as f32 * 20.0, 14.0, 400, HEI, INK, 0.6, Al::L, l);
    }
    let by = 152.0 + lines.len() as f32 * 20.0 + 4.0;
    let credit = match h.task {
        _ if h.active.len() > 1 => h.active.iter().map(|t| t.agent.to_uppercase()).collect::<Vec<_>>().join(" & "),
        Some(t) if h.status == AgentStatus::Done => format!("BY {} — {} — {}", t.agent.to_uppercase(), hhmm(done_at(t)), dur_en(t, ctx.now_ts)),
        Some(t) if h.status != AgentStatus::Idle => format!("BY {} — {}", t.agent.to_uppercase(), dur_en(t, ctx.now_ts)),
        _ => "START CODEX OR CLAUDE CODE".into(),
    };
    tt(&mut s, 20.0, by, 6.5, 600, GROT, SOFT, 2.0, Al::L, &kit::fit(&credit, 6.5 * 1.55, 210.0));

    // Sticker for attention states
    if h.fresh || h.status == AgentStatus::Waiting {
        let (cx, cy) = (206.0, 118.0);
        kit::circle(&mut s, cx, cy, 19.0, INK);
        let word = if h.fresh { "NEW" } else { "YOU" };
        tt(&mut s, cx, cy + 3.0, 8.5, 600, GROT, "#FFFFFF", 1.5, Al::C, word);
    }

    // Allowance cover lines (right)
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        tt(&mut s, 380.0, 160.0, 44.0, 400, DIDONE_T, INK, 0.0, Al::R, &hhmm(ctx.now_ts));
        tt(&mut s, 380.0, 178.0, 6.5, 600, GROT, SOFT, 2.0, Al::R, "LOCAL TIME");
    } else {
        let step = if qs.len() == 3 { 46.0 } else { 58.0 };
        for (i, q) in qs.iter().enumerate() {
            let y = 140.0 + i as f32 * step;
            let p = pct(q).to_string();
            tt(&mut s, 368.0, y, 36.0, 400, DIDONE_T, INK, -1.0, Al::R, &p);
            tt(&mut s, 380.0, y - 20.0, 11.0, 300, GROT, SOFT, 0.0, Al::R, "%");
            tt(&mut s, 380.0, y + 13.0, 6.0, 600, GROT, SOFT, 1.8, Al::R, &format!("{} LEFT", short_name(q)));
        }
    }

    // Footer
    kit::rect(&mut s, 20.0, 268.0, 360.0, 0.6, 0.0, HAIR);
    tt(&mut s, 20.0, 284.0, 6.5, 400, GROT, MUTED, 2.4, Al::L, "PARIS — MILANO — YOUR DESK");
    tt(&mut s, 380.0, 284.0, 6.5, 400, GROT, MUTED, 2.4, Al::R, &notes(ctx).unwrap_or_else(|| hhmm(ctx.now_ts)));
    s.push_str("</svg>");
    s
}

// ===========================================================================
// 4. STUDIO — product-page minimalism
// ===========================================================================

fn studio(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let now = local(ctx.now_ts);

    let brand = recipient(ctx).map(|n| format!("Studio {n}")).unwrap_or_else(|| "Studio".into());
    kit::text(&mut s, 24.0, 32.0, TextStyle::new(GROT, 11.0, 600, INK), &brand);
    let right = notes(ctx).unwrap_or_else(|| now.format("%a %-d %b  %H:%M").to_string());
    kit::text(&mut s, 376.0, 32.0, TextStyle::new(GROT, 10.0, 400, MUTED).end(), &right);

    // Status capsule
    let (cap, filled) = match h.status {
        _ if h.active.len() > 1 => ("Live", false),
        AgentStatus::Working => ("Live", false),
        AgentStatus::Waiting => ("Your turn", true),
        AgentStatus::Done if h.fresh => ("New", true),
        AgentStatus::Done => ("Done", false),
        AgentStatus::Error => ("Paused", false),
        AgentStatus::Idle => ("Idle", false),
    };
    let cw = tw(cap, 9.0, 0.0) + 22.0;
    if filled {
        kit::rect(&mut s, 24.0, 52.0, cw, 17.0, 8.5, INK);
        kit::text(&mut s, 24.0 + cw / 2.0 + 3.0, 64.0, TextStyle::new(GROT, 9.0, 600, "#FFFFFF").middle(), cap);
        kit::circle(&mut s, 32.0, 60.5, 2.2, "#FFFFFF");
    } else {
        kit::rect_stroke(&mut s, 24.5, 52.5, cw - 1.0, 16.0, 8.0, "#BDBDBD", 1.0);
        kit::text(&mut s, 24.0 + cw / 2.0 + 3.0, 64.0, TextStyle::new(GROT, 9.0, 600, INK).middle(), cap);
        let blink = h.status == AgentStatus::Working && ctx.anim_frame % 2 == 1;
        if blink {
            kit::ring(&mut s, 32.0, 60.5, 2.0, INK, 1.0);
        } else {
            kit::circle(&mut s, 32.0, 60.5, 2.2, INK);
        }
    }

    // Two-tone headline: bold statement (ink) + the work (grey)
    let statement = match (h.status, h.task) {
        _ if h.active.len() > 1 => format!("{} agents are working.", h.active.len()),
        (AgentStatus::Working, Some(t)) => format!("{} is working.", t.agent),
        (AgentStatus::Waiting, Some(t)) => format!("{} needs you.", t.agent),
        (AgentStatus::Done, Some(t)) => format!("{} is done.", t.agent),
        (AgentStatus::Error, Some(t)) => format!("{} stopped.", t.agent),
        _ => "All quiet.".into(),
    };
    kit::text(&mut s, 24.0, 100.0, TextStyle::new(GROT, 21.0, 600, INK).spacing(-0.4), &kit::fit(&statement, 21.0, 352.0));
    let work = match (h.status, h.task) {
        _ if h.active.len() > 1 => h.active.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(" / "),
        (AgentStatus::Done, Some(t)) => format!("{}，{} 完成。", t.title, hhmm(done_at(t))),
        (_, Some(t)) if h.status != AgentStatus::Idle => format!("{}，已 {} 分钟。", t.title, minutes(t, ctx.now_ts)),
        _ => "启动 Codex 或 Claude Code，这里就会亮起来。".into(),
    };
    for (i, l) in kit::wrap(&work, 17.0, 352.0, 2).iter().enumerate() {
        kit::text(&mut s, 24.0, 126.0 + i as f32 * 24.0, TextStyle::new(HEI, 17.0, 400, "#8C8C8C"), l);
    }

    // Giant thin numerals
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        kit::text(&mut s, 20.0, 262.0, TextStyle::new(GROT_DISPLAY, 70.0, 200, INK).spacing(-2.0), &hhmm(ctx.now_ts));
        kit::text(&mut s, 24.0, 284.0, TextStyle::new(GROT, 9.5, 400, MUTED), &now.format("%A, %-d %B").to_string());
    } else {
        let col = 352.0 / qs.len() as f32;
        let big = if qs.len() == 3 { 46.0 } else { 54.0 };
        for (i, q) in qs.iter().enumerate() {
            let x = 24.0 + i as f32 * col;
            let p = pct(q).to_string();
            kit::text(&mut s, x - 2.0, 250.0, TextStyle::new(GROT_DISPLAY, big, 200, INK).spacing(-1.5), &p);
            let pw = tw(&p, big, -1.5) * 0.92;
            kit::text(&mut s, x + pw, 232.0, TextStyle::new(GROT, 12.0, 300, INK), "%");
            kit::text(&mut s, x, 270.0, TextStyle::new(GROT, 9.5, 600, INK), &q.name);
            let reset = q
                .primary
                .as_ref()
                .and_then(|w| w.resets_at)
                .map(|r| {
                    let d = (r - ctx.now_ts).max(0);
                    if d >= 86400 { format!("Refills in {}d", d / 86400) } else if d >= 3600 { format!("Refills in {}h {}m", d / 3600, d % 3600 / 60) } else { format!("Refills in {}m", (d / 60).max(1)) }
                })
                .unwrap_or_else(|| "Available".into());
            kit::text(&mut s, x, 284.0, TextStyle::new(GROT, 8.5, 400, MUTED), &kit::fit(&reset, 8.5, col - 8.0));
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Shared pages
// ===========================================================================

fn numeral_font(ctx: &RenderContext) -> (&'static str, u16) {
    if matches!(ctx.theme, EInkTheme::Studio | EInkTheme::Rhythm | EInkTheme::Grid) {
        (GROT_DISPLAY, 200)
    } else {
        (DIDONE_T, 400)
    }
}

fn page_head(s: &mut String, ctx: &RenderContext, en: &str, cn: &str, idx: &str) {
    tt(s, 24.0, 34.0, 9.0, 600, GROT, INK, 4.5, Al::L, en);
    tt(s, 24.0 + tw(en, 9.0, 4.5) + 6.0, 34.0, 10.0, 400, HEI, SOFT, 2.0, Al::L, cn);
    tt(s, 376.0, 34.0, 7.0, 400, GROT, MUTED, 1.8, Al::R, &notes(ctx).unwrap_or_else(|| format!("{}  ·  {}", date_en(ctx.now_ts), hhmm(ctx.now_ts))));
    kit::rect(s, 24.0, 44.0, 352.0, 0.8, 0.0, INK);
    tt(s, 200.0, 290.0, 6.5, 400, GROT, MUTED, 2.4, Al::C, idx);
}

pub(super) fn journal(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    page_head(&mut s, ctx, "JOURNAL", "记事", "02 / 03");
    let (nf, nw) = numeral_font(ctx);
    if ctx.tasks.is_empty() {
        italic(&mut s, 200.0, 156.0, 24.0, DIDONE_T, INK, Al::C, "Nothing yet.");
        tt(&mut s, 200.0, 180.0, 10.0, 400, HEI, MUTED, 2.0, Al::C, "Agent 开始工作后，这里会逐条记下");
        s.push_str("</svg>");
        return s;
    }
    for (i, t) in ctx.tasks.iter().take(5).enumerate() {
        let y = 74.0 + i as f32 * 42.0;
        let ts = if t.status.is_terminal() { done_at(t) } else { t.started_at };
        kit::text(&mut s, 24.0, y + 6.0, TextStyle::new(nf, 22.0, nw, INK).spacing(-0.5), &hhmm(ts));
        let attention = matches!(t.status, AgentStatus::Working | AgentStatus::Waiting) || (t.status == AgentStatus::Done && !t.acknowledged);
        let st = match t.status {
            AgentStatus::Working => "IN PROGRESS",
            AgentStatus::Waiting => "AWAITING YOU",
            AgentStatus::Done => "COMPLETE",
            AgentStatus::Error => "INTERRUPTED",
            AgentStatus::Idle => "AT REST",
        };
        if attention {
            kit::circle(&mut s, 98.0, y - 4.0, 2.6, INK);
        }
        tt(&mut s, 108.0, y - 1.0, 13.0, 400, HEI, INK, 0.5, Al::L, &kit::fit(&t.title, 13.0, 268.0));
        tt(
            &mut s,
            108.0,
            y + 14.0,
            6.0,
            600,
            GROT,
            MUTED,
            1.8,
            Al::L,
            &kit::fit(&format!("{}  —  {}  —  {}", t.agent.to_uppercase(), st, dur_en(t, ctx.now_ts)), 6.0 * 1.5, 268.0),
        );
        if i + 1 < ctx.tasks.len().min(5) {
            kit::rect(&mut s, 24.0, y + 24.0, 352.0, 0.6, 0.0, "#E0E0E0");
        }
    }
    s.push_str("</svg>");
    s
}

pub(super) fn allowance(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    page_head(&mut s, ctx, "ALLOWANCE", "余量", "03 / 03");
    let (nf, nw) = numeral_font(ctx);
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        italic(&mut s, 200.0, 156.0, 24.0, DIDONE_T, INK, Al::C, "Nothing to show.");
        tt(&mut s, 200.0, 180.0, 10.0, 400, HEI, MUTED, 2.0, Al::C, "未登录的平台会自动隐藏");
        s.push_str("</svg>");
        return s;
    }
    let block = 222.0 / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let y = 56.0 + i as f32 * block;
        let compact = qs.len() == 3;
        let big = if compact { 40.0 } else { 52.0 };
        let p = pct(q).to_string();
        kit::text(&mut s, 24.0, y + big * 0.86, TextStyle::new(nf, big, nw, INK).spacing(-1.5), &p);
        let pw = tw(&p, big, -1.5) * if nf == DIDONE_T { 0.98 } else { 0.92 };
        tt(&mut s, 28.0 + pw, y + big * 0.42, 11.0, 300, GROT, SOFT, 0.0, Al::L, "%");
        let tx = 150.0;
        tt(&mut s, tx, y + 18.0, 7.5, 600, GROT, INK, 2.6, Al::L, &short_name(q));
        if let Some(plan) = &q.plan {
            tt(&mut s, 376.0, y + 18.0, 6.5, 400, GROT, MUTED, 2.0, Al::R, &plan.to_uppercase());
        }
        meter(&mut s, tx, y + 28.0, 226.0, pct(q), false);
        let win = q.primary.as_ref().map(|w| w.label.to_uppercase()).unwrap_or_default();
        let reset = q
            .primary
            .as_ref()
            .and_then(|w| w.resets_at)
            .map(|r| {
                let d = (r - ctx.now_ts).max(0);
                if d >= 86400 { format!("REFILLS IN {}D", d / 86400) } else { format!("REFILLS IN {}H {:02}M", d / 3600, d % 3600 / 60) }
            })
            .unwrap_or_else(|| "AVAILABLE".into());
        let mut cap = format!("{win} WINDOW  —  {reset}");
        if let Some(sec) = &q.secondary {
            cap.push_str(&format!("  —  {} {}%", sec.label.to_uppercase(), sec.remaining_rounded()));
        }
        tt(&mut s, tx, y + 44.0, 6.0, 400, GROT, MUTED, 1.6, Al::L, &kit::fit(&cap, 6.0 * 1.5, 226.0));
        if i + 1 < qs.len() {
            kit::rect(&mut s, 24.0, y + block - 8.0, 352.0, 0.6, 0.0, "#E0E0E0");
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Gift cards in the same language
// ===========================================================================

/// "Maison" card: centred like a perfume box / invitation.
pub fn gift_maison(name: &str, message: &str, signature: &str, now_ts: i64) -> String {
    let mut s = String::with_capacity(8_000);
    kit::svg_open(&mut s, "#FFFFFF");
    kit::rect_stroke(&mut s, 14.0, 14.0, 372.0, 272.0, 0.0, INK, 0.8);
    kit::rect_stroke(&mut s, 19.0, 19.0, 362.0, 262.0, 0.0, HAIR, 0.6);
    tt(&mut s, 200.0, 48.0, 7.5, 600, GROT, INK, 5.0, Al::C, "MAISON  —  N°1");
    italic(&mut s, 200.0, 92.0, 22.0, DIDONE_T, SOFT, Al::C, "pour");
    let spaced: String = name.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    tt(&mut s, 200.0, 142.0, 40.0, 400, HEI, INK, 6.0, Al::C, &kit::fit(&spaced, 40.0, 330.0));
    kit::rect(&mut s, 186.0, 162.0, 28.0, 0.8, 0.0, INK);
    for (i, l) in kit::wrap(message, 11.5, 290.0, 3).iter().enumerate() {
        tt(&mut s, 200.0, 186.0 + i as f32 * 17.0, 10.5, 400, HEI, SOFT, 1.2, Al::C, l);
    }
    tt(&mut s, 200.0, 256.0, 7.5, 600, GROT, INK, 4.5, Al::C, &signature.to_uppercase());
    let d = local(now_ts);
    let roman = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"][d.month0() as usize];
    tt(&mut s, 200.0, 271.0, 9.0, 400, DIDONE_T, MUTED, 2.0, Al::C, &format!("{} · {} · {}", d.day(), roman, d.year()));
    s.push_str("</svg>");
    s
}

/// "Noir" card: black campaign page; optional photo bleeds off the right edge.
pub fn gift_noir(name: &str, message: &str, signature: &str, photo: Option<&str>, now_ts: i64) -> String {
    let mut s = String::with_capacity(8_000);
    kit::svg_open(&mut s, "#0B0B0B");
    let text_w = if let Some(uri) = photo {
        let _ = write!(
            s,
            r##"<defs><clipPath id="noir-photo"><rect x="210" y="0" width="190" height="300"/></clipPath></defs><image x="210" y="0" width="190" height="300" preserveAspectRatio="xMidYMid slice" clip-path="url(#noir-photo)" href="{u}" xlink:href="{u}"/>"##,
            u = esc(uri)
        );
        170.0
    } else {
        italic(&mut s, 380.0, 262.0, 120.0, DIDONE, "#242424", Al::R, "N°1");
        340.0
    };
    tt(&mut s, 26.0, 40.0, 7.5, 600, GROT, "#FFFFFF", 4.5, Al::L, "FOR");
    let spaced: String = name.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    tt(&mut s, 24.0, 98.0, 42.0, 400, HEI, "#FFFFFF", 4.0, Al::L, &kit::fit(&spaced, 42.0, text_w + 10.0));
    kit::rect(&mut s, 26.0, 118.0, 26.0, 1.2, 0.0, "#FFFFFF");
    // 1px tracking per glyph: wrap against a narrower measure so lines never touch the photo.
    for (i, l) in kit::wrap(message, 11.5, text_w, 5).iter().enumerate() {
        tt(&mut s, 26.0, 146.0 + i as f32 * 18.0, 10.5, 400, HEI, "#D0D0D0", 1.0, Al::L, l);
    }
    tt(&mut s, 26.0, 272.0, 7.5, 600, GROT, "#FFFFFF", 4.0, Al::L, &signature.to_uppercase());
    tt(&mut s, 26.0, 285.0, 6.5, 400, GROT, "#9A9A9A", 2.4, Al::L, &date_en(now_ts));
    s.push_str("</svg>");
    s
}
