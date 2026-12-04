//! 纸墨 (Paper Ink) family: high-density boards for watching several agents at once, in the
//! Paper Zen stationery look (washi paper, Kai headings, matcha / vermilion seals).
//!
//! The point of the speaker is to tell you, at a glance, *which* of your parallel jobs (Cindy,
//! Antigravity, Claude Code, several Codex sessions…) needs you, which are still going, and which
//! are finished so you can go back and look. Every board sorts by that priority:
//! needs you (waiting) → failed → finished-but-unseen → running → already seen.
//!
//! * `InkKanban` – three columns: 需要你 / 进行中 / 已完成.
//! * `InkLanes`  – a swimlane per job over the last three hours, so overlap is visible.
//! * `InkRoster` – big counters on top, a dense list of seals below, quotas on one line.
//! * `InkTiles`  – six large tiles, readable from across the desk.
//!
//! Journal / allowance pages reuse the Paper Zen pages; on the speaker those pages are drawn
//! on-device anyway.

use std::fmt::Write as _;

use chrono::{DateTime, Datelike, Local, Utc};

use super::kit::{self, TextStyle, KAI, MONO, SANS};
use crate::models::{AgentStatus, AgentTask, EInkTheme, PageKind, ProviderQuota, RenderContext};

const W: f32 = 800.0;
const H: f32 = 480.0;

const PAPER: &str = "#FAF6EE";
const SURF: &str = "#FFFDF9";
const ALT: &str = "#F1EADC";
const INK: &str = "#231F1B";
const SOFT: &str = "#574E44";
const MUTED: &str = "#8C8174";
const LINE: &str = "#E0D6C4";
const RUN: &str = "#3E5C76"; // 藍 indigo: still going
const WAIT: &str = "#B7791F"; // 琥珀 amber: needs you
const ERR: &str = "#C0392B"; // 朱 vermilion: failed
const DONE: &str = "#4E7054"; // 抹茶 matcha: finished

pub fn is_ink(theme: EInkTheme) -> bool {
    matches!(
        theme,
        EInkTheme::InkKanban | EInkTheme::InkLanes | EInkTheme::InkRoster | EInkTheme::InkTiles
    )
}

pub fn render(ctx: &RenderContext) -> Option<String> {
    if !is_ink(ctx.theme) {
        return None;
    }
    Some(match ctx.page {
        PageKind::Timeline | PageKind::QuotaDetail => {
            let mut zen = ctx.clone();
            zen.theme = EInkTheme::PaperZen;
            super::build_svg(&zen)
        }
        _ => match ctx.theme {
            EInkTheme::InkKanban => kanban(ctx),
            EInkTheme::InkLanes => lanes(ctx),
            EInkTheme::InkRoster => roster(ctx),
            _ => tiles(ctx),
        },
    })
}

/// Colours for the speaker's own pages (today / quota / companion) so they match the board.
pub fn palette_value(theme: EInkTheme) -> Option<serde_json::Value> {
    is_ink(theme).then(|| {
        serde_json::json!({
            "bg": PAPER, "surface": SURF, "halo": ALT, "ink": INK, "muted": MUTED,
            "line": LINE, "accent": DONE, "ok": DONE, "alert": WAIT, "error": ERR, "track": "#E8E0D0",
        })
    })
}

// ---------------------------------------------------------------------------
// Job model: what each board shows, in priority order
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Lane {
    NeedsYou,
    Failed,
    Fresh,
    Running,
    Seen,
}

pub(super) struct Job<'a> {
    pub(super) t: &'a AgentTask,
    pub(super) lane: Lane,
}

impl Job<'_> {
    fn color(&self) -> &'static str {
        match self.t.status {
            AgentStatus::Waiting => WAIT,
            AgentStatus::Error => ERR,
            AgentStatus::Done => DONE,
            AgentStatus::Working => RUN,
            AgentStatus::Idle => MUTED,
        }
    }

    /// Single-character seal: 待 needs you, 误 failed, 完 finished, 行 running.
    fn seal(&self) -> &'static str {
        match self.t.status {
            AgentStatus::Waiting => "待",
            AgentStatus::Error => "误",
            AgentStatus::Done => "完",
            _ => "行",
        }
    }

    fn verb(&self) -> &'static str {
        match self.t.status {
            AgentStatus::Waiting => "等你确认",
            AgentStatus::Error => "出了问题",
            AgentStatus::Done if self.lane == Lane::Fresh => "可以回去看了",
            AgentStatus::Done => "已完成",
            _ => "进行中",
        }
    }

    /// The one time fact that matters for this state.
    fn when(&self, now: i64) -> String {
        let t = self.t;
        match t.status {
            AgentStatus::Working => format!("已 {}", dur(now - t.started_at)),
            AgentStatus::Waiting => format!("等了 {}", dur(now - t.updated_at)),
            AgentStatus::Error => format!("{} 出错", hhmm(t.finished_at.unwrap_or(t.updated_at))),
            _ => format!("{} 完成", hhmm(t.finished_at.unwrap_or(t.updated_at))),
        }
    }

    fn took(&self) -> String {
        let end = self.t.finished_at.unwrap_or(self.t.updated_at);
        format!("用时 {}", dur(end - self.t.started_at))
    }

    /// "Codex · ai_display" — the workspace tells parallel sessions of one agent apart.
    pub(super) fn who(&self) -> String {
        let ws = self.t.workspace.trim();
        if ws.is_empty() || ws == "-" {
            self.t.agent.clone()
        } else {
            format!("{} · {}", self.t.agent, ws)
        }
    }

    pub(super) fn title(&self) -> &str {
        let t = self.t.title.trim();
        if t.is_empty() {
            "未命名任务"
        } else {
            t
        }
    }

    pub(super) fn detail(&self) -> &str {
        self.t.detail.trim()
    }
}

