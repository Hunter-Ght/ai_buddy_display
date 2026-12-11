//! 焦点卡 (Focus Card). The speaker draws and animates this layout itself (see the APK's
//! `FocusPage`); this module provides
//!
//! * the job list the speaker needs ([`jobs_value`]), in the same priority as the job boards;
//! * the scene rule ([`scene_of`]) — waiting > failed > low quota > just done > running > idle;
//! * a static SVG of the current moment, used for theme thumbnails and as the fallback picture
//!   for older speaker apps.

use std::fmt::Write as _;

use super::ink::{board, hhmm, weekday, Job, Lane};
use super::kit::{self, TextStyle};
use super::mascot;
use crate::models::{AgentStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

const CJK: &str = "Noto Sans CJK SC";
const NUM: &str = "Inter, Noto Sans CJK SC";

/// Quota at or below this percentage takes over the card.
pub const LOW_QUOTA: f32 = 10.0;

pub fn is_focus(theme: EInkTheme) -> bool {
    theme == EInkTheme::FocusCard
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FocusScene {
    Wait,
    Fail,
    Quota,
    Done,
    Run,
    Idle,
}

struct Skin {
    bg: &'static str,
    surface: &'static str,
    ink: &'static str,
    muted: &'static str,
    line: &'static str,
    track: &'static str,
    run: &'static str,
    err: &'static str,
    done: &'static str,
    warn: &'static str,
}

const LIGHT: Skin = Skin {
    bg: "#F2F4F8",
    surface: "#FFFFFF",
    ink: "#18202C",
    muted: "#8A95A6",
    line: "#D5DBE5",
    track: "#EEF1F6",
    run: "#3A9BF0",
    err: "#F0475A",
    done: "#22C07E",
    warn: "#FF9F3A",
};

const DARK: Skin = Skin {
    bg: "#0C0F16",
    surface: "#161B26",
    ink: "#DCE3EE",
    muted: "#7D889A",
    line: "#263042",
    track: "#232B3A",
    run: "#4FB0FF",
    err: "#FF5D6C",
    done: "#34D399",
    warn: "#FFB057",
};

/// Colours for the speaker's own pages (today / quota / companion) under this layout.
pub fn palette_value(theme: EInkTheme, dark: bool) -> Option<serde_json::Value> {
    if !is_focus(theme) {
        return None;
    }
    let k = if dark { &DARK } else { &LIGHT };
    let (accent, _) = mascot::buddy_accent();
    Some(serde_json::json!({
        "bg": k.bg, "surface": k.surface, "halo": k.track, "ink": k.ink, "muted": k.muted,
        "line": k.line, "accent": accent, "ok": k.done, "alert": k.warn, "error": k.err, "track": k.track,
    }))
}

fn lane_key(l: Lane) -> &'static str {
    match l {
        Lane::NeedsYou => "wait",
        Lane::Failed => "fail",
        Lane::Fresh => "fresh",
        Lane::Running => "run",
        Lane::Seen => "seen",
    }
}

/// Up to eight jobs for the focus card and its side list, most urgent first.
pub fn jobs_value(ctx: &RenderContext) -> serde_json::Value {
    let b = board(ctx);
    serde_json::Value::Array(
        b.jobs
            .iter()
            .take(8)
            .map(|j| {
                let ws = j.t.workspace.trim();
                serde_json::json!({
                    "id": j.t.id,
                    "agent": j.t.agent,
                    "ws": if ws == "-" { "" } else { ws },
                    "title": j.title(),
                    "detail": j.detail(),
                    // The three lines (v2.5): latest sentence, current action, own checklist.
                    "say": j.t.headline.trim(),
                    "act": j.t.action.trim(),
                    "steps": j.t.steps.as_ref().map(|s| serde_json::json!({
                        "done": s.done,
                        "total": s.total,
                        "cur": s.current,
                    })),
                    "state": mascot::status_key(j.t.status),
                    // How the turn ended (see `finish`): "done", "reply", "paused", "turn", "bg",
                    // or "" (still running, or from before this existed).
                    "fin": j.t.outcome,
                    "lane": lane_key(j.lane),
                    "start": j.t.started_at,
                    "upd": j.t.updated_at,
                    "end": j.t.finished_at,
                    // What the finished turn changed in its project (files, +lines, −lines).
                    "chg": crate::changes::stats_for(&j.t.id, j.t.finished_at)
                        .filter(|_| j.t.status == crate::models::AgentStatus::Done)
                        .map(|c| serde_json::json!([c.files, c.added, c.removed])),
                })
            })
            .collect(),
    )
}

fn low_quota(quotas: &[ProviderQuota]) -> Option<(&ProviderQuota, &crate::models::QuotaWindow)> {
    quotas
        .iter()
        .flat_map(|q| [q.primary.as_ref(), q.secondary.as_ref()].into_iter().flatten().map(move |w| (q, w)))
        .filter(|(_, w)| w.remaining_percent <= LOW_QUOTA)
        .min_by(|a, b| a.1.remaining_percent.total_cmp(&b.1.remaining_percent))
}

/// Which scene the card shows. The speaker applies the same rule with its own clock (and lets
/// you dismiss "just done" and "low quota").
pub(super) fn scene_of(jobs: &[Job], quotas: &[ProviderQuota]) -> FocusScene {
    let has = |l: Lane| jobs.iter().any(|j| j.lane == l);
    if has(Lane::NeedsYou) {
        FocusScene::Wait
    } else if has(Lane::Failed) {
        FocusScene::Fail
    } else if low_quota(quotas).is_some() {
        FocusScene::Quota
    } else if has(Lane::Fresh) {
        FocusScene::Done
    } else if has(Lane::Running) {
        FocusScene::Run
    } else {
        FocusScene::Idle
    }
}

fn dur(secs: i64) -> String {
    let m = (secs.max(0) + 30) / 60;
    if m < 1 {
        "不到 1 分钟".into()
    } else if m < 60 {
        format!("{m} 分钟")
    } else if m % 60 == 0 {
        format!("{} 小时", m / 60)
    } else {
        format!("{} 小时 {} 分", m / 60, m % 60)
    }
}

fn who_upper(j: &Job) -> String {
    j.who().to_uppercase()
}

// ---------------------------------------------------------------------------
// Static picture
// ---------------------------------------------------------------------------

pub fn render(ctx: &RenderContext) -> Option<String> {
    if !is_focus(ctx.theme) {
        return None;
    }
    match ctx.page {
        // The speaker draws its own journal / allowance pages; the Mac fallback borrows one.
        PageKind::Timeline => Some(super::apple::journal(ctx)),
        PageKind::QuotaDetail => Some(super::apple::allowance(ctx)),
        _ => Some(overview(ctx)),
    }
}

struct Card {
    c1: String,
    c2: String,
    fg: &'static str,
    chip: &'static str,
    btn: String,
    tag: String,
    title: String,
    huge: bool,
    /// Small unit after a huge number ("分钟").
    unit: Option<&'static str>,
    body: String,
    button: Option<&'static str>,
    progress: Option<f32>,
    pose: AgentStatus,
    /// Job scenes (same as the speaker): latest sentence, status line, checklist, source title.
    job: Option<JobLines>,
}

struct JobLines {
    head: String,
    status: String,
    steps: Option<(String, f32)>,
    source: String,
}

/// Job layout text: what it said first, a status line, its own checklist, the session title.
fn job_lines(j: &Job, status: String) -> JobLines {
    let head = {
        let say = j.t.headline.trim();
        if !say.is_empty() {
            say.to_string()
        } else if !j.detail().is_empty() {
            j.detail().to_string()
        } else {
            j.title().to_string()
        }
    };
    let title = j.title().trim().to_string();
    let steps = j.t.steps.as_ref().filter(|s| s.total >= 2).map(|s| {
        let done = s.done.min(s.total);
        let cur = s.current.trim();
        let line = if done >= s.total || cur.is_empty() {
            format!("清单 {done}/{}{}", s.total, if done >= s.total { " 全部完成" } else { "" })
        } else {
            format!("第 {}/{} 步 · {cur}", (done + 1).min(s.total), s.total)
        };
        (line, done as f32 / s.total as f32)
    });
    JobLines { source: if title == head { String::new() } else { title }, head, status, steps }
}

fn card_for(scene: FocusScene, jobs: &[Job], quotas: &[ProviderQuota], now: i64, k: &Skin) -> Card {
    let (accent, deep) = mascot::buddy_accent();
    let first = |l: Lane| jobs.iter().find(|j| j.lane == l);
    let base = |c1: &str, c2: &str| Card {
        c1: c1.into(),
        c2: c2.into(),
        fg: "#FFFFFF",
        chip: "#FFFFFF",
        btn: c2.into(),
        tag: String::new(),
        title: String::new(),
        huge: false,
        unit: None,
        body: String::new(),
        button: None,
        progress: None,
        pose: AgentStatus::Idle,
        job: None,
    };
    match scene {
        FocusScene::Wait => {
            let j = first(Lane::NeedsYou).expect("wait scene has a waiting job");
            let n = jobs.iter().filter(|j| j.lane == Lane::NeedsYou).count();
            let mut c = base(accent, deep);
            // A reply that hands the work back reads "轮到你了", not "在等你批准".
            let what = if j.t.outcome == "turn" { "轮到你了" } else { "在等你" };
            c.tag = if n > 1 { format!("{} {what} · 1/{n}", who_upper(j)) } else { format!("{} {what}", who_upper(j)) };
            c.job = Some(job_lines(j, format!("已等 {}", dur(now - j.t.updated_at))));
            c.pose = AgentStatus::Waiting;
            c
        }
        FocusScene::Fail => {
            let j = first(Lane::Failed).expect("fail scene has a failed job");
            let mut c = base("#FF7B88", "#E8435A");
            c.tag = format!("{} · 出错了", who_upper(j));
            let mut lines = job_lines(j, format!("{} 出错", hhmm(j.t.finished_at.unwrap_or(j.t.updated_at))));
            lines.steps = None;
            c.job = Some(lines);
            c.button = Some("知道了");
            c.pose = AgentStatus::Error;
            c
        }
        FocusScene::Quota => {
            let (q, w) = low_quota(quotas).expect("quota scene has a low quota");
            let mut c = base("#2B3550", "#1B2133");
            c.chip = "#FFFFFF";
            c.btn = "#FF5D6C".into();
            c.tag = "额度告急".into();
            c.title = format!("{} {}\n只剩 {:.0}%", q.name, w.label, w.remaining_percent);
            c.body = match w.resets_at {
                Some(r) if r > now => format!("{} 后恢复。", dur(r - now)),
                _ => "等它恢复前，先省着点用。".into(),
            };
            c.button = Some("知道了");
            c.pose = AgentStatus::Error;
            c
        }
        FocusScene::Done => {
            let j = first(Lane::Fresh).expect("done scene has a fresh job");
            let mut c = base("#4FE3A4", "#1FB877");
            c.tag = format!("{} · 刚完成", who_upper(j));
            let end = j.t.finished_at.unwrap_or(j.t.updated_at);
            c.job = Some(job_lines(j, format!("用了 {}", dur(end - j.t.started_at))));
            c.button = Some("收下");
            c.pose = AgentStatus::Done;
            c
        }
        FocusScene::Run => {
            let j = first(Lane::Running).expect("run scene has a running job");
            let mut c = base("#6CC2FF", "#3A8BF0");
            let secs = (now - j.t.started_at).max(0);
            c.tag = format!("{} · {}", who_upper(j), dur(secs));
            let act = j.t.action.trim();
            c.job = Some(job_lines(j, format!("▶ {}", if act.is_empty() { "思考中…" } else { act })));
            c.pose = AgentStatus::Working;
            c
        }
        FocusScene::Idle => {
            let mut c = base("#FFFFFF", "#F7F9FC");
            c.fg = k.ink;
            c.chip = k.ink;
            c.tag = "一切安静".into();
            c.title = hhmm(now);
            c.huge = true;
            let done = board_done_today(jobs);
            c.body = format!("{} · 今天完成了 {done} 件事", weekday(now));
            c
        }
    }
}

/// Run time as one big number: minutes under an hour, then H:MM hours.
pub fn elapsed_big(secs: i64) -> (String, &'static str) {
    let m = secs.max(0) / 60;
    if m < 60 {
        (m.max(1).to_string(), "分钟")
    } else {
        (format!("{}:{:02}", m / 60, m % 60), "小时")
    }
}

/// Compact durations for narrow labels: 45m, 1h30m, 3d.
fn short(secs: i64) -> String {
    let m = secs.max(0) / 60;
    if m < 60 {
        format!("{}m", m.max(1))
    } else if m < 48 * 60 {
        if m % 60 == 0 { format!("{}h", m / 60) } else { format!("{}h{}m", m / 60, m % 60) }
    } else {
        format!("{}d", m / 1440)
    }
}

fn board_done_today(jobs: &[Job]) -> usize {
    jobs.iter().filter(|j| j.t.status == AgentStatus::Done && crate::finish::is_real_done(&j.t.outcome)).count()
}

fn overview(ctx: &RenderContext) -> String {
    let k = &LIGHT;
    let now = ctx.now_ts;
    let b = board(ctx);
    let scene = scene_of(&b.jobs, &ctx.active_quotas);
    let card = card_for(scene, &b.jobs, &ctx.active_quotas, now, k);

    let mut s = String::with_capacity(16 * 1024);
    s.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="800" height="480" viewBox="0 0 800 480">"##);
    let _ = write!(
        s,
        r##"<defs><linearGradient id="fc" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient><clipPath id="cc"><rect x="18" y="18" width="470" height="330" rx="22"/></clipPath><filter id="sh" x="-10%" y="-10%" width="120%" height="130%"><feDropShadow dx="0" dy="3" stdDeviation="5" flood-color="#28466E" flood-opacity="0.08"/></filter></defs>"##,
        card.c1, card.c2
    );
    kit::rect(&mut s, 0.0, 0.0, 800.0, 480.0, 0.0, k.bg);

    // Focus card with the buddy living on it.
    let _ = write!(s, r##"<rect x="18" y="18" width="470" height="330" rx="22" fill="url(#fc)"/>"##);
    if scene == FocusScene::Idle {
        kit::rect_stroke(&mut s, 18.0, 18.0, 470.0, 330.0, 22.0, k.line, 1.0);
    }
    let _ = write!(
        s,
        r##"<g clip-path="url(#cc)"><image x="264" y="104" width="230" height="280" preserveAspectRatio="xMidYMax meet" xlink:href="{}"/></g>"##,
        mascot::buddy_sticker(if scene == FocusScene::Idle { AgentStatus::Waiting } else { card.pose })
    );
    let tag = kit::fit(&card.tag, 13.0, 250.0);
    let tw = kit::width(&tag, 13.0) + 22.0;
    let _ = write!(s, r##"<rect x="42" y="38" width="{tw:.1}" height="26" rx="13" fill="{}" fill-opacity="0.2"/>"##, card.chip);
    kit::text(&mut s, 53.0, 56.0, TextStyle::new(CJK, 13.0, 700, card.fg).spacing(1.0), &tag);
    if let Some(jl) = &card.job {
        let has_button = card.button.is_some();
        let max_lines = if jl.steps.is_some() || has_button { 3 } else { 4 };
        let limit = if has_button { 348.0 - 76.0 } else { 348.0 - 18.0 };
        let mut y = 102.0;
        for l in kit::wrap(&jl.head, 22.0, 220.0, max_lines) {
            kit::text(&mut s, 42.0, y, TextStyle::new(CJK, 22.0, 700, card.fg), &l);
            y += 30.0;
        }
        if !jl.status.is_empty() {
            y += 2.0;
            let _ = write!(s, r##"<g opacity="0.92">"##);
            kit::text(&mut s, 42.0, y, TextStyle::new(CJK, 14.0, 500, card.fg), &kit::fit(&jl.status, 14.0, 220.0));
            s.push_str("</g>");
            y += 26.0;
        }
        if let Some((line, frac)) = &jl.steps {
            if y + 16.0 < limit {
                let _ = write!(s, r##"<g opacity="0.86">"##);
                kit::text(&mut s, 42.0, y, TextStyle::new(CJK, 13.0, 500, card.fg), &kit::fit(line, 13.0, 220.0));
                s.push_str("</g>");
                y += 9.0;
                let _ = write!(s, r##"<rect x="42" y="{y:.1}" width="220" height="6" rx="3" fill="#FFFFFF" fill-opacity="0.32"/>"##);
                if *frac > 0.0 {
                    kit::rect(&mut s, 42.0, y, (220.0 * frac).max(6.0), 6.0, 3.0, "#FFFFFF");
                }
                y += 28.0;
            }
        }
        if !jl.source.is_empty() && y < limit {
            let _ = write!(s, r##"<g opacity="0.7">"##);
            kit::text(&mut s, 42.0, y, TextStyle::new(CJK, 12.0, 400, card.fg), &kit::fit(&jl.source, 12.0, 220.0));
            s.push_str("</g>");
        }
    } else if card.huge {
        kit::text(&mut s, 40.0, 150.0, TextStyle::new(NUM, 64.0, 700, card.fg), &card.title);
        if let Some(u) = card.unit {
            let x = 44.0 + kit::width_r(&card.title, 64.0, 0.6);
            kit::text(&mut s, x, 148.0, TextStyle::new(CJK, 20.0, 700, card.fg), u);
        }
    } else {
        let mut y = 112.0;
        for l in card.title.split('\n').flat_map(|p| kit::wrap(p, 30.0, 250.0, 2)).take(2) {
            kit::text(&mut s, 42.0, y, TextStyle::new(CJK, 30.0, 800, card.fg), &l);
            y += 38.0;
        }
    }
    let mut y = if card.huge { 190.0 } else { 204.0 };
    for l in card.body.split('\n').flat_map(|p| kit::wrap(p, 15.0, 230.0, 2)).take(3) {
        let _ = write!(s, r##"<g opacity="0.88">"##);
        kit::text(&mut s, 42.0, y, TextStyle::new(CJK, 15.0, 400, card.fg), &l);
        s.push_str("</g>");
        y += 23.0;
    }
    if let Some(p) = card.progress {
        let _ = write!(s, r##"<rect x="42" y="314" width="240" height="10" rx="5" fill="#FFFFFF" fill-opacity="0.35"/>"##);
        kit::rect(&mut s, 42.0, 314.0, 240.0 * p, 10.0, 5.0, "#FFFFFF");
    } else if let Some(label) = card.button {
        let bw = kit::width(label, 17.0) + 44.0;
        kit::rect(&mut s, 42.0, 300.0, bw, 42.0, 21.0, "#FFFFFF");
        kit::text(&mut s, 42.0 + bw / 2.0, 327.0, TextStyle::new(CJK, 17.0, 800, &card.btn).middle(), label);
    }

    // Side list: everything except the job on the card.
    let focus_id = focus_job(scene, &b.jobs).map(|j| j.t.id.as_str());
    let rest: Vec<&Job> = b.jobs.iter().filter(|j| Some(j.t.id.as_str()) != focus_id).take(3).collect();
    let (sx, sw, sh) = (504.0, 278.0, (330.0 - 16.0) / 3.0);
    for i in 0..3 {
        let y = 18.0 + i as f32 * (sh + 8.0);
        match rest.get(i) {
            Some(j) => {
                let _ = write!(s, r##"<rect x="{sx}" y="{y:.1}" width="{sw}" height="{sh:.1}" rx="16" fill="{}" filter="url(#sh)"/>"##, k.surface);
                let (col, label) = side_label(j, k, now);
                kit::text(&mut s, sx + 14.0, y + 32.0, TextStyle::new(CJK, 12.0, 600, k.muted).spacing(0.5), &kit::fit(&who_upper(j), 12.0, 170.0));
                kit::text(&mut s, sx + sw - 14.0, y + 32.0, TextStyle::new(CJK, 12.0, 700, col).end(), &label);
                let lines = job_lines(j, String::new());
                kit::text(&mut s, sx + 14.0, y + 60.0, TextStyle::new(CJK, 16.0, 700, k.ink), &kit::fit(&lines.head, 16.0, sw - 28.0));
                let running = j.lane == Lane::Running;
                let steps = j.t.steps.as_ref().filter(|st| st.total >= 2);
                let third = if running {
                    let a = j.t.action.trim();
                    if a.is_empty() { "思考中…".to_string() } else { format!("▶ {a}") }
                } else {
                    lines.source.clone()
                };
                if !third.is_empty() {
                    let ty = if running && steps.is_some() { y + 98.0 } else { y + 86.0 };
                    kit::text(&mut s, sx + 14.0, ty, TextStyle::new(CJK, 12.0, 500, k.muted), &kit::fit(&third, 12.0, sw - 28.0));
                }
                if let (true, Some(st)) = (running, steps) {
                    kit::rect(&mut s, sx + 14.0, y + 72.0, sw - 28.0, 5.0, 2.5, k.track);
                    let p = st.done.min(st.total) as f32 / st.total as f32;
                    kit::rect(&mut s, sx + 14.0, y + 72.0, (sw - 28.0) * p.max(0.04), 5.0, 2.5, col);
                }
            }
            None => {
                let _ = write!(s, r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="16" fill="none" stroke="{}" stroke-width="2" stroke-dasharray="6 5"/>"##, sx + 1.0, y + 1.0, sw - 2.0, sh - 2.0, k.line);
                if i == 0 {
                    kit::text(&mut s, sx + sw / 2.0, y + sh / 2.0 + 5.0, TextStyle::new(CJK, 14.0, 500, k.muted).middle(), "没有别的任务");
                }
            }
        }
    }

    // Quota rings.
    let windows = ring_windows(&ctx.active_quotas);
    let n = windows.len().max(1);
    let gap = 10.0;
    let cw = (764.0 - gap * (n as f32 - 1.0)) / n as f32;
    for (i, (name, pct, sub)) in windows.iter().enumerate() {
        let x = 18.0 + i as f32 * (cw + gap);
        let y = 364.0;
        let _ = write!(s, r##"<rect x="{x:.1}" y="{y}" width="{cw:.1}" height="100" rx="16" fill="{}" filter="url(#sh)"/>"##, k.surface);
        let (cx, cy, r) = (x + 44.0, y + 50.0, 25.0);
        kit::ring(&mut s, cx, cy, r, k.track, 7.0);
        let col = if *pct <= LOW_QUOTA { k.err } else if *pct <= 30.0 { k.warn } else if i % 2 == 1 { k.run } else { k.done };
        let c = 2.0 * std::f32::consts::PI * r;
        let len = c * (*pct as f32 / 100.0).clamp(0.0, 1.0);
        let _ = write!(
            s,
            r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r}" fill="none" stroke="{col}" stroke-width="7" stroke-linecap="round" stroke-dasharray="{len:.1} {c:.1}" transform="rotate(-90 {cx:.1} {cy:.1})"/>"##
        );
        kit::text(&mut s, cx, cy + 5.0, TextStyle::new(NUM, 15.0, 700, if *pct <= LOW_QUOTA { k.err } else { k.ink }).middle(), &format!("{:.0}", pct));
        kit::text(&mut s, x + 82.0, y + 46.0, TextStyle::new(CJK, 14.0, 700, k.ink), &kit::fit(name, 14.0, cw - 92.0));
        kit::text(&mut s, x + 82.0, y + 66.0, TextStyle::new(CJK, 12.0, 400, k.muted), &kit::fit(sub, 12.0, cw - 92.0));
    }
    if windows.is_empty() {
        let _ = write!(s, r##"<rect x="18" y="364" width="764" height="100" rx="16" fill="{}"/>"##, k.surface);
        kit::text(&mut s, 400.0, 420.0, TextStyle::new(CJK, 14.0, 500, k.muted).middle(), "还没有额度数据");
    }
    s.push_str("</svg>");
    s
}

fn focus_job<'a>(scene: FocusScene, jobs: &'a [Job<'a>]) -> Option<&'a Job<'a>> {
    let lane = match scene {
        FocusScene::Wait => Lane::NeedsYou,
        FocusScene::Fail => Lane::Failed,
        FocusScene::Done => Lane::Fresh,
        FocusScene::Run => Lane::Running,
        _ => return None,
    };
    jobs.iter().find(|j| j.lane == lane)
}

fn side_label(j: &Job, k: &Skin, now: i64) -> (&'static str, String) {
    let (accent, _) = mascot::buddy_accent();
    match j.lane {
        Lane::NeedsYou => (accent, "等你".into()),
        Lane::Failed => (k.err, "出错".into()),
        Lane::Fresh => (k.done, "完成 ✓".into()),
        Lane::Running => (k.run, dur(now - j.t.started_at)),
        Lane::Seen => (
            k.muted,
            if j.t.status == AgentStatus::Error {
                "已看过".into()
            } else {
                super::ink::quiet_end(j.t).unwrap_or_else(|| "已完成".into())
            },
        ),
    }
}

/// Up to four quota windows: (name, remaining %, reset line).
fn ring_windows(quotas: &[ProviderQuota]) -> Vec<(String, f32, String)> {
    let now = chrono::Utc::now().timestamp();
    let mut out = Vec::new();
    for q in quotas {
        for w in [q.primary.as_ref(), q.secondary.as_ref()].into_iter().flatten() {
            let sub = match w.resets_at {
                Some(r) if r > now => format!("{} · {}后重置", w.label, short(r - now)),
                _ => format!("{} · 剩余", w.label),
            };
            out.push((q.name.clone(), w.remaining_percent.clamp(0.0, 100.0), sub));
        }
    }
    out.truncate(4);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AgentTask, DeviceState, GiftCardConfig, QuotaWindow};

    fn task(id: &str, status: AgentStatus, ack: bool, now: i64) -> AgentTask {
        AgentTask {
            id: id.into(),
            agent: "Codex".into(),
            workspace: "blog".into(),
            title: format!("任务 {id}"),
            detail: String::new(),
            status,
            started_at: now - 600,
            updated_at: now - 60,
            finished_at: matches!(status, AgentStatus::Done | AgentStatus::Error).then_some(now - 60),
            acknowledged: ack,
            pid: None,
            source: "test".into(),
            ..Default::default()
        }
    }

    fn quota(pct: f32) -> ProviderQuota {
        ProviderQuota {
            id: "codex".into(),
            name: "Codex".into(),
            short_name: "CDX".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: None,
            primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: pct, resets_at: None }),
            secondary: None,
            extra_note: None,
            updated_at: 0,
            status_reason: String::new(),
        }
    }

    fn ctx(tasks: Vec<AgentTask>, quotas: Vec<ProviderQuota>, now: i64) -> RenderContext {
        RenderContext {
            page: PageKind::Overview,
            theme: EInkTheme::FocusCard,
            anim_frame: 0,
            now_ts: now,
            device: DeviceState::default(),
            tasks,
            active_quotas: quotas,
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        }
    }

    #[test]
    fn old_character_themes_become_buddy_stage() {
        let mut st = crate::models::Settings::default();
        st.theme = EInkTheme::MochiCat;
        assert!(st.migrate_buddy_theme());
        assert_eq!((st.theme, st.buddy.as_str()), (EInkTheme::Lulu, "lulu")); // 团子 is hidden
        st.buddy = "nobody".into();
        assert!(st.migrate_buddy_theme());
        assert_eq!(st.buddy, "lulu");
        assert!(!st.migrate_buddy_theme());
        // Unknown legacy keys still parse.
        let t: EInkTheme = serde_json::from_str("\"capybara\"").unwrap();
        assert_eq!(t, EInkTheme::Capybara);
    }

    #[test]
    fn scene_follows_priority() {
        let now = chrono::Utc::now().timestamp();
        let pick = |tasks: Vec<AgentTask>, q: f32| {
            let c = ctx(tasks, vec![quota(q)], now);
            let b = board(&c);
            scene_of(&b.jobs, &c.active_quotas)
        };
        assert_eq!(pick(vec![], 50.0), FocusScene::Idle);
        assert_eq!(pick(vec![task("r", AgentStatus::Working, false, now)], 50.0), FocusScene::Run);
        assert_eq!(
            pick(vec![task("r", AgentStatus::Working, false, now), task("d", AgentStatus::Done, false, now)], 50.0),
            FocusScene::Done
        );
        assert_eq!(pick(vec![task("d", AgentStatus::Done, true, now)], 50.0), FocusScene::Idle);
        assert_eq!(pick(vec![task("d", AgentStatus::Done, false, now)], 8.0), FocusScene::Quota);
        assert_eq!(
            pick(vec![task("e", AgentStatus::Error, false, now), task("w", AgentStatus::Waiting, false, now)], 8.0),
            FocusScene::Wait
        );
        assert_eq!(pick(vec![task("e", AgentStatus::Error, false, now)], 8.0), FocusScene::Fail);
    }

    #[test]
    fn jobs_list_is_ordered_and_bounded() {
        let now = chrono::Utc::now().timestamp();
        let mut tasks: Vec<AgentTask> = (0..12).map(|i| task(&format!("r{i}"), AgentStatus::Working, false, now)).collect();
        tasks.push(task("w", AgentStatus::Waiting, false, now));
        let v = jobs_value(&ctx(tasks, vec![], now));
        let a = v.as_array().unwrap();
        assert_eq!(a.len(), 8);
        assert_eq!(a[0]["id"], "w");
        assert_eq!(a[0]["lane"], "wait");
        assert_eq!(a[1]["lane"], "run");
    }

    #[test]
    fn every_scene_renders_svg() {
        let now = chrono::Utc::now().timestamp();
        for (tasks, q) in [
            (vec![task("w", AgentStatus::Waiting, false, now), task("w2", AgentStatus::Waiting, false, now)], 50.0),
            (vec![task("e", AgentStatus::Error, false, now)], 50.0),
            (vec![], 5.0),
            (vec![task("d", AgentStatus::Done, false, now)], 50.0),
            (vec![task("r", AgentStatus::Working, false, now)], 50.0),
            (vec![], 50.0),
        ] {
            let svg = overview(&ctx(tasks, vec![quota(q)], now));
            assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
            assert!(svg.contains("clip-path=\"url(#cc)\""));
        }
    }
}
