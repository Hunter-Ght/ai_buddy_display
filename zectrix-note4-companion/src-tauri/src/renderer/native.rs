//! 翻牌屏 / 终端 / 地铁线路 as the speaker draws them (FlapPage, TerminalPage, MetroPage in the
//! APK): full-colour 800×480 overviews. The speaker animates them itself (split-flap flips,
//! typed output, a gliding train); this is the same layout as a still picture, for the Mac
//! preview, the theme gallery and older speaker apps.

use std::fmt::Write as _;

use super::ink::{board, hhmm, Job, Lane};
use super::kit::{self, TextStyle, MONO, SANS};
use crate::models::{AgentStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

/// What the speaker's hero slot draws for a theme ("picture" = the Mac's image).
pub fn hero_kind(theme: EInkTheme) -> &'static str {
    match theme {
        EInkTheme::FocusCard => "focus",
        EInkTheme::FlapBoard => "flap",
        EInkTheme::Terminal => "terminal",
        EInkTheme::Metro => "metro",
        EInkTheme::Board => "board",
        EInkTheme::Room => "room",
        EInkTheme::Garden => "garden",
        EInkTheme::Cockpit => "cockpit",
        _ => "picture",
    }
}

pub fn render(ctx: &RenderContext) -> Option<String> {
    if ctx.page != PageKind::Overview {
        return None;
    }
    match ctx.theme {
        EInkTheme::FlapBoard => Some(flap(ctx)),
        EInkTheme::Terminal => Some(terminal(ctx)),
        EInkTheme::Metro => Some(metro(ctx)),
        EInkTheme::Board => Some(task_board(ctx)),
        EInkTheme::Room => Some(room(ctx)),
        EInkTheme::Garden => Some(garden(ctx)),
        EInkTheme::Cockpit => Some(cockpit(ctx)),
        _ => None,
    }
}

// ---- shared ---------------------------------------------------------------------------------

fn open(bg: &str) -> String {
    let mut s = String::with_capacity(24_000);
    s.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" viewBox="0 0 800 480">"##);
    kit::rect(&mut s, 0.0, 0.0, 800.0, 480.0, 0.0, bg);
    s
}

fn t(s: &mut String, x: f32, y: f32, f: &str, size: f32, w: u16, fill: &str, c: &str) {
    kit::text(s, x, y, TextStyle::new(f, size, w, fill), c);
}

fn tm(s: &mut String, x: f32, y: f32, f: &str, size: f32, w: u16, fill: &str, c: &str) {
    kit::text(s, x, y, TextStyle::new(f, size, w, fill).middle(), c);
}

fn tr(s: &mut String, x: f32, y: f32, f: &str, size: f32, w: u16, fill: &str, c: &str) {
    kit::text(s, x, y, TextStyle::new(f, size, w, fill).end(), c);
}

/// A line with round caps (metro lines, bars).
fn rline(s: &mut String, x1: f32, y1: f32, x2: f32, y2: f32, stroke: &str, sw: f32) {
    let _ = write!(
        s,
        r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{stroke}" stroke-width="{sw}" stroke-linecap="round"/>"##
    );
}

/// Line number of an agent on the metro map (also its colour slot).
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

fn rank(l: Lane) -> u8 {
    match l {
        Lane::NeedsYou => 0,
        Lane::Failed => 1,
        Lane::Running => 2,
        Lane::Fresh => 3,
        Lane::Seen => 4,
    }
}

fn ordered<'a>(ctx: &'a RenderContext) -> Vec<Job<'a>> {
    let mut jobs = board(ctx).jobs;
    jobs.sort_by(|a, b| rank(a.lane).cmp(&rank(b.lane)).then(b.t.updated_at.cmp(&a.t.updated_at)));
    jobs
}

/// Latest sentence, else the legacy detail, else the title (same as Scene.Job.headline()).
fn headline<'a>(j: &'a Job) -> &'a str {
    let say = j.t.headline.trim();
    if !say.is_empty() {
        return say;
    }
    let d = j.detail();
    if !d.is_empty() {
        d
    } else {
        j.title()
    }
}

fn mins(secs: i64) -> String {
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

fn quota_pct(q: &ProviderQuota) -> f32 {
    q.primary.as_ref().or(q.secondary.as_ref()).map(|w| w.remaining_percent).unwrap_or(0.0)
}

fn agent_color(agent: &str) -> &'static str {
    let a = agent.to_lowercase();
    if a.contains("claude") {
        "#D97757"
    } else if a.contains("codex") {
        "#3E7BF6"
    } else if a.contains("antigravity") || a.contains("gemini") {
        "#1FA67A"
    } else if a.contains("cindy") {
        "#8B5CF6"
    } else {
        "#3A9BF0"
    }
}

fn hash(s: &str) -> u32 {
    // Java's String.hashCode, so flight numbers match the speaker.
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32)) as u32
}

// ---- 翻牌屏 --------------------------------------------------------------------------------

const F_BG: &str = "#0B0D10";
const F_TOP: &str = "#262A31";
const F_BOTTOM: &str = "#1C1F25";
const F_GLYPH: &str = "#F3EFE4";
const F_MUTED: &str = "#7D8696";
const F_RULE: &str = "#1B1F25";
const F_AMBER: &str = "#FFB020";
const F_GREEN: &str = "#39D98A";
const F_CYAN: &str = "#4CC9F0";
const F_RED: &str = "#FF5A5F";
const F_GREY: &str = "#8A93A3";
const F_OFF: &str = "#2A2F37";

fn flight(j: &Job) -> String {
    let a = j.t.agent.to_lowercase();
    let code = if a.contains("codex") {
        "CX".to_string()
    } else if a.contains("claude") {
        "CC".into()
    } else if a.contains("cindy") {
        "CD".into()
    } else if a.contains("antigravity") || a.contains("gemini") {
        "AG".into()
    } else if a.contains("workbuddy") {
        "WB".into()
    } else {
        let up: String = j.t.agent.chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase() + "XX";
        up[..2].to_string()
    };
    let h = hash(&j.t.id) as i32;
    format!("{code} {}", 1000 + (h % 9000).abs())
}

fn flap_word(j: &Job) -> (&'static str, &'static str) {
    match j.lane {
        Lane::NeedsYou => ("请确认", F_AMBER),
        Lane::Failed => ("延误", F_RED),
        Lane::Running => ("登机中", F_GREEN),
        Lane::Fresh => ("已到达", F_CYAN),
        Lane::Seen => {
            if j.t.status == AgentStatus::Error {
                ("取消", F_GREY)
            } else {
                ("已到达", F_GREY)
            }
        }
    }
}

fn tile(s: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let r = (w * 0.16).min(4.0);
    kit::rect(s, x, y, w, h, r, F_BOTTOM);
    let _ = write!(s, r##"<path d="M{x0} {hy} V{ry} Q{x0} {y} {rx} {y} H{rx2} Q{x1} {y} {x1} {ry} V{hy} Z" fill="{F_TOP}"/>"##,
        x0 = x, x1 = x + w, y = y, hy = y + h / 2.0, ry = y + r, rx = x + r, rx2 = x + w - r);
    kit::rect(s, x, y + h / 2.0 - 0.75, w, 1.5, 0.0, "#07080A");
}

fn tiles(s: &mut String, x: f32, y: f32, w: f32, h: f32, step: f32, n: usize, text: &str, f: &str, size: f32, fill: &str) {
    let chars: Vec<char> = text.chars().collect();
    for i in 0..n {
        let tx = x + i as f32 * step;
        tile(s, tx, y, w, h);
        let ch = if i == n - 1 && chars.len() > n {
            "…".to_string()
        } else {
            chars.get(i).map(|c| c.to_string()).unwrap_or_default()
        };
        if !ch.trim().is_empty() {
            tm(s, tx + w / 2.0, y + h / 2.0 + size * 0.36, f, size, 700, fill, &ch);
        }
    }
}