pub(super) struct Board<'a> {
    pub(super) jobs: Vec<Job<'a>>,
    pub(super) running: usize,
    pub(super) waiting: usize,
    pub(super) failed: usize,
    pub(super) fresh: usize,
    pub(super) done_today: usize,
}

pub(super) fn board(ctx: &RenderContext) -> Board<'_> {
    let now = ctx.now_ts;
    let day_start = local(now)
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(Local).single())
        .map(|d| d.timestamp())
        .unwrap_or(now - 86_400);
    let mut jobs: Vec<Job> = ctx
        .tasks
        .iter()
        .filter_map(|t| {
            let lane = match t.status {
                AgentStatus::Waiting => Lane::NeedsYou,
                AgentStatus::Working => Lane::Running,
                AgentStatus::Error if !t.acknowledged => Lane::Failed,
                AgentStatus::Done if !t.acknowledged => Lane::Fresh,
                AgentStatus::Done | AgentStatus::Error => {
                    // Already seen: keep today's for context, drop older ones.
                    if t.finished_at.unwrap_or(t.updated_at) < day_start {
                        return None;
                    }
                    Lane::Seen
                }
                AgentStatus::Idle => return None,
            };
            Some(Job { t, lane })
        })
        .collect();
    jobs.sort_by(|a, b| {
        a.lane.cmp(&b.lane).then_with(|| match a.lane {
            // Longest-running first; others most recent first.
            Lane::Running => a.t.started_at.cmp(&b.t.started_at),
            _ => b.t.updated_at.cmp(&a.t.updated_at),
        })
    });
    let count = |l: Lane| jobs.iter().filter(|j| j.lane == l).count();
    let done_today = ctx
        .tasks
        .iter()
        .filter(|t| t.status == AgentStatus::Done && t.finished_at.unwrap_or(t.updated_at) >= day_start)
        .count();
    Board {
        running: count(Lane::Running),
        waiting: count(Lane::NeedsYou),
        failed: count(Lane::Failed),
        fresh: count(Lane::Fresh),
        done_today,
        jobs,
    }
}

// ---------------------------------------------------------------------------
// Shared drawing
// ---------------------------------------------------------------------------

pub(super) fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

pub(super) fn hhmm(ts: i64) -> String {
    local(ts).format("%H:%M").to_string()
}

fn dur(secs: i64) -> String {
    let m = (secs.max(0) + 30) / 60;
    if m < 1 {
        "不到 1 分".into()
    } else if m < 60 {
        format!("{m} 分")
    } else if m % 60 == 0 {
        format!("{} 小时", m / 60)
    } else {
        format!("{} 时 {:02} 分", m / 60, m % 60)
    }
}

pub(super) fn weekday(ts: i64) -> &'static str {
    ["周一", "周二", "周三", "周四", "周五", "周六", "周日"][local(ts).weekday().num_days_from_monday() as usize]
}

fn open(s: &mut String) {
    s.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" viewBox="0 0 800 480">"##);
    s.push_str(
        r##"<defs><pattern id="hatch" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="4" height="9" fill="#FFFFFF" fill-opacity="0.28"/></pattern></defs>"##,
    );
    kit::rect(s, 0.0, 0.0, W, H, 0.0, PAPER);
    // Washi fibres: a few faint, deterministic strands.
    let mut rng = kit::Rng::new(7);
    for _ in 0..26 {
        let x = rng.next_f() * W;
        let y = rng.next_f() * H;
        let len = 18.0 + rng.next_f() * 40.0;
        let a = rng.next_f() * std::f32::consts::PI;
        let _ = write!(
            s,
            r##"<line x1="{x:.1}" y1="{y:.1}" x2="{:.1}" y2="{:.1}" stroke="#D9CDB6" stroke-opacity="0.35" stroke-width="0.8" stroke-linecap="round"/>"##,
            x + a.cos() * len,
            y + a.sin() * len
        );
    }
    kit::rect_stroke(s, 10.0, 10.0, W - 20.0, H - 20.0, 16.0, LINE, 1.2);
}