fn flap(ctx: &RenderContext) -> String {
    let mut s = open(F_BG);
    let jobs = ordered(ctx);
    let hero = jobs.first();
    // Header
    let _ = write!(s, r##"<g transform="translate(30 36) scale(1.05)" fill="{F_AMBER}"><path d="M0 -2H14Q20 -1.5 22 0Q20 1.5 14 2H0Z M6 -1.5L1 -13H4L12 -1.5Z M6 1.5L1 13H4L12 1.5Z M0.5 -1.5L-3 -6H-1L3 -1.5Z M0.5 1.5L-3 6H-1L3 1.5Z"/></g>"##);
    t(&mut s, 64.0, 45.0, SANS, 26.0, 700, F_GLYPH, "出发");
    kit::text(&mut s, 126.0, 44.0, TextStyle::new(SANS, 13.0, 500, F_AMBER).spacing(3.9), "DEPARTURES");
    kit::rect(&mut s, 16.0, 66.0, 768.0, 1.5, 0.0, F_RULE);
    // Clock tiles
    let clock = hhmm(ctx.now_ts).replace(':', "");
    let mut cx = 776.0 - (34.0 * 4.0 + 4.0 * 2.0 + 16.0);
    for (i, ch) in clock.chars().enumerate() {
        tile(&mut s, cx, 10.0, 34.0, 46.0);
        tm(&mut s, cx + 17.0, 33.0 + 34.0 * 0.36, MONO, 34.0, 700, F_GLYPH, &ch.to_string());
        cx += 34.0 + if i == 1 { 20.0 } else { 4.0 };
    }
    let colon_x = 776.0 - (34.0 * 4.0 + 4.0 * 2.0 + 16.0) + 34.0 * 2.0 + 4.0 + 10.0;
    kit::circle(&mut s, colon_x, 26.0, 3.0, F_GLYPH);
    kit::circle(&mut s, colon_x, 44.0, 3.0, F_GLYPH);
    // Hero
    let (word, color, fl, dest, meta) = match hero {
        Some(j) => {
            let (w, c) = flap_word(j);
            let run = match j.lane {
                Lane::Running => format!("已飞 {}", mins(ctx.now_ts - j.t.started_at)),
                Lane::NeedsYou => format!("等你 {}", mins(ctx.now_ts - j.t.updated_at)),
                _ => format!("{} 到达", hhmm(j.t.finished_at.unwrap_or(j.t.updated_at))),
            };
            (w, c, flight(j), headline(j).to_string(), format!("起飞 {} · {}", hhmm(j.t.started_at), run))
        }
        None => ("准时", F_GREY, "—".to_string(), "暂无航班 · 一切安静".to_string(), "一切正常".to_string()),
    };
    tiles(&mut s, 28.0, 86.0, 64.0, 78.0, 70.0, 3, word, SANS, 46.0, color);
    kit::circle(&mut s, 234.0, 182.0, 10.0, &format!("{color}40"));
    kit::circle(&mut s, 234.0, 182.0, 5.0, color);
    let tx = 256.0;
    kit::text(&mut s, tx, 112.0, TextStyle::new(MONO, 24.0, 700, F_AMBER).spacing(1.4), &fl);
    let lines = kit::wrap(&dest, 23.0, 784.0 - tx - 12.0, 2);
    let mut ly = 146.0;
    for l in &lines {
        t(&mut s, tx, ly, SANS, 23.0, 700, F_GLYPH, l);
        ly += 30.0;
    }
    t(&mut s, tx, if lines.len() > 1 { 196.0 } else { 172.0 }, SANS, 14.0, 500, F_MUTED, &kit::fit(&meta, 14.0, 500.0));
    kit::rect(&mut s, 16.0, 206.0, 768.0, 1.5, 0.0, F_RULE);
    for (x, label) in [(24.0, "航班 FLIGHT"), (146.0, "目的地 DESTINATION"), (550.0, "时间"), (652.0, "状态 STATUS")] {
        kit::text(&mut s, x, 226.0, TextStyle::new(SANS, 12.0, 500, F_MUTED).spacing(1.4), label);
    }
    for row in 0..4 {
        let y = 238.0 + row as f32 * 44.0;
        let j = jobs.get(row + 1);
        let (fl, dest, time, (word, col)) = match j {
            Some(j) => (flight(j).replace(' ', ""), headline(j).to_string(), hhmm(j.t.started_at), flap_word(j)),
            None => (String::new(), String::new(), String::new(), ("", F_GLYPH)),
        };
        tiles(&mut s, 24.0, y, 17.0, 34.0, 19.0, 6, &fl, MONO, 20.0, F_GLYPH);
        tiles(&mut s, 146.0, y, 22.5, 34.0, 24.5, 16, &dest, SANS, 18.0, F_GLYPH);
        tiles(&mut s, 550.0, y, 15.5, 34.0, 17.0, 5, &time, MONO, 18.0, F_GLYPH);
        tiles(&mut s, 652.0, y, 28.0, 34.0, 30.0, 3, word, SANS, 18.0, col);
        if j.is_some() {
            kit::circle(&mut s, 762.0, y + 15.0, 11.0, &format!("{col}40"));
            kit::circle(&mut s, 762.0, y + 15.0, 5.5, col);
        } else {
            kit::circle(&mut s, 762.0, y + 15.0, 7.0, F_OFF);
        }
    }
    // Fuel
    kit::rect(&mut s, 16.0, 416.0, 768.0, 1.5, 0.0, F_RULE);
    kit::text(&mut s, 24.0, 450.0, TextStyle::new(SANS, 12.0, 500, F_MUTED).spacing(1.4), "燃油 FUEL");
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        t(&mut s, 120.0, 450.0, SANS, 14.0, 500, F_MUTED, "暂无额度数据");
    }
    let x0 = 112.0;
    let w = (784.0 - x0) / qs.len().max(1) as f32;
    for (i, q) in qs.iter().enumerate() {
        let pct = quota_pct(q);
        let bx = x0 + i as f32 * w;
        t(&mut s, bx, 450.0, SANS, 14.0, 700, F_GLYPH, &kit::fit(&q.name, 14.0, w - 132.0));
        let col = if pct <= 10.0 { F_RED } else if pct <= 30.0 { F_AMBER } else { F_GREEN };
        let lit = (pct / 10.0).round() as usize;
        let sx = bx + w - 124.0;
        for k in 0..10 {
            kit::rect(&mut s, sx + k as f32 * 8.0, 437.0, 5.5, 18.0, 1.5, if k < lit { col } else { F_OFF });
        }
        tr(&mut s, bx + w - 6.0, 451.0, MONO, 14.0, 700, col, &format!("{}%", pct.round() as i32));
    }
    s.push_str("</svg>");
    s
}

// ---- 终端 ----------------------------------------------------------------------------------

const T_BG: &str = "#0F1117";
const T_CHROME: &str = "#161925";
const T_PANE: &str = "#13151E";
const T_TAB: &str = "#1E2230";
const T_LINE: &str = "#232737";
const T_TEXT: &str = "#C8D3F5";
const T_DIM: &str = "#6B7394";
const T_BLUE: &str = "#7AA2F7";
const T_GREEN: &str = "#9ECE6A";
const T_YELLOW: &str = "#E0AF68";
const T_RED: &str = "#F7768E";
const T_MAGENTA: &str = "#BB9AF7";
const T_INK: &str = "#15161E";

fn t_color(j: Option<&Job>) -> &'static str {
    match j.map(|j| j.lane) {
        None => T_DIM,
        Some(Lane::NeedsYou) => T_YELLOW,
        Some(Lane::Failed) => T_RED,
        Some(Lane::Running) => T_BLUE,
        Some(_) if j.map(|j| j.t.status) == Some(AgentStatus::Error) => T_RED,
        Some(_) => T_GREEN,
    }
}

fn t_mode(j: Option<&Job>) -> &'static str {
    match j.map(|j| j.lane) {
        None => "IDLE",
        Some(Lane::NeedsYou) => "WAIT",
        Some(Lane::Failed) => "ERR",
        Some(Lane::Running) => "RUN",
        Some(_) if j.map(|j| j.t.status) == Some(AgentStatus::Error) => "ERR",
        Some(_) => "DONE",
    }
}