/// Square seal stamp, slightly rotated like a real chop.
fn seal(s: &mut String, x: f32, y: f32, size: f32, color: &str, ch: &str, tilt: f32) {
    let c = size / 2.0;
    let _ = write!(s, r##"<g transform="rotate({tilt} {:.1} {:.1})">"##, x + c, y + c);
    kit::rect(s, x, y, size, size, size * 0.2, color);
    kit::rect_stroke(s, x + 2.5, y + 2.5, size - 5.0, size - 5.0, size * 0.14, "#FFFFFF", 1.0);
    kit::text(s, x + c, y + size * 0.73, TextStyle::new(KAI, size * 0.62, 400, "#FFFFFF").middle(), ch);
    s.push_str("</g>");
}

fn dot(s: &mut String, cx: f32, cy: f32, r: f32, color: &str) {
    kit::circle(s, cx, cy, r, color);
}

/// Header: title on the left; on the right the at-a-glance counts.
fn header(s: &mut String, ctx: &RenderContext, b: &Board, title: &str) {
    let now = ctx.now_ts;
    kit::text(s, 34.0, 56.0, TextStyle::new(KAI, 30.0, 400, INK), title);
    let tw = kit::width(title, 30.0);
    let date = format!("{}月{}日 {} {}", local(now).month(), local(now).day(), weekday(now), hhmm(now));
    kit::text(s, 34.0 + tw + 14.0, 55.0, TextStyle::new(SANS, 15.0, 400, MUTED), &date);
    let chips: [(usize, &str, &str); 4] = [
        (b.waiting, "等你", WAIT),
        (b.failed, "出错", ERR),
        (b.fresh, "可回看", DONE),
        (b.running, "进行", RUN),
    ];
    let mut x = W - 34.0;
    for (n, label, color) in chips.iter().rev() {
        let num = n.to_string();
        let lw = kit::width(label, 15.0);
        let nw = kit::width_r(&num, 22.0, 0.6);
        let w = 16.0 + nw + 6.0 + lw + 14.0;
        x -= w;
        let active = *n > 0;
        if active && *color != RUN {
            kit::rect(s, x, 30.0, w, 34.0, 17.0, color);
            dot(s, x + 13.0, 47.0, 3.5, "#FFFFFF");
            kit::text(s, x + 22.0, 55.0, TextStyle::new(MONO, 22.0, 700, "#FFFFFF"), &num);
            kit::text(s, x + 22.0 + nw + 5.0, 53.0, TextStyle::new(SANS, 15.0, 700, "#FFFFFF"), label);
        } else {
            kit::rect_stroke(s, x, 30.0, w, 34.0, 17.0, LINE, 1.2);
            dot(s, x + 13.0, 47.0, 3.5, if active { color } else { LINE });
            kit::text(s, x + 22.0, 55.0, TextStyle::new(MONO, 22.0, 700, if active { INK } else { MUTED }), &num);
            kit::text(s, x + 22.0 + nw + 5.0, 53.0, TextStyle::new(SANS, 15.0, 400, MUTED), label);
        }
        x -= 8.0;
    }
}

/// Friendly empty state for a board with nothing on it.
fn empty(s: &mut String, y: f32, b: &Board) {
    seal(s, W / 2.0 - 34.0, y, 68.0, DONE, "闲", -4.0);
    kit::text(s, W / 2.0, y + 112.0, TextStyle::new(KAI, 30.0, 400, INK).middle(), "此刻无事，喝口茶吧");
    let sub = if b.done_today > 0 {
        format!("今天已完成 {} 件，都看过了", b.done_today)
    } else {
        "Agent 开始干活后，会一件件出现在这里".into()
    };
    kit::text(s, W / 2.0, y + 146.0, TextStyle::new(SANS, 17.0, 400, MUTED).middle(), &sub);
}

// ---------------------------------------------------------------------------
// 1. 三栏看板
// ---------------------------------------------------------------------------

fn kanban(ctx: &RenderContext) -> String {
    let b = board(ctx);
    let mut s = String::with_capacity(24_000);
    open(&mut s);
    header(&mut s, ctx, &b, "并行看板");
    if b.jobs.is_empty() {
        empty(&mut s, 150.0, &b);
        s.push_str("</svg>");
        return s;
    }
    let cols: [(&str, &str, Vec<&Job>); 3] = [
        ("需要你", WAIT, b.jobs.iter().filter(|j| matches!(j.lane, Lane::NeedsYou | Lane::Failed)).collect()),
        ("进行中", RUN, b.jobs.iter().filter(|j| j.lane == Lane::Running).collect()),
        ("已完成", DONE, b.jobs.iter().filter(|j| matches!(j.lane, Lane::Fresh | Lane::Seen)).collect()),
    ];
    let cw = 236.0;
    let gap = 14.0;
    let x0 = (W - cw * 3.0 - gap * 2.0) / 2.0;
    let top = 84.0;
    for (ci, (name, color, items)) in cols.iter().enumerate() {
        let x = x0 + ci as f32 * (cw + gap);
        kit::rect(&mut s, x, top, cw, 3.0, 1.5, color);
        kit::text(&mut s, x + 2.0, top + 30.0, TextStyle::new(KAI, 21.0, 400, INK), name);
        let n = items.len().to_string();
        kit::text(&mut s, x + cw - 2.0, top + 30.0, TextStyle::new(MONO, 18.0, 700, if items.is_empty() { MUTED } else { color }).end(), &n);
        let card_gap = 6.0;
        let y0 = top + 42.0;
        let max = 4usize;
        // Cards grow when columns are short, so the extra room shows more detail.
        let tallest = cols.iter().map(|c| c.2.len()).max().unwrap_or(1).clamp(2, max) as f32;
        let card_h = ((H - 26.0 - y0 - card_gap * (tallest - 1.0)) / tallest).clamp(74.0, 150.0);
        if items.is_empty() {
            let msg = match ci {
                0 => "没有要你处理的",
                1 => "没有在跑的任务",
                _ => "今天还没有完成",
            };
            kit::dashed(&mut s, x, y0, x + cw, y0, LINE, 1.2, "4 4");
            kit::text(&mut s, x + cw / 2.0, y0 + 46.0, TextStyle::new(SANS, 16.0, 400, MUTED).middle(), msg);
            if ci == 0 {
                kit::text(&mut s, x + cw / 2.0, y0 + 72.0, TextStyle::new(KAI, 18.0, 400, DONE).middle(), "安心等着就好");
            }
            continue;
        }
        let shown = if items.len() > max { max - 1 } else { items.len() };
        for (k, j) in items.iter().take(shown).enumerate() {
            let y = y0 + k as f32 * (card_h + card_gap);
            kanban_card(&mut s, ctx.now_ts, j, x, y, cw, card_h);
        }
        if items.len() > max {
            let y = y0 + shown as f32 * (card_h + card_gap);
            kit::rect_stroke(&mut s, x, y, cw, card_h, 12.0, LINE, 1.2);
            let rest = &items[shown..];
            kit::text(&mut s, x + cw / 2.0, y + 36.0, TextStyle::new(KAI, 20.0, 400, SOFT).middle(), &format!("还有 {} 件", rest.len()));
            let names: Vec<&str> = rest.iter().map(|j| j.t.agent.as_str()).collect();
            kit::text(&mut s, x + cw / 2.0, y + 60.0, TextStyle::new(SANS, 14.0, 400, MUTED).middle(), &kit::fit(&names.join(" · "), 14.0, cw - 24.0));
        }
    }
    s.push_str("</svg>");
    s
}

fn kanban_card(s: &mut String, now: i64, j: &Job, x: f32, y: f32, w: f32, h: f32) {
    let hot = matches!(j.lane, Lane::NeedsYou | Lane::Failed | Lane::Fresh);
    let seen = j.lane == Lane::Seen;
    kit::rect(s, x, y, w, h, 12.0, if seen { ALT } else { SURF });
    kit::rect_stroke(s, x, y, w, h, 12.0, if hot { j.color() } else { LINE }, if hot { 1.8 } else { 1.2 });
    let ink = if seen { MUTED } else { INK };
    let roomy = h >= 112.0;
    let sy = if roomy { 10.0 } else { 8.0 };
    seal(s, x + 10.0, y + sy, 24.0, if seen { MUTED } else { j.color() }, j.seal(), -4.0);
    kit::text(s, x + 42.0, y + sy + 18.0, TextStyle::new(SANS, 14.0, 400, MUTED), &kit::fit(&j.who(), 14.0, w - 52.0));
    if roomy {
        // Roomy card: two-line title, the latest step, then the time line at the bottom.
        let lines = kit::wrap(j.title(), 17.0, w - 24.0, 2);
        for (k, l) in lines.iter().enumerate() {
            kit::text(s, x + 12.0, y + 56.0 + k as f32 * 22.0, TextStyle::new(SANS, 17.0, 700, ink), l);
        }
        let d = j.detail();
        let dy = y + 56.0 + lines.len() as f32 * 22.0;
        if !d.is_empty() && dy < y + h - 28.0 {
            let dc = if j.lane == Lane::Failed { ERR } else { SOFT };
            kit::text(s, x + 12.0, dy, TextStyle::new(SANS, 14.0, 400, dc), &kit::fit(d, 14.0, w - 24.0));
        }
        let (foot, fc) = match j.lane {
            Lane::NeedsYou => (format!("{} · 回电脑看一眼", j.when(now)), WAIT),
            Lane::Failed => (format!("{} · 需要处理", j.when(now)), ERR),
            Lane::Fresh => (format!("{} · {}", j.when(now), j.verb()), DONE),
            Lane::Running => (j.when(now), MUTED),
            Lane::Seen => (format!("{} · {}", j.when(now), j.took()), MUTED),
        };
        kit::line(s, x + 12.0, y + h - 30.0, x + w - 12.0, y + h - 30.0, LINE, 1.0);
        kit::text(s, x + 12.0, y + h - 11.0, TextStyle::new(SANS, 14.0, if hot { 700 } else { 400 }, fc), &kit::fit(&foot, 14.0, w - 24.0));
        return;
    }
    kit::text(s, x + 12.0, y + 50.0, TextStyle::new(SANS, 17.0, 700, ink), &kit::fit(j.title(), 17.0, w - 24.0));
    let foot = match j.lane {
        Lane::Fresh => format!("{} · {}", j.when(now), j.verb()),
        Lane::Running | Lane::NeedsYou => {
            let d = j.detail();
            if d.is_empty() { j.when(now) } else { format!("{} · {}", j.when(now), d) }
        }
        Lane::Failed => {
            let d = j.detail();
            if d.is_empty() { j.when(now) } else { d.to_string() }
        }
        Lane::Seen => format!("{} · {}", j.when(now), j.took()),
    };
    let fc = match j.lane {
        Lane::NeedsYou => WAIT,
        Lane::Failed => ERR,
        Lane::Fresh => DONE,
        _ => MUTED,
    };
    kit::text(s, x + 12.0, y + h - 9.0, TextStyle::new(SANS, 14.0, if hot { 700 } else { 400 }, fc), &kit::fit(&foot, 14.0, w - 24.0));
}

// ---------------------------------------------------------------------------
// 2. 泳道卷轴
// ---------------------------------------------------------------------------

fn lanes(ctx: &RenderContext) -> String {
    let b = board(ctx);
    let now = ctx.now_ts;
    let mut s = String::with_capacity(26_000);
    open(&mut s);
    header(&mut s, ctx, &b, "泳道卷轴");
    if b.jobs.is_empty() {
        empty(&mut s, 150.0, &b);
        s.push_str("</svg>");
        return s;
    }
    // Window: the last 3 hours, widened to cover the oldest running job (max 8 h).
    let oldest = b.jobs.iter().map(|j| j.t.started_at).min().unwrap_or(now);
    let span = (now - oldest).clamp(3 * 3600, 8 * 3600) as f32;
    let start = now as f32 - span;
    let left = 34.0;
    let name_w = 236.0;
    let ax0 = left + name_w + 10.0;
    let ax1 = 640.0;
    let right = W - 34.0;
    let top = 92.0;
    let max_rows = 7usize;
    let rows = b.jobs.len().min(max_rows);
    let row_h = ((H - 30.0 - top - 26.0) / rows.max(4) as f32).min(54.0);
    let x_of = |ts: i64| ax0 + ((ts as f32 - start) / span).clamp(0.0, 1.0) * (ax1 - ax0);

    // Axis: hour ticks and the "now" line.
    let axis_y = top + 6.0;
    let hours = (span / 3600.0).round() as i64;
    for k in 0..=hours {
        let ts = now - k * 3600;
        let x = x_of(ts);
        let label = if k == 0 { "现在".to_string() } else { format!("-{k}h") };
        kit::text(&mut s, x, axis_y, TextStyle::new(SANS, 13.0, 400, MUTED).middle(), &label);
        kit::dashed(&mut s, x, axis_y + 8.0, x, top + 14.0 + row_h * rows as f32, LINE, 1.0, "2 5");
    }
    kit::text(&mut s, left, axis_y, TextStyle::new(SANS, 13.0, 400, MUTED), "任务");
    kit::text(&mut s, right, axis_y, TextStyle::new(SANS, 13.0, 400, MUTED).end(), "状态");

    for (i, j) in b.jobs.iter().take(rows).enumerate() {
        let y = top + 16.0 + i as f32 * row_h;
        let cy = y + row_h / 2.0;
        let seen = j.lane == Lane::Seen;
        if i % 2 == 0 {
            kit::rect(&mut s, left - 8.0, y + 2.0, right - left + 16.0, row_h - 4.0, 10.0, if seen { "#F4EEE2" } else { "#F6F0E4" });
        }
        let c = if seen { MUTED } else { j.color() };
        seal(&mut s, left, cy - 15.0, 30.0, c, j.seal(), -4.0);
        kit::text(&mut s, left + 40.0, cy - 2.0, TextStyle::new(SANS, 16.0, 700, if seen { MUTED } else { INK }), &kit::fit(j.title(), 16.0, name_w - 44.0));
        let sub = if j.detail().is_empty() { j.who() } else { format!("{} · {}", j.who(), j.detail()) };
        kit::text(&mut s, left + 40.0, cy + 17.0, TextStyle::new(SANS, 13.0, 400, MUTED), &kit::fit(&sub, 13.0, name_w - 44.0));

        // The bar from start to end (or now).
        let end_ts = match j.t.status {
            AgentStatus::Working | AgentStatus::Waiting => now,
            _ => j.t.finished_at.unwrap_or(j.t.updated_at),
        };
        let bx0 = x_of(j.t.started_at);
        let bx1 = x_of(end_ts).max(bx0 + 8.0);
        let bh = 14.0;
        kit::rect(&mut s, bx0, cy - bh / 2.0, bx1 - bx0, bh, bh / 2.0, c);
        if j.t.status == AgentStatus::Working {
            let _ = write!(
                s,
                r##"<rect x="{bx0:.1}" y="{:.1}" width="{:.1}" height="{bh}" rx="{}" fill="url(#hatch)"/>"##,
                cy - bh / 2.0,
                bx1 - bx0,
                bh / 2.0
            );
        }
        if (j.t.started_at as f32) < start {
            // Started before the window: a little tail mark.
            kit::text(&mut s, bx0 + 6.0, cy + 4.5, TextStyle::new(SANS, 11.0, 700, "#FFFFFF"), "…");
        }
        // End marker
        let mark = match j.t.status {
            AgentStatus::Done => "✓",
            AgentStatus::Error => "×",
            AgentStatus::Waiting => "?",
            _ => "",
        };
        if !mark.is_empty() {
            kit::circle(&mut s, bx1, cy, 11.0, SURF);
            kit::ring(&mut s, bx1, cy, 11.0, c, 2.4);
            kit::text(&mut s, bx1, cy + 5.5, TextStyle::new(SANS, 15.0, 700, c).middle(), mark);
        } else {
            kit::circle(&mut s, bx1, cy, 6.5, c);
            kit::ring(&mut s, bx1, cy, 10.5, c, 1.2);
        }
        // Right: state + the time that matters.
        kit::text(&mut s, right, cy - 2.0, TextStyle::new(SANS, 15.0, 700, c).end(), j.verb());
        kit::text(&mut s, right, cy + 17.0, TextStyle::new(SANS, 13.0, 400, MUTED).end(), &j.when(now));
    }
    if b.jobs.len() > rows {
        let y = top + 16.0 + rows as f32 * row_h + 18.0;
        kit::text(&mut s, left, y.min(H - 22.0), TextStyle::new(SANS, 13.0, 400, MUTED), &format!("另有 {} 件已看过的任务未列出", b.jobs.len() - rows));
    }
    // "now" line on top
    let nx = x_of(now);
    kit::line(&mut s, nx, top + 10.0, nx, top + 14.0 + row_h * rows as f32, ERR, 1.4);
    s.push_str("</svg>");
    s
}

// ---------------------------------------------------------------------------
// 3. 印章名册
// ---------------------------------------------------------------------------

fn roster(ctx: &RenderContext) -> String {
    let b = board(ctx);
    let now = ctx.now_ts;
    let mut s = String::with_capacity(24_000);
    open(&mut s);

    // Top: four big counters.
    let date = format!("{}月{}日 {} {}", local(now).month(), local(now).day(), weekday(now), hhmm(now));
    kit::text(&mut s, 34.0, 48.0, TextStyle::new(KAI, 24.0, 400, INK), "印章名册");
    kit::text(&mut s, W - 34.0, 47.0, TextStyle::new(SANS, 15.0, 400, MUTED).end(), &date);
    let cells: [(usize, &str, &str, &str); 4] = [
        (b.waiting, "等你确认", WAIT, if b.waiting > 0 { "回电脑看一眼" } else { "没有要你处理" }),
        (b.failed, "出了问题", ERR, if b.failed > 0 { "需要处理" } else { "一切顺利" }),
        (b.fresh, "可以回看", DONE, if b.fresh > 0 { "已经做完了" } else { "暂时没有" }),
        (b.running, "正在进行", RUN, if b.running > 0 { "安心等着" } else { "都停下了" }),
    ];
    let cw = (W - 68.0 - 30.0) / 4.0;
    for (i, (n, label, color, ch)) in cells.iter().enumerate() {
        let x = 34.0 + i as f32 * (cw + 10.0);
        let y = 64.0;
        let lit = *n > 0;
        kit::rect(&mut s, x, y, cw, 74.0, 14.0, if lit && *color != RUN { color } else { SURF });
        if !(lit && *color != RUN) {
            kit::rect_stroke(&mut s, x, y, cw, 74.0, 14.0, LINE, 1.2);
        }
        let fg = if lit && *color != RUN { "#FFFFFF" } else if lit { RUN } else { MUTED };
        kit::text(&mut s, x + 18.0, y + 55.0, TextStyle::new(KAI, 50.0, 400, fg), &n.to_string());
        kit::text(&mut s, x + 18.0 + kit::width_r(&n.to_string(), 50.0, 0.55) + 10.0, y + 33.0, TextStyle::new(SANS, 16.0, 700, fg), label);
        kit::text(&mut s, x + 18.0 + kit::width_r(&n.to_string(), 50.0, 0.55) + 10.0, y + 55.0, TextStyle::new(SANS, 13.0, 400, fg), ch);
    }

    // List
    let top = 150.0;
    let foot = 430.0;
    if b.jobs.is_empty() {
        kit::text(&mut s, W / 2.0, 270.0, TextStyle::new(KAI, 28.0, 400, INK).middle(), "此刻无事，喝口茶吧");
        let sub = format!("今天已完成 {} 件", b.done_today);
        kit::text(&mut s, W / 2.0, 304.0, TextStyle::new(SANS, 16.0, 400, MUTED).middle(), &sub);
    } else {
        let max = 5usize;
        // When it overflows, the last row becomes a summary of the rest.
        let rows = if b.jobs.len() > max { max - 1 } else { b.jobs.len() };
        let row_h = ((foot - top) / max as f32).min(56.0);
        for (i, j) in b.jobs.iter().take(rows).enumerate() {
            let y = top + i as f32 * row_h;
            let seen = j.lane == Lane::Seen;
            let c = if seen { MUTED } else { j.color() };
            if i > 0 {
                kit::line(&mut s, 34.0, y, W - 34.0, y, LINE, 1.0);
            }
            let cy = y + row_h / 2.0;
            seal(&mut s, 36.0, cy - 19.0, 38.0, c, j.seal(), if i % 2 == 0 { -5.0 } else { 3.0 });
            kit::text(&mut s, 88.0, cy - 2.0, TextStyle::new(SANS, 18.0, 700, if seen { MUTED } else { INK }), &kit::fit(j.title(), 18.0, 420.0));
            let sub = if j.detail().is_empty() { j.who() } else { format!("{} · {}", j.who(), j.detail()) };
            kit::text(&mut s, 88.0, cy + 19.0, TextStyle::new(SANS, 14.0, 400, if j.lane == Lane::Failed { ERR } else { MUTED }), &kit::fit(&sub, 14.0, 440.0));
            kit::text(&mut s, W - 34.0, cy - 2.0, TextStyle::new(SANS, 16.0, 700, c).end(), j.verb());
            let meta = if matches!(j.t.status, AgentStatus::Done) { format!("{} · {}", j.when(now), j.took()) } else { j.when(now) };
            kit::text(&mut s, W - 34.0, cy + 19.0, TextStyle::new(SANS, 13.0, 400, MUTED).end(), &meta);
        }
        if b.jobs.len() > rows {
            let rest = &b.jobs[rows..];
            let y = top + rows as f32 * row_h;
            kit::line(&mut s, 34.0, y, W - 34.0, y, LINE, 1.0);
            let cy = y + row_h / 2.0;
            kit::text(&mut s, 88.0, cy + 6.0, TextStyle::new(KAI, 18.0, 400, SOFT), &format!("另有 {} 件", rest.len()));
            let names: Vec<String> = rest.iter().map(|j| format!("{}·{}", j.t.agent, j.verb())).collect();
            kit::text(&mut s, 180.0, cy + 6.0, TextStyle::new(SANS, 14.0, 400, MUTED), &kit::fit(&names.join("  "), 14.0, W - 34.0 - 180.0));
        }
    }

    // Footer: quotas on one line.
    kit::line(&mut s, 34.0, foot + 2.0, W - 34.0, foot + 2.0, LINE, 1.0);
    quota_line(&mut s, &ctx.active_quotas, 34.0, foot + 25.0, W - 68.0);
    s.push_str("</svg>");
    s
}

fn quota_line(s: &mut String, quotas: &[ProviderQuota], x: f32, y: f32, w: f32) {
    let qs: Vec<&ProviderQuota> = quotas.iter().filter(|q| q.primary.is_some()).take(4).collect();
    if qs.is_empty() {
        kit::text(s, x, y, TextStyle::new(SANS, 14.0, 400, MUTED), "额度：未检测到");
        return;
    }
    let cell = w / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let pct = q.primary.as_ref().map(|p| p.remaining_percent).unwrap_or(0.0).clamp(0.0, 100.0);
        let cx = x + i as f32 * cell;
        let color = if pct <= 15.0 { ERR } else if pct <= 40.0 { WAIT } else { DONE };
        let name = kit::fit(&q.name, 14.0, cell * 0.42);
        kit::text(s, cx, y, TextStyle::new(SANS, 14.0, 400, SOFT), &name);
        let bx = cx + kit::width(&name, 14.0) + 8.0;
        let bw = (cell - (bx - cx) - 52.0).max(30.0);
        kit::rect(s, bx, y - 9.0, bw, 7.0, 3.5, "#E8E0D0");
        kit::rect(s, bx, y - 9.0, (bw * pct / 100.0).max(4.0), 7.0, 3.5, color);
        kit::text(s, bx + bw + 6.0, y, TextStyle::new(MONO, 14.0, 700, color), &format!("{}%", pct.round() as i32));
    }
}