fn terminal(ctx: &RenderContext) -> String {
    let mut s = open(T_BG);
    let jobs = ordered(ctx);
    let focus = jobs.first();
    // Chrome
    kit::rect(&mut s, 0.0, 0.0, 800.0, 36.0, 0.0, T_CHROME);
    for (i, c) in ["#FF5F57", "#FEBC2E", "#28C840"].iter().enumerate() {
        kit::circle(&mut s, 22.0 + i as f32 * 20.0, 18.0, 6.0, c);
    }
    let ws = focus.map(|j| j.t.workspace.trim()).filter(|w| !w.is_empty() && *w != "-").unwrap_or("lx04");
    tm(&mut s, 400.0, 23.0, MONO, 13.0, 400, T_DIM, &format!("agent@lx04 — ~/{ws}"));
    tr(&mut s, 784.0, 23.0, MONO, 13.0, 400, T_DIM, &hhmm(ctx.now_ts));
    // Tabs
    kit::rect(&mut s, 0.0, 36.0, 800.0, 38.0, 0.0, T_PANE);
    let n = jobs.len().clamp(1, 4);
    let tw = 190.0f32.min((800.0 - 24.0) / n as f32);
    for i in 0..n {
        let x = 12.0 + i as f32 * (tw + 4.0);
        let j = jobs.get(i);
        if i == 0 {
            kit::rect(&mut s, x, 40.0, tw, 42.0, 8.0, T_TAB);
            kit::rect(&mut s, x + 8.0, 40.0, tw - 16.0, 2.5, 0.0, t_color(j));
        }
        kit::circle(&mut s, x + 16.0, 56.0, 4.5, t_color(j));
        let label = j.map(|j| {
            let w = j.t.workspace.trim();
            if w.is_empty() || w == "-" { j.t.agent.to_lowercase() } else { format!("{} · {}", j.t.agent.to_lowercase(), w) }
        }).unwrap_or_else(|| "~".into());
        t(&mut s, x + 28.0, 60.5, MONO, 13.0, if i == 0 { 700 } else { 400 }, if i == 0 { T_TEXT } else { T_DIM },
            &kit::fit(&label, 13.0, tw - 38.0));
    }
    // Prompt
    let (x, mut y) = (20.0, 108.0);
    let agent = focus.map(|j| j.t.agent.to_lowercase()).unwrap_or_else(|| "lx04".into());
    let aw = kit::width(&agent, 13.0) + 20.0;
    kit::rect(&mut s, x, y - 17.0, aw, 23.0, 5.0, focus.map(|j| agent_color(&j.t.agent)).unwrap_or(T_DIM));
    t(&mut s, x + 10.0, y - 1.0, MONO, 13.0, 700, T_INK, &agent);
    let wsl = if ws == "lx04" { "~".to_string() } else { format!("~/{ws}") };
    let ww = kit::width(&wsl, 13.0) + 20.0;
    kit::rect(&mut s, x + aw + 6.0, y - 17.0, ww, 23.0, 5.0, T_LINE);
    t(&mut s, x + aw + 16.0, y - 1.0, MONO, 13.0, 400, T_TEXT, &wsl);
    t(&mut s, x + aw + ww + 16.0, y, MONO, 16.0, 700, T_GREEN, "❯");
    t(&mut s, x + aw + ww + 34.0, y - 1.0, MONO, 14.0, 400, T_DIM, if focus.is_some() { "agent watch" } else { "status" });
    // Output
    y += 40.0;
    let out = focus.map(|j| headline(j).to_string()).unwrap_or_else(|| "一切安静。没有正在运行的任务。".into());
    let lines = kit::wrap(&out, 20.0, 488.0, 4);
    let mut last_end = x;
    for l in &lines {
        t(&mut s, x, y, MONO, 20.0, 700, T_TEXT, l);
        last_end = x + kit::width(l, 20.0) + 3.0;
        y += 30.0;
    }
    kit::rect(&mut s, last_end, y - 30.0 - 19.0, 11.0, 23.0, 0.0, "#C8D3F5D9");
    y += 14.0;
    if let Some(j) = focus {
        let col = t_color(Some(j));
        let act = j.t.action.trim();
        let (sym, line) = match j.lane {
            Lane::Running => ("⠋", format!("{}  · {}", if act.is_empty() { "思考中" } else { act }, mins(ctx.now_ts - j.t.started_at))),
            Lane::NeedsYou => ("?", format!("等你确认 · 已等 {}", mins(ctx.now_ts - j.t.updated_at))),
            Lane::Failed => ("✗", format!("出错了 · {}", hhmm(j.t.finished_at.unwrap_or(j.t.updated_at)))),
            _ => ("✓", format!("完成 · 用了 {}", mins(j.t.finished_at.unwrap_or(j.t.updated_at) - j.t.started_at))),
        };
        t(&mut s, x, y, MONO, 19.0, 700, if j.lane == Lane::Running { "#7DCFFF" } else { col }, sym);
        t(&mut s, x + 26.0, y, MONO, 17.0, 400, col, &kit::fit(&line, 17.0, 466.0));
        y += 34.0;
        if let Some(st) = j.t.steps.as_ref().filter(|st| st.total >= 2) {
            let done = st.done.min(st.total);
            let lit = (20.0 * done as f32 / st.total as f32).round() as usize;
            t(&mut s, x, y, MONO, 16.0, 700, T_MAGENTA, "[");
            for k in 0..20 {
                kit::rect(&mut s, x + 12.0 + k as f32 * 10.0, y - 13.0, 7.0, 14.0, 0.0, if k < lit { T_MAGENTA } else { T_LINE });
            }
            t(&mut s, x + 214.0, y, MONO, 16.0, 700, T_MAGENTA, "]");
            let cur = st.current.trim();
            let label = if cur.is_empty() { format!("{done}/{}", st.total) } else { format!("{done}/{} {cur}", st.total) };
            t(&mut s, x + 232.0, y, MONO, 15.0, 400, T_TEXT, &kit::fit(&label, 15.0, 270.0));
            y += 32.0;
        }
        let title = j.t.title.trim();
        if !title.is_empty() && title != headline(j) {
            t(&mut s, x, (y + 4.0).min(430.0), MONO, 13.0, 400, T_DIM, &kit::fit(&format!("# {title}"), 13.0, 488.0));
        }
    }
    // Side pane
    let (sl, st, sr) = (536.0, 82.0, 788.0);
    kit::rect(&mut s, sl, st, sr - sl, 358.0, 12.0, T_PANE);
    kit::text(&mut s, sl + 14.0, st + 22.0, TextStyle::new(MONO, 11.0, 700, T_DIM).spacing(1.3), "PROCESSES");
    tr(&mut s, sr - 14.0, st + 22.0, MONO, 11.0, 700, T_DIM, &format!("{} total", jobs.len()));
    for (i, j) in jobs.iter().skip(1).take(3).enumerate() {
        let y = st + 36.0 + i as f32 * 40.0;
        let col = t_color(Some(j));
        let m = t_mode(Some(j));
        let mw = kit::width(m, 11.0) + 12.0;
        kit::rect(&mut s, sl + 12.0, y + 9.0, mw, 18.0, 4.0, &format!("{col}29"));
        t(&mut s, sl + 18.0, y + 22.0, MONO, 11.0, 700, col, m);
        let name = j.t.agent.to_lowercase();
        t(&mut s, sl + 20.0 + mw, y + 23.0, MONO, 13.0, 700, T_TEXT, &kit::fit(&name, 13.0, 80.0));
        let nx = sl + 28.0 + mw + kit::width(&name, 13.0).min(80.0);
        t(&mut s, nx, y + 23.0, SANS, 13.0, 400, T_DIM, &kit::fit(headline(j), 13.0, sr - nx - 14.0));
    }
    if jobs.len() <= 1 {
        t(&mut s, sl + 14.0, st + 56.0, MONO, 13.0, 400, T_DIM, "no other sessions");
    }
    let qy = st + 214.0;
    kit::rect(&mut s, sl + 12.0, qy - 20.0, sr - sl - 24.0, 1.0, 0.0, T_LINE);
    kit::text(&mut s, sl + 14.0, qy, TextStyle::new(MONO, 11.0, 700, T_DIM).spacing(1.3), "QUOTA");
    for (i, q) in ctx.active_quotas.iter().take(4).enumerate() {
        let pct = quota_pct(q);
        let y = qy + 26.0 + i as f32 * 30.0;
        t(&mut s, sl + 14.0, y, MONO, 12.0, 700, T_TEXT, &kit::fit(&q.name, 12.0, 76.0));
        let col = if pct <= 10.0 { T_RED } else if pct <= 30.0 { T_YELLOW } else { T_GREEN };
        let lit = (pct / 100.0 * 14.0).round() as usize;
        for k in 0..14 {
            kit::rect(&mut s, sl + 94.0 + k as f32 * 7.5, y - 11.0, 5.5, 12.0, 0.0, if k < lit { col } else { T_LINE });
        }
        tr(&mut s, sr - 14.0, y, MONO, 12.0, 700, col, &format!("{}%", pct.round() as i32));
    }
    // Status line
    kit::rect(&mut s, 0.0, 446.0, 800.0, 34.0, 0.0, T_CHROME);
    let m = t_mode(focus);
    let mw = kit::width(m, 14.0) + 28.0;
    kit::rect(&mut s, 0.0, 446.0, mw, 34.0, 0.0, t_color(focus));
    t(&mut s, 14.0, 468.0, MONO, 14.0, 700, T_INK, m);
    let running = jobs.iter().filter(|j| j.lane == Lane::Running).count();
    t(&mut s, mw + 14.0, 468.0, MONO, 13.0, 400, T_DIM, &format!("{} sessions · {running} running", jobs.len()));
    let rw = kit::width(" LX04 ", 13.0) + 16.0;
    kit::rect(&mut s, 800.0 - rw, 446.0, rw, 34.0, 0.0, T_MAGENTA);
    t(&mut s, 800.0 - rw + 8.0, 468.0, MONO, 13.0, 700, T_INK, " LX04 ");
    s.push_str("</svg>");
    s
}

// ---- 任务看板 ------------------------------------------------------------------------------

const B_AMBER: &str = "#F5A524";
const B_RED: &str = "#F0524F";
const B_BLUE: &str = "#3A8DFF";
const B_GREEN: &str = "#2FBF71";