// ---------------------------------------------------------------------------
// 4. 方格茶席
// ---------------------------------------------------------------------------

fn tiles(ctx: &RenderContext) -> String {
    let b = board(ctx);
    let now = ctx.now_ts;
    let mut s = String::with_capacity(24_000);
    open(&mut s);
    header(&mut s, ctx, &b, "方格茶席");
    if b.jobs.is_empty() {
        empty(&mut s, 150.0, &b);
        s.push_str("</svg>");
        return s;
    }
    let n = b.jobs.len();
    let (cols, rows) = match n {
        1 => (1, 1),
        2 => (2, 1),
        3 => (3, 1),
        4 => (2, 2),
        _ => (3, 2),
    };
    let slots = cols * rows;
    let gx = 12.0;
    let x0 = 26.0;
    let y0 = 80.0;
    let tw = (W - x0 * 2.0 - gx * (cols as f32 - 1.0)) / cols as f32;
    let th = (H - y0 - 24.0 - gx * (rows as f32 - 1.0)) / rows as f32;
    let shown = if n > slots { slots - 1 } else { n };
    for (i, j) in b.jobs.iter().take(shown).enumerate() {
        let x = x0 + (i % cols) as f32 * (tw + gx);
        let y = y0 + (i / cols) as f32 * (th + gx);
        tile(&mut s, now, j, x, y, tw, th);
    }
    if n > slots {
        let i = slots - 1;
        let x = x0 + (i % cols) as f32 * (tw + gx);
        let y = y0 + (i / cols) as f32 * (th + gx);
        kit::rect_stroke(&mut s, x, y, tw, th, 16.0, LINE, 1.4);
        let rest = &b.jobs[shown..];
        kit::text(&mut s, x + tw / 2.0, y + th / 2.0 - 4.0, TextStyle::new(KAI, 34.0, 400, SOFT).middle(), &format!("+{}", rest.len()));
        let still = rest.iter().filter(|j| j.lane == Lane::Running).count();
        let sub = if still > 0 { format!("其中 {still} 件还在进行") } else { "都是看过的".into() };
        kit::text(&mut s, x + tw / 2.0, y + th / 2.0 + 26.0, TextStyle::new(SANS, 15.0, 400, MUTED).middle(), &sub);
    }
    s.push_str("</svg>");
    s
}