/// Same layout as BoardPage.java: 需要你 / 进行中 / 已完成, four cards a column, quotas below.
fn task_board(ctx: &RenderContext) -> String {
    let (bg, col_bg, card, ink, muted, line) = ("#F3F4F7", "#E8EBF0", "#FFFFFF", "#1B2230", "#8A93A3", "#DCE0E7");
    let mut s = open(bg);
    let b = board(ctx);
    let jobs = ordered(ctx);
    t(&mut s, 22.0, 38.0, SANS, 22.0, 700, ink, "任务看板");
    let sub = if jobs.is_empty() {
        format!("现在没有任务 · 今天完成了 {} 件", b.done_today)
    } else {
        format!("{} 个任务 · 今天完成 {} 件", jobs.len(), b.done_today)
    };
    t(&mut s, 124.0, 37.0, SANS, 14.0, 500, muted, &sub);
    tr(&mut s, 780.0, 39.0, SANS, 24.0, 700, ink, &hhmm(ctx.now_ts));

    let column = |j: &Job| match j.lane {
        Lane::NeedsYou | Lane::Failed => 0usize,
        Lane::Running => 1,
        _ => 2,
    };
    let names = ["需要你", "进行中", "已完成"];
    let colors = [B_AMBER, B_BLUE, B_GREEN];
    let empty = ["没有要你处理的事", "没有在跑的任务", "还没有完成的任务"];
    for c in 0..3 {
        let x = 16.0 + c as f32 * 260.0;
        kit::rect(&mut s, x, 58.0, 248.0, 362.0, 18.0, col_bg);
        kit::circle(&mut s, x + 21.0, 79.0, 5.0, colors[c]);
        t(&mut s, x + 34.0, 85.0, SANS, 16.0, 700, ink, names[c]);
        let in_col: Vec<&Job> = jobs.iter().filter(|j| column(j) == c).collect();
        if in_col.is_empty() {
            let _ = write!(
                s,
                r##"<rect x="{:.1}" y="98" width="232" height="74" rx="12" fill="none" stroke="{line}" stroke-width="1.5" stroke-dasharray="6 6"/>"##,
                x + 8.0
            );
            tm(&mut s, x + 124.0, 140.0, SANS, 14.0, 500, muted, empty[c]);
            continue;
        }
        let n = in_col.len().to_string();
        let tw = (kit::width(&n, 13.0) + 14.0).max(22.0);
        kit::rect(&mut s, x + 234.0 - tw, 68.0, tw, 22.0, 11.0, if c == 0 { B_AMBER } else { bg });
        tm(&mut s, x + 234.0 - tw / 2.0, 83.5, SANS, 13.0, 700, if c == 0 { "#FFFFFF" } else { ink }, &n);
        let shown = if in_col.len() > 4 { 3 } else { in_col.len() };
        for (k, j) in in_col.iter().take(shown).enumerate() {
            board_card(&mut s, ctx.now_ts, j, x + 8.0, 98.0 + k as f32 * 82.0, (card, col_bg, ink, muted, line));
        }
        if in_col.len() > 4 {
            let y = 98.0 + 3.0 * 82.0;
            kit::rect(&mut s, x + 8.0, y, 232.0, 74.0, 12.0, card);
            kit::rect_stroke(&mut s, x + 8.0, y, 232.0, 74.0, 12.0, line, 1.5);
            tm(&mut s, x + 124.0, y + 42.0, SANS, 15.0, 700, muted, &format!("还有 {} 个 · 点开看", in_col.len() - 3));
        }
    }
    // Quotas
    if ctx.active_quotas.is_empty() {
        t(&mut s, 24.0, 455.0, SANS, 13.0, 500, muted, "暂无额度数据");
    } else {
        let n = ctx.active_quotas.len().min(3);
        let w = (768.0 - (n as f32 - 1.0) * 16.0) / n as f32;
        for (i, q) in ctx.active_quotas.iter().take(n).enumerate() {
            let pct = quota_pct(q);
            let x = 16.0 + i as f32 * (w + 16.0);
            let col = if pct <= 10.0 { B_RED } else if pct <= 30.0 { B_AMBER } else { B_GREEN };
            t(&mut s, x + 4.0, 446.0, SANS, 13.0, 700, ink, &kit::fit(&q.name, 13.0, w - 60.0));
            tr(&mut s, x + w - 4.0, 446.0, SANS, 13.0, 700, col, &format!("{}%", pct.round()));
            kit::rect(&mut s, x + 4.0, 455.0, w - 8.0, 8.0, 4.0, col_bg);
            kit::rect(&mut s, x + 4.0, 455.0, ((w - 8.0) * (pct / 100.0).min(1.0)).max(8.0), 8.0, 4.0, col);
        }
    }
    s.push_str("</svg>");
    s
}