fn tile(s: &mut String, now: i64, j: &Job, x: f32, y: f32, w: f32, h: f32) {
    let seen = j.lane == Lane::Seen;
    let c = if seen { MUTED } else { j.color() };
    // Hot tiles get a tinted paper; running ones stay white.
    let bg = match j.lane {
        Lane::NeedsYou => "#F7EBD6",
        Lane::Failed => "#F6E1DC",
        Lane::Fresh => "#E5EDE3",
        Lane::Seen => ALT,
        Lane::Running => SURF,
    };
    kit::rect(s, x, y, w, h, 16.0, bg);
    kit::rect_stroke(s, x, y, w, h, 16.0, if matches!(j.lane, Lane::Running | Lane::Seen) { LINE } else { c }, 1.6);
    let pad = 16.0;
    let big = h > 300.0;
    let seal_sz = if big { 54.0 } else { 34.0 };
    seal(s, x + pad, y + pad, seal_sz, c, j.seal(), -5.0);
    kit::text(s, x + pad + seal_sz + 10.0, y + pad + seal_sz * 0.48, TextStyle::new(SANS, if big { 18.0 } else { 15.0 }, 700, SOFT), &kit::fit(&j.t.agent, 15.0, w - seal_sz - pad * 2.0 - 10.0));
    let ws = j.t.workspace.trim();
    if !ws.is_empty() {
        kit::text(s, x + pad + seal_sz + 10.0, y + pad + seal_sz * 0.48 + 19.0, TextStyle::new(SANS, 13.0, 400, MUTED), &kit::fit(ws, 13.0, w - seal_sz - pad * 2.0 - 10.0));
    }
    // Title, wrapped to two lines.
    let ts = if big { 30.0 } else if w > 300.0 { 22.0 } else { 19.0 };
    let ty = y + pad + seal_sz + ts + 12.0;
    for (k, line) in kit::wrap(j.title(), ts, w - pad * 2.0, 2).iter().enumerate() {
        kit::text(s, x + pad, ty + k as f32 * (ts * 1.3), TextStyle::new(SANS, ts, 700, if seen { MUTED } else { INK }), line);
    }
    // Bottom: state in colour + the time that matters, detail above it.
    let by = y + h - pad;
    let d = j.detail();
    if !d.is_empty() && h > 150.0 {
        kit::text(s, x + pad, by - 30.0, TextStyle::new(SANS, 14.0, 400, if j.lane == Lane::Failed { ERR } else { MUTED }), &kit::fit(d, 14.0, w - pad * 2.0));
    }
    let vs = if big { 26.0 } else { 19.0 };
    kit::text(s, x + pad, by, TextStyle::new(KAI, vs, 400, c), j.verb());
    kit::text(s, x + w - pad, by - 1.0, TextStyle::new(SANS, 14.0, 400, MUTED).end(), &j.when(now));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DeviceState, GiftCardConfig};

    fn task(id: &str, status: AgentStatus, ack: bool, start: i64, now: i64) -> AgentTask {
        AgentTask {
            id: id.into(),
            agent: "Codex".into(),
            workspace: format!("ws-{id}"),
            title: format!("任务 {id}"),
            detail: String::new(),
            status,
            started_at: now - start,
            updated_at: now - 60,
            finished_at: matches!(status, AgentStatus::Done | AgentStatus::Error).then_some(now - 60),
            acknowledged: ack,
            pid: None,
            source: "test".into(),
            ..Default::default()
        }
    }

    fn ctx(theme: EInkTheme, tasks: Vec<AgentTask>, now: i64) -> RenderContext {
        RenderContext {
            page: PageKind::Overview,
            theme,
            anim_frame: 0,
            now_ts: now,
            device: DeviceState::default(),
            tasks,
            active_quotas: vec![],
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        }
    }

    #[test]
    fn jobs_needing_you_come_first_and_seen_work_last() {
        let now = 1_800_000_000 + 12 * 3600; // midday, so "today" holds everything
        let c = ctx(
            EInkTheme::InkKanban,
            vec![
                task("run", AgentStatus::Working, false, 600, now),
                task("seen", AgentStatus::Done, true, 900, now),
                task("fresh", AgentStatus::Done, false, 900, now),
                task("err", AgentStatus::Error, false, 900, now),
                task("wait", AgentStatus::Waiting, false, 900, now),
                task("idle", AgentStatus::Idle, false, 900, now),
            ],
            now,
        );
        let b = board(&c);
        let order: Vec<&str> = b.jobs.iter().map(|j| j.t.id.as_str()).collect();
        assert_eq!(order, ["wait", "err", "fresh", "run", "seen"]);
        assert_eq!((b.waiting, b.failed, b.fresh, b.running), (1, 1, 1, 1));
    }

    #[test]
    fn every_board_renders_empty_single_and_crowded() {
        let now = 1_800_000_000 + 12 * 3600; // midday, so "today" holds everything
        let crowded: Vec<AgentTask> = (0..9)
            .map(|i| task(&i.to_string(), [AgentStatus::Working, AgentStatus::Waiting, AgentStatus::Done][i % 3], false, 600 + i as i64 * 900, now))
            .collect();
        for theme in [EInkTheme::InkKanban, EInkTheme::InkLanes, EInkTheme::InkRoster, EInkTheme::InkTiles] {
            for tasks in [vec![], crowded[..1].to_vec(), crowded.clone()] {
                let svg = render(&ctx(theme, tasks, now)).expect("ink theme renders");
                assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
                usvg_parse(&svg);
            }
        }
    }

    fn usvg_parse(svg: &str) {
        resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).expect("valid SVG");
    }
}