fn board_card(s: &mut String, now: i64, j: &Job, x: f32, y: f32, k: (&str, &str, &str, &str, &str)) {
    let (card, track, ink, muted, line) = k;
    let lc = match j.lane {
        Lane::NeedsYou => B_AMBER,
        Lane::Failed => B_RED,
        Lane::Running => B_BLUE,
        Lane::Fresh => B_GREEN,
        Lane::Seen => "#9AA3B2",
    };
    let op = if j.lane == Lane::Seen { 0.62 } else { 1.0 };
    let _ = write!(s, r##"<g opacity="{op}">"##);
    kit::rect(s, x, y, 232.0, 74.0, 12.0, card);
    kit::rect_stroke(s, x, y, 232.0, 74.0, 12.0, line, 1.0);
    let _ = write!(s, r##"<clipPath id="bc{:.0}{:.0}"><rect x="{x:.1}" y="{y:.1}" width="5" height="74"/></clipPath>"##, x, y);
    let _ = write!(s, r##"<rect x="{x:.1}" y="{y:.1}" width="232" height="74" rx="12" fill="{lc}" clip-path="url(#bc{:.0}{:.0})"/>"##, x, y);
    kit::circle(s, x + 18.0, y + 17.0, 4.5, agent_color(&j.t.agent));
    let end = j.t.finished_at.unwrap_or(j.t.updated_at);
    let meta = match j.lane {
        Lane::NeedsYou => format!("等你 {}", mins(now - j.t.updated_at)),
        Lane::Failed => format!("出错 {}", hhmm(end)),
        Lane::Running => match j.t.steps.as_ref().filter(|st| st.total > 0) {
            Some(st) => format!("第 {}/{} 步", (st.done + 1).min(st.total), st.total),
            None => format!("已 {}", mins(now - j.t.started_at)),
        },
        Lane::Fresh => format!("新 · 完成 {}", hhmm(end)),
        _ => format!("完成 {}", hhmm(end)),
    };
    let right = if j.lane == Lane::Running { x + 202.0 } else { x + 220.0 };
    let meta_col = if matches!(j.lane, Lane::NeedsYou | Lane::Failed | Lane::Fresh) { lc } else { muted };
    tr(s, right, y + 21.0, SANS, 12.0, 500, meta_col, &meta);
    let mw = kit::width(&meta, 12.0);
    t(s, x + 28.0, y + 21.0, SANS, 12.0, 500, muted, &kit::fit(&j.who(), 12.0, right - x - mw - 36.0));
    if j.lane == Lane::Running {
        kit::circle(s, x + 216.0, y + 17.0, 4.0, B_BLUE);
    }
    for (i, l) in kit::wrap(headline(j), 14.5, 206.0, 2).iter().enumerate() {
        t(s, x + 14.0, y + 43.0 + i as f32 * 19.0, SANS, 14.5, 700, ink, l);
    }
    if let (Lane::Running, Some(st)) = (j.lane, j.t.steps.as_ref().filter(|st| st.total > 0)) {
        let p = (st.done as f32 / st.total as f32).min(1.0);
        kit::rect(s, x + 14.0, y + 67.0, 204.0, 3.0, 1.5, track);
        kit::rect(s, x + 14.0, y + 67.0, (204.0 * p).max(3.0), 3.0, 1.5, B_BLUE);
    }
    s.push_str("</g>");
}

// ---- 伙伴小屋 ------------------------------------------------------------------------------

/// The room as RoomPage.java draws it in daytime (no buddy: the speaker animates its own).
fn room(ctx: &RenderContext) -> String {
    let mut s = open("#F6EADB");
    let jobs = ordered(ctx);
    let top = jobs.first();
    let lane = top.map(|j| j.lane);
    let _ = write!(
        s,
        r##"<defs><linearGradient id="wall" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F6EADB"/><stop offset="1" stop-color="#EAD9C6"/></linearGradient>
<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8FCBF2"/><stop offset="1" stop-color="#D9F0FF"/></linearGradient></defs>
<rect width="800" height="340" fill="url(#wall)"/><rect y="340" width="800" height="140" fill="#DDB68C"/>
<rect y="332" width="800" height="8" fill="#CEBDAA"/>"##
    );
    for i in 0..4 {
        kit::rect(&mut s, 0.0, 370.0 + i as f32 * 30.0, 800.0, 1.5, 0.0, "#C99C6E");
    }
    // Window
    kit::rect(&mut s, 192.0, 44.0, 176.0, 176.0, 10.0, "#FFFFFF");
    s.push_str(r##"<rect x="200" y="52" width="160" height="160" fill="url(#sky)"/>"##);
    kit::circle(&mut s, 248.0, 98.0, 18.0, "#FFE17A");
    for (x, y, k) in [(304.0f32, 116.0f32, 1.0f32), (258.0, 180.0, 0.75)] {
        let _ = write!(s, r##"<g fill="#FFFFFF" opacity="0.9"><circle cx="{x}" cy="{y}" r="{}"/><circle cx="{}" cy="{}" r="{}"/><circle cx="{}" cy="{y}" r="{}"/></g>"##,
            14.0 * k, x + 16.0 * k, y - 6.0 * k, 16.0 * k, x + 32.0 * k, 12.0 * k);
    }
    kit::rect(&mut s, 277.0, 52.0, 6.0, 160.0, 0.0, "#FFFFFF");
    kit::rect(&mut s, 200.0, 129.0, 160.0, 6.0, 0.0, "#FFFFFF");
    kit::rect(&mut s, 184.0, 218.0, 192.0, 8.0, 4.0, "#D7C6B4");
    // Door
    kit::rect(&mut s, 34.0, 106.0, 122.0, 234.0, 8.0, "#B9825A");
    if lane == Some(Lane::NeedsYou) {
        kit::rect(&mut s, 40.0, 112.0, 110.0, 228.0, 0.0, "#3A3040");
        kit::rect(&mut s, 76.0, 252.0, 52.0, 88.0, 18.0, "#4C7DD9");
        kit::circle(&mut s, 102.0, 228.0, 20.0, "#F2C7A5");
        kit::rect(&mut s, 80.0, 206.0, 44.0, 16.0, 8.0, "#F5A524");
        kit::rect(&mut s, 100.0, 256.0, 72.0, 40.0, 6.0, "#FFFFFF");
        kit::rect_stroke(&mut s, 100.0, 256.0, 72.0, 40.0, 6.0, "#F5A524", 2.0);
        tm(&mut s, 136.0, 281.0, SANS, 15.0, 700, "#B06A00", "请确认");
    } else {
        kit::rect(&mut s, 40.0, 112.0, 110.0, 228.0, 0.0, "#D69C6E");
        kit::rect(&mut s, 54.0, 128.0, 82.0, 80.0, 6.0, "#C58A5E");
        kit::rect(&mut s, 54.0, 228.0, 82.0, 94.0, 6.0, "#C58A5E");
        kit::circle(&mut s, 132.0, 224.0, 5.0, "#F2C14E");
    }
    kit::circle(&mut s, 172.0, 142.0, 9.0, "#FFFFFF");
    kit::circle(&mut s, 172.0, 142.0, 4.5, if lane == Some(Lane::NeedsYou) { "#F5A524" } else { "#F2C14E" });
    // Clock
    let (h, m) = {
        let t = hhmm(ctx.now_ts);
        let mut p = t.split(':').map(|x| x.parse::<f32>().unwrap_or(0.0));
        (p.next().unwrap_or(0.0), p.next().unwrap_or(0.0))
    };
    kit::circle(&mut s, 450.0, 74.0, 34.0, "#FFFFFF");
    kit::ring(&mut s, 450.0, 74.0, 34.0, "#4A4458", 3.0);
    let ah = std::f32::consts::TAU * ((h % 12.0) + m / 60.0) / 12.0;
    let am = std::f32::consts::TAU * m / 60.0;
    rline(&mut s, 450.0, 74.0, 450.0 + ah.sin() * 15.0, 74.0 - ah.cos() * 15.0, "#2B2A33", 3.5);
    rline(&mut s, 450.0, 74.0, 450.0 + am.sin() * 23.0, 74.0 - am.cos() * 23.0, "#2B2A33", 2.5);
    kit::circle(&mut s, 450.0, 74.0, 3.0, "#F0524F");
    // Shelf + jars
    kit::rect(&mut s, 560.0, 112.0, 210.0, 8.0, 3.0, "#A66E4A");
    for (i, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let x = 600.0 + i as f32 * 66.0;
        let pct = quota_pct(q).clamp(0.0, 100.0);
        let col = if pct <= 10.0 { "#F0524F" } else if pct <= 30.0 { "#F5A524" } else { "#5BB8E8" };
        kit::rect(&mut s, x - 20.0, 56.0, 40.0, 56.0, 9.0, "#FFFFFF");
        let wh = (56.0 - 12.0) * pct / 100.0;
        kit::rect(&mut s, x - 17.0, 108.0 - wh, 34.0, wh + 1.0, 6.0, col);
        kit::rect_stroke(&mut s, x - 20.0, 56.0, 40.0, 56.0, 9.0, "#9C8F86", 2.0);
        kit::rect(&mut s, x - 16.0, 50.0, 32.0, 8.0, 2.0, "#C58A5E");
        tm(&mut s, x, 80.0, SANS, 11.0, 700, "#2B2A33", &format!("{}%", pct.round()));
        tm(&mut s, x, 150.0, SANS, 11.0, 500, "#6E6576", &kit::fit(&q.name, 11.0, 64.0));
    }
    // Rug, desk, monitor
    let _ = write!(s, r##"<ellipse cx="355" cy="425" rx="93" ry="21" fill="#E8A6A1"/><ellipse cx="355" cy="425" rx="77" ry="14" fill="#F2BDB8"/>"##);
    kit::rect(&mut s, 466.0, 308.0, 10.0, 94.0, 0.0, "#8A5A3C");
    kit::rect(&mut s, 718.0, 308.0, 10.0, 94.0, 0.0, "#8A5A3C");
    kit::rect(&mut s, 452.0, 296.0, 290.0, 12.0, 5.0, "#A66E4A");
    kit::rect(&mut s, 646.0, 308.0, 68.0, 40.0, 4.0, "#946140");
    kit::rect(&mut s, 605.0, 284.0, 16.0, 12.0, 0.0, "#3C3F4A");
    kit::rect(&mut s, 508.0, 168.0, 210.0, 116.0, 10.0, "#2A2D36");
    let (scr, txt) = match top {
        Some(j) if j.lane == Lane::Running => ("#14233A", headline(j).to_string()),
        Some(j) if j.lane == Lane::Failed => ("#5A1E24", format!("! {}", headline(j))),
        _ => ("#1B1E26", "zZ".to_string()),
    };
    kit::rect(&mut s, 518.0, 178.0, 190.0, 92.0, 4.0, scr);
    for (i, l) in kit::wrap(&txt, 13.0, 170.0, 3).iter().enumerate() {
        t(&mut s, 528.0, 200.0 + i as f32 * 17.0, MONO, 13.0, 400, "#E6EDF5", l);
    }
    kit::rect(&mut s, 557.0, 289.0, 86.0, 6.0, 2.0, "#E9E6EF");
    kit::rect(&mut s, 464.0, 270.0, 22.0, 26.0, 4.0, "#FFFFFF");
    // Plant
    let _ = write!(s, r##"<g fill="#4FA36A"><ellipse cx="772" cy="300" rx="9" ry="46" transform="rotate(-30 772 360)"/><ellipse cx="772" cy="296" rx="9" ry="50"/><ellipse cx="772" cy="300" rx="9" ry="46" transform="rotate(30 772 360)"/></g><path d="M750 356 H794 L788 400 H756 Z" fill="#D2775A"/>"##);
    // Gift for the newest finished job
    if jobs.iter().any(|j| j.lane == Lane::Fresh) {
        kit::rect(&mut s, 174.0, 396.0, 68.0, 44.0, 6.0, "#E85D75");
        kit::rect(&mut s, 168.0, 384.0, 80.0, 16.0, 5.0, "#F07489");
        kit::rect(&mut s, 202.0, 384.0, 12.0, 56.0, 0.0, "#FFD166");
        kit::circle(&mut s, 198.0, 380.0, 8.0, "#FFD166");
        kit::circle(&mut s, 218.0, 380.0, 8.0, "#FFD166");
    }
    let cap = match top {
        Some(j) if j.lane == Lane::NeedsYou => format!("{} 在门口等你确认 · 点门看看", j.t.agent),
        Some(j) if j.lane == Lane::Failed => format!("{} 的电脑冒烟了 · 点屏幕看看", j.t.agent),
        Some(j) if j.lane == Lane::Running => format!("{} 正在干活", j.t.agent),
        Some(j) if j.lane == Lane::Fresh => format!("{} 送来一份礼物 · 点开就是收下", j.t.agent),
        _ => "小屋里很安静".into(),
    };
    tm(&mut s, 560.0, 470.0, SANS, 15.0, 700, "#4A3B33", &cap);
    s.push_str("</svg>");
    s
}

// ---- 任务花园 ------------------------------------------------------------------------------

/// GardenPage.java in daytime, plants at rest.
fn garden(ctx: &RenderContext) -> String {
    let mut s = open("#FFF7E6");
    let ground = 392.0f32;
    let _ = write!(
        s,
        r##"<defs><linearGradient id="gsky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#DDF3E8"/><stop offset="1" stop-color="#FFF7E6"/></linearGradient></defs>
<rect width="800" height="392" fill="url(#gsky)"/><circle cx="160" cy="552" r="260" fill="#CDE9CF"/><circle cx="640" cy="592" r="300" fill="#BFE2C3"/>
<circle cx="700" cy="120" r="40" fill="#FFE17A" opacity="0.33"/><circle cx="700" cy="120" r="24" fill="#FFE17A"/>
<rect y="392" width="800" height="88" fill="#9C6B4A"/><rect y="386" width="800" height="12" fill="#7BB86A"/>"##
    );
    let b = board(ctx);
    t(&mut s, 22.0, 40.0, SANS, 22.0, 700, "#2F3B33", "任务花园");
    let sub = if b.done_today > 0 { format!("今天开了 {} 朵花", b.done_today) } else { "今天还没开花，种子在土里".into() };
    t(&mut s, 22.0, 64.0, SANS, 14.0, 500, "#6B766E", &sub);
    let n = ctx.active_quotas.len().min(3);
    for (i, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let x = 790.0 - (n - i) as f32 * 76.0;
        let pct = quota_pct(q).clamp(0.0, 100.0);
        let col = if pct <= 10.0 { "#E5484D" } else if pct <= 30.0 { "#F5A524" } else { "#5BB8E8" };
        kit::rect(&mut s, x, 22.0, 44.0, 38.0, 8.0, "#9FB4C7");
        let wh = 32.0 * pct / 100.0;
        kit::rect(&mut s, x + 3.0, 57.0 - wh, 38.0, wh, 6.0, col);
        tm(&mut s, x + 22.0, 46.0, SANS, 11.0, 700, "#2F3B33", &format!("{}%", pct.round()));
        tm(&mut s, x + 22.0, 76.0, SANS, 10.0, 500, "#6B766E", &kit::fit(&q.name, 10.0, 70.0));
    }
    let jobs = ordered(ctx);
    let shown: Vec<&Job> = jobs.iter().take(6).collect();
    let cnt = shown.len();
    if cnt == 0 {
        tm(&mut s, 400.0, ground - 30.0, SANS, 17.0, 500, "#8A958C", "空花盆在等新任务发芽");
    }
    for (i, j) in shown.iter().enumerate() {
        let x = if cnt == 1 { 400.0 } else { 50.0 + 700.0 * (i as f32 + 0.5) / cnt as f32 };
        let base = ground - 44.0;
        let h = match j.lane {
            Lane::Fresh | Lane::Seen => 1.0,
            _ => j.t.steps.as_ref().filter(|st| st.total > 0)
                .map(|st| 0.25 + 0.65 * (st.done as f32 / st.total as f32).min(1.0))
                .unwrap_or(0.6),
        };
        let mut hgt = 40.0 + 190.0 * h;
        if j.lane == Lane::Seen {
            hgt *= 0.62;
        }
        let lean = match j.lane { Lane::NeedsYou => 26.0, Lane::Failed => -14.0, _ => 0.0 };
        let (tx, ty) = (x + lean, base - hgt + if j.lane == Lane::NeedsYou { 18.0 } else { 0.0 });
        let stem = if j.lane == Lane::Failed { "#B08A5A" } else { "#3C9455" };
        let _ = write!(s, r##"<path d="M{x:.1} {base:.1} Q{:.1} {:.1} {tx:.1} {ty:.1}" stroke="{stem}" stroke-width="5" fill="none" stroke-linecap="round"/>"##,
            x + lean * 0.2, base - hgt * 0.55);
        let pairs = (hgt / 48.0).round().max(1.0) as usize;
        for k in 0..pairs {
            let tt = (k as f32 + 1.0) / (pairs as f32 + 1.5);
            let (lx, ly) = (x + (tx - x) * tt * tt, base - (base - ty) * tt);
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let ang = side * if j.lane == Lane::Failed { 70.0 } else { 48.0 };
            let col = if j.lane == Lane::Failed { "#B08A5A" } else if k % 2 == 0 { "#55B86E" } else { "#3C9455" };
            let _ = write!(s, r##"<ellipse cx="15" cy="0" rx="15" ry="7" fill="{col}" transform="translate({lx:.1} {ly:.1}) rotate({ang})"/>"##);
        }
        let agent = agent_color(&j.t.agent);
        match j.lane {
            Lane::Fresh | Lane::Seen => {
                let size = if j.lane == Lane::Fresh { 22.0 } else { 14.0 };
                for k in 0..6 {
                    let a = std::f32::consts::TAU * k as f32 / 6.0;
                    let _ = write!(s, r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{agent}" opacity="0.85"/>"##,
                        tx + a.cos() * size * 0.8, ty + a.sin() * size * 0.8, size * 0.62);
                }
                kit::circle(&mut s, tx, ty, size * 0.5, "#FFD166");
            }
            Lane::Failed => kit::circle(&mut s, tx, ty + 4.0, 9.0, "#8A6A4A"),
            _ => {
                let _ = write!(s, r##"<ellipse cx="{tx:.1}" cy="{:.1}" rx="9" ry="11" fill="{agent}" opacity="0.7"/>"##, ty - 5.0);
            }
        }
        let top = ground - 36.0;
        let _ = write!(s, r##"<path d="M{:.1} {top:.1} H{:.1} L{:.1} {:.1} H{:.1} Z" fill="#D9785A"/>"##, x - 30.0, x + 30.0, x + 23.0, ground + 10.0, x - 23.0);
        kit::rect(&mut s, x - 34.0, top - 8.0, 68.0, 12.0, 4.0, "#E68C6E");
        tm(&mut s, x, ground + 34.0, SANS, 12.0, 700, "#2F3B33", &kit::fit(&j.t.agent, 12.0, 110.0));
        let (word, col) = match j.lane {
            Lane::Failed => ("枯萎了 · 点我", "#E5484D"),
            Lane::NeedsYou => ("口渴 · 等你确认", "#B06A00"),
            Lane::Fresh => ("开花了 · 点花收下", "#3FAE5C"),
            _ => ("", "#000"),
        };
        if !word.is_empty() {
            tm(&mut s, x, ground + 70.0, SANS, 11.0, 700, col, word);
        }
    }
    s.push_str("</svg>");
    s
}

// ---- 驾驶舱 --------------------------------------------------------------------------------

/// CockpitPage.java at rest.
fn cockpit(ctx: &RenderContext) -> String {
    let mut s = open("#16191F");
    let (face, bezel, tick, label) = ("#0C0E12", "#2C313B", "#C9D1DC", "#8A94A6");
    let b = board(ctx);
    kit::text(&mut s, 26.0, 36.0, TextStyle::new(SANS, 13.0, 700, "#FFB020").spacing(3.0), "驾驶舱 · COCKPIT");
    tr(&mut s, 774.0, 36.0, SANS, 13.0, 500, label, &format!("今日完成 {} 件", b.done_today));
    kit::rect(&mut s, 340.0, 12.0, 120.0, 38.0, 8.0, face);
    tm(&mut s, 400.0, 42.0, MONO, 28.0, 700, "#3DDC84", &hhmm(ctx.now_ts));
    let n = ctx.active_quotas.len().min(3);
    for (i, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let cx = if n == 1 { 400.0 } else if n == 2 { 260.0 + i as f32 * 280.0 } else { 140.0 + i as f32 * 260.0 };
        let (cy, r) = (180.0f32, 92.0f32);
        kit::circle(&mut s, cx, cy, r + 10.0, bezel);
        kit::circle(&mut s, cx, cy, r, face);
        let arc = |s: &mut String, a0: f32, a1: f32, col: &str| {
            let rr = r - 16.0;
            let (p0, p1) = (a0.to_radians(), a1.to_radians());
            let large = if a1 - a0 > 180.0 { 1 } else { 0 };
            let _ = write!(s, r##"<path d="M{:.1} {:.1} A{rr} {rr} 0 {large} 1 {:.1} {:.1}" stroke="{col}" stroke-width="8" fill="none"/>"##,
                cx + p0.cos() * rr, cy + p0.sin() * rr, cx + p1.cos() * rr, cy + p1.sin() * rr);
        };
        arc(&mut s, 135.0, 162.0, "#FF4D4F");
        arc(&mut s, 162.0, 216.0, "#FFB020");
        arc(&mut s, 216.0, 405.0, "#2A8A57");
        for k in 0..=20 {
            let a = (135.0 + 270.0 * k as f32 / 20.0).to_radians();
            let major = k % 5 == 0;
            let (r1, r2) = (r - 24.0, if major { r - 38.0 } else { r - 31.0 });
            rline(&mut s, cx + a.cos() * r1, cy + a.sin() * r1, cx + a.cos() * r2, cy + a.sin() * r2, tick, if major { 3.0 } else { 1.5 });
            if major {
                tm(&mut s, cx + a.cos() * (r - 50.0), cy + a.sin() * (r - 50.0) + 4.0, SANS, 11.0, 500, label, &(k * 5).to_string());
            }
        }
        let pct = quota_pct(q).clamp(0.0, 100.0);
        let a = (135.0 + 270.0 * pct / 100.0).to_radians();
        rline(&mut s, cx - a.cos() * 14.0, cy - a.sin() * 14.0, cx + a.cos() * (r - 22.0), cy + a.sin() * (r - 22.0), "#FF6A3D", 4.0);
        kit::circle(&mut s, cx, cy, 10.0, bezel);
        kit::circle(&mut s, cx, cy, 4.0, "#FF6A3D");
        tm(&mut s, cx, cy + 56.0, SANS, 13.0, 700, tick, &kit::fit(&q.name, 13.0, 110.0));
        let col = if pct <= 10.0 { "#FF4D4F" } else if pct <= 30.0 { "#FFB020" } else { "#3DDC84" };
        tm(&mut s, cx, cy + 80.0, MONO, 20.0, 700, col, &format!("{}%", pct.round()));
    }
    kit::rect(&mut s, 18.0, 300.0, 458.0, 168.0, 14.0, face);
    kit::rect(&mut s, 486.0, 300.0, 296.0, 168.0, 14.0, face);
    kit::text(&mut s, 30.0, 316.0, TextStyle::new(SANS, 11.0, 700, label).spacing(2.0), "AGENTS");
    kit::text(&mut s, 498.0, 316.0, TextStyle::new(SANS, 11.0, 700, label).spacing(2.0), "CONTROLS");
    let jobs = ordered(ctx);
    for i in 0..5 {
        let cx = 72.0 + i as f32 * 88.0;
        kit::circle(&mut s, cx, 360.0, 26.0, bezel);
        match jobs.get(i) {
            Some(j) => {
                let (col, word) = match j.lane {
                    Lane::NeedsYou => ("#FFB020", "等你确认"),
                    Lane::Failed => ("#FF4D4F", "出错"),
                    Lane::Running => ("#3DDC84", "运行中"),
                    Lane::Fresh => ("#4CC9F0", "刚完成"),
                    Lane::Seen => ("#3A404C", "已看过"),
                };
                kit::circle(&mut s, cx, 360.0, 20.0, col);
                tm(&mut s, cx, 408.0, SANS, 12.0, 700, tick, &kit::fit(&j.t.agent, 12.0, 80.0));
                tm(&mut s, cx, 426.0, SANS, 11.0, 500, col, word);
            }
            None => kit::circle(&mut s, cx, 360.0, 20.0, "#2A2F38"),
        }
    }
    // Controls
    kit::rect(&mut s, 515.0, 342.0, 40.0, 82.0, 20.0, bezel);
    kit::circle(&mut s, 535.0, 362.0, 17.0, "#3DDC84");
    kit::circle(&mut s, 635.0, 379.0, 34.0, "#3A3F49");
    kit::circle(&mut s, 635.0, 379.0, 26.0, "#30353F");
    kit::circle(&mut s, 741.0, 379.0, 38.0, bezel);
    kit::circle(&mut s, 741.0, 379.0, 30.0, "#D8343C");
    kit::rect_stroke(&mut s, 701.0, 339.0, 80.0, 80.0, 14.0, "#FFB020", 2.0);
    for (x, w) in [(535.0f32, "声音"), (635.0, "音量"), (741.0, "全部收下")] {
        tm(&mut s, x, 462.0, SANS, 11.0, 700, label, w);
    }
    s.push_str("</svg>");
    s
}

// ---- 地铁线路 ------------------------------------------------------------------------------

fn metro(ctx: &RenderContext) -> String {
    let (bg, surface, ink, muted, faint) = ("#F3F4F7", "#FFFFFF", "#1B2130", "#7C8597", "#E3E6EC");
    let mut s = open(bg);
    let jobs = ordered(ctx);
    let job = jobs.first();
    let line = job.map(|j| agent_color(&j.t.agent)).unwrap_or(muted);
    let no = job.map(|j| line_no(&j.t.agent)).unwrap_or(0);
    kit::circle(&mut s, 46.0, 44.0, 26.0, line);
    tm(&mut s, 46.0, 53.0, SANS, 26.0, 700, "#FFFFFF", &if no > 0 { no.to_string() } else { "–".into() });
    let name = job.map(|j| format!("{no} 号线 · {}", j.t.agent)).unwrap_or_else(|| "暂无列车".into());
    t(&mut s, 86.0, 40.0, SANS, 24.0, 700, ink, &kit::fit(&name, 24.0, 420.0));
    let sub = match job {
        Some(j) => {
            let ws = j.t.workspace.trim();
            if ws.is_empty() || ws == "-" { "开往 完成 方向 · Towards Done".to_string() } else { format!("开往 完成 方向 · Towards Done · {ws}") }
        }
        None => "一切安静 · 列车在车库休息".into(),
    };
    t(&mut s, 86.0, 64.0, SANS, 13.0, 500, muted, &sub);
    tr(&mut s, 778.0, 58.0, SANS, 40.0, 700, ink, &hhmm(ctx.now_ts));
    kit::rect(&mut s, 0.0, 86.0, 800.0, 6.0, 0.0, line);

    // Stations
    let steps = job.and_then(|j| j.t.steps.as_ref()).filter(|st| st.total >= 2 && st.total <= 7);
    let mut names: Vec<String> = Vec::new();
    let (current, at): (usize, f32);
    if let (Some(j), Some(st)) = (job, steps) {
        names.push("出发".into());
        for i in 1..=st.total {
            names.push(format!("第 {i} 步"));
        }
        names.push("完成".into());
        let done = st.done.min(st.total) as usize;
        if matches!(j.lane, Lane::Fresh | Lane::Seen) {
            current = names.len() - 1;
            at = current as f32;
        } else {
            current = (done + 1).min(names.len() - 2);
            at = if matches!(j.lane, Lane::Running) { current as f32 - 0.5 } else { current as f32 };
        }
    } else {
        names = ["出发", "写代码", "等你确认", "完成"].iter().map(|s| s.to_string()).collect();
        let (c, a) = match job.map(|j| j.lane) {
            None => (0, 0.0),
            Some(Lane::NeedsYou) => (2, 2.0),
            Some(Lane::Running) => (1, 1.4),
            Some(Lane::Failed) => (1, 1.0),
            _ => (3, 3.0),
        };
        current = c;
        at = a;
    }
    let between = (at - at.round()).abs() > 0.02;
    kit::text(&mut s, 24.0, 118.0, TextStyle::new(SANS, 12.0, 500, muted).spacing(1.0), if between { "正在前往 HEADING TO" } else { "当前站 CURRENT" });
    kit::text(&mut s, 440.0, 118.0, TextStyle::new(SANS, 12.0, 500, muted).spacing(1.0), "下一站 NEXT");
    let mut cur = names[current].clone();
    if let (Some(st), true) = (steps, current > 0 && current < names.len() - 1) {
        if !st.current.trim().is_empty() {
            cur = st.current.trim().to_string();
        }
    }
    let fail = job.map(|j| j.lane == Lane::Failed).unwrap_or(false);
    let wait = job.map(|j| j.lane == Lane::NeedsYou).unwrap_or(false);
    if fail {
        cur = "故障停车".into();
    }
    let size = if kit::width(&cur, 38.0) > 400.0 { 28.0 } else { 38.0 };
    t(&mut s, 24.0, 160.0, SANS, size, 700, if fail { "#E5484D" } else if wait { "#F59E0B" } else { ink }, &kit::fit(&cur, size, 400.0));
    let next = names.get(current + 1).cloned().unwrap_or_else(|| "终点站".into());
    t(&mut s, 440.0, 156.0, SANS, 26.0, 700, ink, if job.is_some() { &next } else { "—" });

    let (x0, x1, ly) = (70.0f32, 730.0f32, 238.0f32);
    let n = names.len().max(2);
    let sx = |i: f32| x0 + (x1 - x0) * i.clamp(0.0, (n - 1) as f32) / (n - 1) as f32;
    rline(&mut s, x0, ly, x1, ly, &format!("{line}40"), 12.0);
    rline(&mut s, x0, ly, sx(at), ly, line, 12.0);
    for (i, nm) in names.iter().enumerate() {
        let x = sx(i as f32);
        let r = if i == current { 13.0 } else { 9.0 };
        kit::circle(&mut s, x, ly, r, surface);
        let passed = i as f32 <= at + 0.001 || i == current;
        kit::ring(&mut s, x, ly, r, if passed { line.to_string() } else { format!("{line}66") }.as_str(), if i == current { 5.0 } else { 4.0 });
        tm(&mut s, x, ly + 40.0, SANS, if i == current { 15.0 } else { 13.0 }, if i == current { 700 } else { 500 },
            if i == current { ink } else { muted }, &kit::fit(nm, 13.0, 110.0));
    }
    if job.is_some() {
        // The train
        let x = sx(at);
        let (l, y, w, h) = (x - 29.0, ly - 30.0, 58.0, 22.0);
        kit::rect(&mut s, l + 2.0, y + 4.0, w, h, 10.0, "#0000001F");
        kit::rect(&mut s, l, y, w, h, 10.0, line);
        kit::rect(&mut s, l + w - 16.0, y + 3.0, 13.0, h - 6.0, 6.0, "#FFFFFF40");
        for i in 0..3 {
            kit::rect(&mut s, l + 6.0 + i as f32 * 12.0, y + 5.0, 8.0, 8.0, 2.0, "#FFFFFF");
        }
        kit::circle(&mut s, l + 12.0, y + h + 1.0, 3.0, "#2A3140");
        kit::circle(&mut s, l + w - 12.0, y + h + 1.0, 3.0, "#2A3140");
        t(&mut s, 24.0, 314.0, SANS, 17.0, 700, ink, &kit::fit(headline(job.unwrap()), 17.0, 740.0));
    }
    kit::rect(&mut s, 16.0, 326.0, 768.0, 1.0, 0.0, faint);
    // Other trains
    let others: Vec<&Job> = jobs.iter().skip(1).take(3).collect();
    if others.is_empty() {
        kit::text(&mut s, 24.0, 362.0, TextStyle::new(SANS, 12.0, 500, muted).spacing(1.0), "其他线路 · 暂无其他列车");
    }
    for (i, j) in others.iter().enumerate() {
        let cy = 344.0 + i as f32 * 42.0 + 19.0;
        let col = agent_color(&j.t.agent);
        kit::circle(&mut s, 34.0, cy, 13.0, col);
        tm(&mut s, 34.0, cy + 5.0, SANS, 14.0, 700, "#FFFFFF", &line_no(&j.t.agent).to_string());
        t(&mut s, 56.0, cy + 5.5, SANS, 15.0, 700, ink, &kit::fit(&j.t.agent, 15.0, 96.0));
        let f = match j.lane {
            Lane::Fresh | Lane::Seen => 1.0,
            Lane::NeedsYou => 0.66,
            _ => j.t.steps.as_ref().filter(|st| st.total >= 2).map(|st| (st.done.min(st.total) as f32 / st.total as f32).clamp(0.08, 0.95)).unwrap_or(0.4),
        };
        rline(&mut s, 162.0, cy, 282.0, cy, &format!("{col}40"), 5.0);
        rline(&mut s, 162.0, cy, 162.0 + 120.0 * f, cy, col, 5.0);
        kit::circle(&mut s, 162.0 + 120.0 * f, cy, 6.0, surface);
        kit::ring(&mut s, 162.0 + 120.0 * f, cy, 6.0, col, 3.0);
        let (word, wc) = match j.lane {
            Lane::NeedsYou => ("等你", "#F59E0B"),
            Lane::Failed => ("故障", "#E5484D"),
            Lane::Running => ("运行中", col),
            _ => ("到站", muted),
        };
        t(&mut s, 296.0, cy + 5.0, SANS, 13.0, 700, wc, word);
        t(&mut s, 358.0, cy + 5.0, SANS, 13.0, 400, muted, &kit::fit(headline(j), 13.0, 158.0));
    }
    // Transfer lines (quotas)
    kit::rect(&mut s, 540.0, 330.0, 244.0, 142.0, 14.0, surface);
    kit::text(&mut s, 554.0, 354.0, TextStyle::new(SANS, 12.0, 500, muted).spacing(1.0), "换乘 · 额度");
    for (i, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let pct = quota_pct(q);
        let y = 382.0 + i as f32 * 30.0;
        let col = agent_color(&q.name);
        kit::rect(&mut s, 554.0, y - 12.0, 8.0, 14.0, 2.0, col);
        t(&mut s, 570.0, y, SANS, 13.0, 700, ink, &kit::fit(&q.name, 13.0, 80.0));
        rline(&mut s, 652.0, y - 5.0, 722.0, y - 5.0, faint, 6.0);
        let bc = if pct <= 10.0 { "#E5484D" } else if pct <= 30.0 { "#F59E0B" } else { col };
        if pct > 0.5 {
            rline(&mut s, 652.0, y - 5.0, 652.0 + 70.0 * pct / 100.0, y - 5.0, bc, 6.0);
        }
        tr(&mut s, 772.0, y, SANS, 13.0, 700, ink, &format!("{}%", pct.round() as i32));
    }
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, DeviceState, GiftCardConfig, ProviderQuota, QuotaWindow, TaskSteps};
    use crate::renderer::{EInkRenderer, RenderContext};

    /// Renders the three overviews to PNG files (set LX04_NATIVE_OUT to a folder to look).
    #[test]
    fn native_overviews_render() {
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        let now = 1_795_876_200;
        let task = |id: &str, agent: &str, title: &str, say: &str, act: &str, status, steps: Option<TaskSteps>| AgentTask {
            id: id.into(),
            agent: agent.into(),
            workspace: "ai_display".into(),
            title: title.into(),
            detail: say.into(),
            headline: say.into(),
            action: act.into(),
            steps,
            status,
            started_at: now - 1500,
            updated_at: now - 40,
            finished_at: if matches!(status, AgentStatus::Done | AgentStatus::Error) { Some(now - 40) } else { None },
            source: "hook".into(),
            ..Default::default()
        };
        let q = |name: &str, pct: f32| ProviderQuota {
            id: name.to_lowercase(),
            name: name.into(),
            short_name: name.into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: None,
            primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: pct, resets_at: Some(now + 7800) }),
            secondary: None,
            extra_note: None,
            updated_at: now,
            status_reason: "test".into(),
        };
        let ctx = RenderContext {
            page: PageKind::Overview,
            theme: EInkTheme::FlapBoard,
            anim_frame: 0,
            now_ts: now,
            device: DeviceState { status: DeviceLinkStatus::Connected, ..Default::default() },
            tasks: vec![
                task("a", "Codex", "重构彩屏渲染", "把翻牌屏、终端和地铁线路改成彩色 800×480 原生动画", "运行 cargo test",
                    AgentStatus::Working, Some(TaskSteps { done: 2, total: 5, current: "写渲染测试".into() })),
                task("b", "Claude", "整理发布说明", "要不要顺便推送到主分支？", "", AgentStatus::Waiting, None),
                task("c", "Cindy", "备份音箱固件", "备份已完成并校验通过", "", AgentStatus::Done, None),
            ],
            active_quotas: vec![q("Codex", 84.0), q("Claude", 23.0), q("Cindy", 8.0)],
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        };
        for theme in [EInkTheme::FlapBoard, EInkTheme::Terminal, EInkTheme::Metro] {
            let mut c = ctx.clone();
            c.theme = theme;
            let png = renderer.render_png(&c).unwrap();
            if let Ok(dir) = std::env::var("LX04_NATIVE_OUT") {
                std::fs::write(format!("{dir}/{}.png", theme.key()), &png).unwrap();
            }
            let img = image::load_from_memory(&png).unwrap();
            assert_eq!((img.width(), img.height()), (800, 480));
        }
    }
}

#[cfg(test)]
mod gallery_dump {
    use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, DeviceState, EInkTheme, GiftCardConfig, PageKind, ProviderQuota, QuotaWindow, TaskSteps};
    use crate::renderer::{EInkRenderer, RenderContext};

    /// Every theme's overview with the same sample data (LX04_GALLERY_OUT=folder).
    #[test]
    #[ignore]
    fn dump_all_overviews() {
        let Ok(dir) = std::env::var("LX04_GALLERY_OUT") else { return };
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        let now = 1_795_876_200;
        let task = |id: &str, agent: &str, title: &str, say: &str, status, steps| AgentTask {
            id: id.into(), agent: agent.into(), workspace: "ai_display".into(), title: title.into(),
            detail: say.into(), headline: say.into(), action: "运行 cargo test".into(), steps, status,
            started_at: now - 1500, updated_at: now - 40,
            finished_at: if matches!(status, AgentStatus::Done) { Some(now - 40) } else { None },
            source: "hook".into(), ..Default::default()
        };
        let q = |name: &str, pct: f32| ProviderQuota {
            id: name.to_lowercase(), name: name.into(), short_name: name.into(), active: true, installed: true,
            logged_in: true, plan: None,
            primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: pct, resets_at: Some(now + 7800) }),
            secondary: None, extra_note: None, updated_at: now, status_reason: "t".into(),
        };
        for theme in EInkTheme::ALL {
            let ctx = RenderContext {
                page: PageKind::Overview, theme, anim_frame: 0, now_ts: now,
                device: DeviceState { status: DeviceLinkStatus::Connected, ..Default::default() },
                tasks: vec![
                    task("a", "Codex", "重构彩屏渲染", "把三套主题改成彩色原生动画", AgentStatus::Working,
                        Some(TaskSteps { done: 2, total: 5, current: "写渲染测试".into() })),
                    task("b", "Claude", "整理发布说明", "要不要顺便推送到主分支？", AgentStatus::Waiting, None),
                    task("c", "Cindy", "备份音箱固件", "备份已完成并校验通过", AgentStatus::Done, None),
                ],
                active_quotas: vec![q("Codex", 84.0), q("Claude", 23.0)],
                gift_card: GiftCardConfig::default(), demo_mode: false,
            };
            let png = renderer.render_png(&ctx).unwrap();
            std::fs::write(format!("{dir}/{:02}_{}.png", EInkTheme::ALL.iter().position(|t| *t == theme).unwrap(), theme.key()), png).unwrap();
        }
    }
}

#[cfg(test)]
mod room_guide {
    use crate::models::{DeviceState, EInkTheme, GiftCardConfig, PageKind};
    use crate::renderer::{EInkRenderer, RenderContext};

    /// Empty room (no jobs, no quotas) as a layout guide for painting the room art:
    /// `LX04_ROOM_GUIDE=/path/guide.png cargo test room_guide -- --ignored`.
    #[test]
    #[ignore]
    fn room_layout_guide() {
        let Ok(out) = std::env::var("LX04_ROOM_GUIDE") else { return };
        let ctx = RenderContext {
            page: PageKind::Overview,
            theme: EInkTheme::Room,
            anim_frame: 0,
            now_ts: 1_800_000_000,
            device: DeviceState::default(),
            tasks: vec![],
            active_quotas: vec![],
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        };
        let png = EInkRenderer::default_with_bundled_fonts(None).render_png(&ctx).unwrap();
        std::fs::write(out, png).unwrap();
    }
}
