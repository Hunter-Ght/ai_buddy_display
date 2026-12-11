//! 翻牌屏 / 终端 / 地铁线路 as the speaker draws them (FlapPage, TerminalPage, MetroPage in the
//! APK): full-colour 800×480 overviews. The speaker animates them itself (split-flap flips,
//! typed output, a gliding train); this is the same layout as a still picture, for the Mac
//! preview, the theme gallery and older speaker apps.

use std::fmt::Write as _;

use super::ink::{board, hhmm, Job, Lane};
use super::kit::{self, TextStyle, KAI, MONO, SANS, SERIF};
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
        EInkTheme::Lanes => "lanes",
        EInkTheme::Bento => "bento",
        EInkTheme::Hand => "hand",
        EInkTheme::Lens => "lens",
        EInkTheme::Weather => "weather",
        EInkTheme::News => "news",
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
        EInkTheme::Lanes => Some(lanes(ctx)),
        EInkTheme::Bento => Some(bento(ctx)),
        EInkTheme::Hand => Some(hand(ctx)),
        EInkTheme::Lens => Some(lens(ctx)),
        EInkTheme::Weather => Some(weather(ctx)),
        EInkTheme::News => Some(news(ctx)),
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
        _ => match super::ink::quiet_end(j.t) {
            Some(q) => format!("{q} {}", hhmm(end)),
            None => format!("完成 {}", hhmm(end)),
        },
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
                    AgentStatus::Working, Some(TaskSteps { done: 2, total: 5, current: "写渲染测试".into(), ..Default::default() })),
                task("b", "Claude", "整理发布说明", "要不要顺便推送到主分支？", "", AgentStatus::Waiting, None),
                task("c", "Cindy", "备份音箱固件", "备份已完成并校验通过", "", AgentStatus::Done, None),
                task("d", "Claude Code", "刷机脚本", "补上刷机前的自动备份", "读取 flash.py",
                    AgentStatus::Working, Some(TaskSteps { done: 1, total: 4, current: "写备份步骤".into(), ..Default::default() })),
            ],
            active_quotas: vec![q("Codex", 84.0), q("Claude", 23.0), q("Cindy", 8.0)],
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        };
        for theme in [EInkTheme::FlapBoard, EInkTheme::Terminal, EInkTheme::Metro, EInkTheme::Lanes,
            EInkTheme::Bento, EInkTheme::Hand, EInkTheme::Lens, EInkTheme::Weather, EInkTheme::News] {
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
                        Some(TaskSteps { done: 2, total: 5, current: "写渲染测试".into(), ..Default::default() })),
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

// ---- 主次赛道 / 便当盒 / 手牌 / 放大镜 (DeckPage family) ------------------------------------
// The speaker draws and animates these (LanesPage, BentoPage, HandPage, LensPage); these are the
// same designs at rest, for the Mac preview and the theme gallery. Each has its own visual
// language: a race timing tower, a lacquered bento box, a card room, a Swiss table of contents.

const BODONI: &str = "Bodoni Moda, Noto Serif SC";
/// The text cut (heavier hairlines) for sizes under ~30 px.
const BODONI_T: &str = "Bodoni Moda Text, Noto Serif SC";

fn d_meta(now: i64, j: &Job) -> String {
    let end = j.t.finished_at.unwrap_or(j.t.updated_at);
    match j.lane {
        Lane::NeedsYou => format!("等你 {}", mins(now - j.t.updated_at)),
        Lane::Failed => format!("出错 {}", hhmm(end)),
        Lane::Running => match j.t.steps.as_ref().filter(|st| st.total > 0) {
            Some(st) => format!("第 {}/{} 步 · 已 {}", (st.done + 1).min(st.total), st.total, mins(now - j.t.started_at)),
            None => format!("已 {}", mins(now - j.t.started_at)),
        },
        Lane::Fresh => format!("完成 {} · 用了 {}", hhmm(end), mins(end - j.t.started_at)),
        Lane::Seen => match super::ink::quiet_end(j.t) {
            Some(q) => format!("{q} {}", hhmm(end)),
            None => format!("完成 {}", hhmm(end)),
        },
    }
}

fn d_doing<'a>(j: &'a Job) -> &'a str {
    if j.lane == Lane::Running {
        j.t.action.trim()
    } else {
        ""
    }
}

fn d_progress(now: i64, j: &Job) -> f32 {
    match j.lane {
        Lane::Fresh | Lane::Seen => 1.0,
        _ => match j.t.steps.as_ref().filter(|st| st.total > 0) {
            Some(st) => (st.done as f32 / st.total as f32).min(0.94),
            None => 0.9 * (1.0 - (-((now - j.t.started_at).max(0) as f32) / 900.0).exp()),
        },
    }
}

fn d_elapsed(now: i64, j: &Job) -> String {
    let end = match j.lane {
        Lane::Fresh | Lane::Seen | Lane::Failed => j.t.finished_at.unwrap_or(j.t.updated_at),
        _ => now,
    };
    let s = (end - j.t.started_at).max(0);
    let (h, m, sec) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

/// Skewed text (racing digits): `<g>` with a skew about the baseline origin.
fn skew_text(s: &mut String, x: f32, y: f32, st: TextStyle, c: &str) {
    let _ = write!(s, r##"<g transform="translate({x:.1} {y:.1}) skewX(-11)">"##);
    kit::text(s, 0.0, 0.0, st, c);
    s.push_str("</g>");
}

fn poly(s: &mut String, pts: &[(f32, f32)], fill: &str) {
    s.push_str(r##"<polygon points=""##);
    for (x, y) in pts {
        let _ = write!(s, "{x:.1},{y:.1} ");
    }
    let _ = write!(s, r##"" fill="{fill}"/>"##);
}

// ---- 主次赛道: timing tower ----

const R_CARBON: &str = "#0A0B0E";
const R_PANEL: &str = "#14161C";
const R_RULE: &str = "#2A2E38";
const R_WHITE: &str = "#F4F5F7";
const R_DIM: &str = "#7E8594";
const R_RED: &str = "#E10600";
const R_GREEN: &str = "#00D26A";
const R_YELLOW: &str = "#FFD400";
const R_FLAGRED: &str = "#FF3B30";

fn r_flag(l: Lane) -> (&'static str, &'static str, &'static str) {
    match l {
        Lane::NeedsYou => (R_YELLOW, "PIT  等你确认", "PIT"),
        Lane::Failed => (R_FLAGRED, "DNF  故障", "DNF"),
        Lane::Running => (R_GREEN, "ON TRACK", "ON"),
        Lane::Fresh => (R_WHITE, "FINISH  完赛", "FIN"),
        Lane::Seen => (R_DIM, "已收车", "IN"),
    }
}

fn r_tag(s: &mut String, l: Lane, right: f32, top: f32, small: bool) {
    let (col, word, short) = r_flag(l);
    let (txt, size, h, cut) = if small { (short, 10.0, 15.0, 4.0) } else { (word, 12.0, 22.0, 6.0) };
    let tw = kit::width(txt, size) + if small { 16.0 } else { 24.0 };
    poly(s, &[(right - tw + cut, top), (right, top), (right - cut, top + h), (right - tw, top + h)], col);
    t(s, right - tw + if small { 8.0 } else { 12.0 }, top + h - if small { 4.0 } else { 6.0 }, MONO, size, 700, R_CARBON, txt);
}

fn r_track(s: &mut String, now: i64, j: &Job, left: f32, right: f32, cy: f32, big: bool) {
    let (fc, _, _) = r_flag(j.lane);
    let th = if big { 3.0 } else { 2.0 };
    kit::rect(s, left, cy - th / 2.0, right - left, th, 0.0, R_RULE);
    for i in 1..3 {
        let x = left + (right - left) * i as f32 / 3.0;
        let tk = if big { 8.0 } else { 4.0 };
        kit::rect(s, x - 0.75, cy - tk, 1.5, tk * 2.0, 0.0, R_RULE);
    }
    let cx = left + (right - left) * d_progress(now, j);
    kit::rect(s, left, cy - th / 2.0, cx - left, th, 0.0, if fc == R_WHITE { R_GREEN } else { fc });
    let cell = if big { 6.0 } else { 3.5 };
    for row in -3..3 {
        for col in 0..2 {
            let on = (row + col) % 2 == 0;
            kit::rect(s, right + 6.0 + col as f32 * cell, cy + row as f32 * cell, cell, cell, 0.0, if on { R_WHITE } else { R_CARBON });
        }
    }
    let k = if big { 1.0 } else { 0.62 };
    let pts = [(cx + 14.0 * k, cy), (cx - 10.0 * k, cy - 9.0 * k), (cx - 5.0 * k, cy), (cx - 10.0 * k, cy + 9.0 * k)];
    let _ = write!(s, r##"<polygon points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}" fill="{}" stroke="{R_WHITE}" stroke-width="1.5"/>"##,
        pts[0].0, pts[0].1, pts[1].0, pts[1].1, pts[2].0, pts[2].1, pts[3].0, pts[3].1, agent_color(&j.t.agent));
}

/// LanesPage.java at rest.
fn lanes(ctx: &RenderContext) -> String {
    let mut s = open(R_CARBON);
    let _ = write!(s, r##"<defs><pattern id="cw" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="1" height="6" fill="#111319"/></pattern></defs><rect width="800" height="480" fill="url(#cw)"/>"##);
    let now = ctx.now_ts;
    let jobs = ordered(ctx);
    let lane_panel = |s: &mut String, j: Option<&Job>, x: f32, y: f32, w: f32, h: f32, pos: usize| {
        let big = h > 150.0;
        let slab = if big { 92.0 } else { 46.0 };
        kit::rect(s, x, y, w, h, 0.0, if j.map(|j| j.lane) == Some(Lane::NeedsYou) { "#1E1B10" } else { R_PANEL });
        kit::rect(s, x, y, slab, h, 0.0, if pos == 1 { R_RED } else { R_WHITE });
        if let Some(j) = j {
            kit::rect(s, x + slab, y, 5.0, h, 0.0, agent_color(&j.t.agent));
        }
        let ps = if big { 50.0 } else { 24.0 };
        skew_text(s, x + slab / 2.0 + 2.0, y + if big { 74.0 } else { 42.0 }, TextStyle::new(MONO, ps, 700, if pos == 1 { R_WHITE } else { R_CARBON }).middle(), &format!("P{pos}"));
        if let Some(j) = j {
            if j.lane == Lane::NeedsYou {
                let hh = if big { 18.0 } else { 10.0 };
                kit::rect(s, x, y + h - hh, slab, hh, 0.0, R_YELLOW);
            }
        }
    };
    // P1.
    lane_panel(&mut s, jobs.first(), 16.0, 16.0, 768.0, 282.0, 1);
    match jobs.first() {
        Some(m) => {
            let x = 16.0 + 125.0;
            let cw = 768.0 - 125.0 - 24.0;
            t(&mut s, x, 52.0, MONO, 13.0, 700, R_WHITE, &kit::fit(&m.t.agent.to_uppercase(), 13.0, 220.0));
            let aw = kit::width(&m.t.agent.to_uppercase(), 13.0).min(220.0);
            if !m.t.workspace.trim().is_empty() {
                t(&mut s, x + aw + 10.0, 52.0, MONO, 13.0, 500, R_DIM, &format!("/ {}", m.t.workspace.trim()));
            }
            r_tag(&mut s, m.lane, x + cw, 38.0, false);
            t(&mut s, x, 100.0, SANS, 32.0, 700, R_WHITE, &kit::fit(headline(m), 32.0, cw));
            let act = d_doing(m);
            let (sub, col) = if act.is_empty() { (d_meta(now, m), R_DIM) } else { (format!("▸ {act}"), "#B8BEC9") };
            t(&mut s, x, 128.0, MONO, 14.0, 500, col, &kit::fit(&sub, 14.0, cw));
            let lap = match m.t.steps.as_ref().filter(|st| st.total > 0) {
                Some(st) => format!("LAP {}/{}", (st.done + 1).min(st.total), st.total),
                None => "LAP —".into(),
            };
            t(&mut s, x, 186.0, MONO, 11.0, 700, R_DIM, &lap);
            r_track(&mut s, now, m, x, 784.0 - 150.0, 206.0, true);
            skew_text(&mut s, 784.0 - 24.0, 217.0, TextStyle::new(MONO, 30.0, 700, R_WHITE).end(), &d_elapsed(now, m));
            let fuel = ctx.active_quotas.iter().find(|q| {
                let n = format!("{} {}", q.id, q.name).to_lowercase();
                let a = m.t.agent.to_lowercase();
                (a.contains("claude") && n.contains("claude")) || (a.contains("codex") && n.contains("codex"))
                    || ((a.contains("gemini") || a.contains("antigravity")) && (n.contains("gemini") || n.contains("antigravity")))
                    || (!a.is_empty() && n.contains(&a))
            });
            t(&mut s, x, 271.0, MONO, 10.0, 700, R_DIM, "FUEL");
            match fuel {
                Some(q) => {
                    let pct = quota_pct(q);
                    let col = if pct <= 20.0 { R_FLAGRED } else if pct <= 40.0 { R_YELLOW } else { R_GREEN };
                    t(&mut s, x + 44.0, 271.0, SANS, 12.0, 700, R_WHITE, &kit::fit(&q.name, 12.0, 150.0));
                    let (gx, gw) = (x + 200.0, cw - 274.0);
                    let lit = (pct / 100.0 * 24.0).round() as i32;
                    for i in 0..24 {
                        kit::rect(&mut s, gx + i as f32 * gw / 24.0, 260.0, gw / 24.0 - 2.5, 12.0, 0.0, if i < lit { col } else { R_RULE });
                    }
                    skew_text(&mut s, x + cw, 274.0, TextStyle::new(MONO, 20.0, 700, col).end(), &format!("{}%", pct.round()));
                }
                None => t(&mut s, x + 44.0, 271.0, MONO, 12.0, 500, R_DIM, "暂无这个 AI 的额度数据"),
            }
        }
        None => {
            t(&mut s, 142.0, 100.0, SANS, 34.0, 700, R_WHITE, "赛道空闲");
            t(&mut s, 144.0, 132.0, MONO, 14.0, 500, R_DIM, "有 AI 开始干活，它会从这里发车");
        }
    }
    // P2, P3.
    let mut small: Vec<&Job> = jobs.iter().skip(1).filter(|j| matches!(j.lane, Lane::NeedsYou | Lane::Failed | Lane::Running)).take(2).collect();
    for j in jobs.iter().skip(1) {
        if small.len() < 2 && !small.iter().any(|x| x.t.id == j.t.id) {
            small.push(j);
        }
    }
    for i in 0..2 {
        let x = 16.0 + i as f32 * 392.0;
        match small.get(i) {
            Some(j) => {
                lane_panel(&mut s, Some(j), x, 312.0, 376.0, 104.0, i + 2);
                let tx = x + 65.0;
                let cw = 376.0 - 65.0 - 14.0;
                t(&mut s, tx, 336.0, MONO, 11.0, 700, R_WHITE, &kit::fit(&j.t.agent.to_uppercase(), 11.0, 140.0));
                r_tag(&mut s, j.lane, tx + cw, 326.0, true);
                t(&mut s, tx, 366.0, SANS, 18.0, 700, R_WHITE, &kit::fit(headline(j), 18.0, cw));
                r_track(&mut s, now, j, tx, x + 376.0 - 110.0, 394.0, false);
                skew_text(&mut s, x + 376.0 - 14.0, 399.0, TextStyle::new(MONO, 15.0, 700, R_WHITE).end(), &d_elapsed(now, j));
            }
            None => {
                let _ = write!(s, r##"<rect x="{x:.1}" y="312" width="376" height="104" fill="none" stroke="{R_RULE}" stroke-width="1" stroke-dasharray="6 6"/>"##);
                tm(&mut s, x + 188.0, 369.0, MONO, 13.0, 700, R_DIM, &format!("P{}  ·  空车位", i + 2));
            }
        }
    }
    // Fuel strip + FIN pocket.
    kit::rect(&mut s, 16.0, 428.0, 648.0, 44.0, 0.0, R_PANEL);
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    let w = if qs.is_empty() { 0.0 } else { 648.0 / qs.len() as f32 };
    for (i, q) in qs.iter().enumerate() {
        let pct = quota_pct(q);
        let (qx, qw) = (16.0 + i as f32 * w + 14.0, w - 28.0);
        let col = if pct <= 20.0 { R_FLAGRED } else if pct <= 40.0 { R_YELLOW } else { R_GREEN };
        t(&mut s, qx, 444.0, MONO, 10.0, 700, R_DIM, "FUEL");
        t(&mut s, qx + 36.0, 445.0, SANS, 12.0, 700, R_WHITE, &kit::fit(&q.name, 12.0, qw - 90.0));
        skew_text(&mut s, qx + qw, 446.0, TextStyle::new(MONO, 14.0, 700, if pct <= 40.0 { col } else { R_WHITE }).end(), &format!("{}%", pct.round()));
        let lit = (pct / 5.0).round() as i32;
        for k in 0..20 {
            kit::rect(&mut s, qx + k as f32 * qw / 20.0, 454.0, qw / 20.0 - 2.0, 8.0, 0.0, if k < lit { col } else { R_RULE });
        }
    }
    let fresh = jobs.iter().filter(|j| j.lane == Lane::Fresh).count();
    for yy in 0..4 {
        for xx in 0..10 {
            let on = (xx + yy) % 2 == 0;
            let c = if fresh > 0 { if on { "#2A2D35" } else { "#1A1C22" } } else if on { "#181A20" } else { "#121419" };
            kit::rect(&mut s, 676.0 + xx as f32 * 11.0, 428.0 + yy as f32 * 11.0, 11.0, 11.0, 0.0, c);
        }
    }
    kit::rect(&mut s, 676.0, 428.0, 3.0, 44.0, 0.0, if fresh > 0 { R_WHITE } else { R_RULE });
    t(&mut s, 688.0, 446.0, MONO, 11.0, 700, if fresh > 0 { R_WHITE } else { R_DIM }, "FIN");
    t(&mut s, 688.0, 463.0, SANS, 11.0, 700, if fresh > 0 { R_WHITE } else { R_DIM }, "完赛");
    skew_text(&mut s, 772.0, 458.0, TextStyle::new(MONO, 22.0, 700, if fresh > 0 { R_WHITE } else { R_DIM }).end(), &fresh.to_string());
    s.push_str("</svg>");
    s
}

// ---- 便当盒: lacquered bento ----

const B_PAPER: &str = "#E9E0CE";
const B_LACQUER: &str = "#1B1613";
const B_CREAM: &str = "#F7F1E5";
const B_SUMI: &str = "#1E1A17";
const B_SUMI_MUTED: &str = "#857969";
const B_VERMILION: &str = "#C23B22";
const B_GOLD: &str = "#C9A45C";
const B_MATCHA: &str = "#5E7A4A";

fn b_seal(s: &mut String, l: Lane, right: f32, top: f32, size: f32) {
    let (w, col, solid) = match l {
        Lane::NeedsYou => ("待复", B_VERMILION, true),
        Lane::Failed => ("有误", B_VERMILION, true),
        Lane::Running => ("进行", B_SUMI_MUTED, false),
        Lane::Fresh => ("已成", B_MATCHA, true),
        Lane::Seen => ("已阅", B_MATCHA, true),
    };
    if solid {
        kit::rect(s, right - size, top, size, size, 3.0, col);
    } else {
        kit::rect_stroke(s, right - size, top, size, size, 3.0, col, 1.6);
    }
    let fg = if solid { B_CREAM } else { col };
    let chars: Vec<char> = w.chars().collect();
    tm(s, right - size / 2.0, top + size * 0.45, SERIF, size * 0.36, 700, fg, &chars[0].to_string());
    tm(s, right - size / 2.0, top + size * 0.86, SERIF, size * 0.36, 700, fg, &chars[1].to_string());
}

/// BentoPage.java at rest.
fn bento(ctx: &RenderContext) -> String {
    let mut s = open(B_PAPER);
    let now = ctx.now_ts;
    let jobs = ordered(ctx);
    kit::rect(&mut s, 4.0, 4.0, 792.0, 472.0, 16.0, B_LACQUER);
    kit::rect(&mut s, 14.0, 6.0, 772.0, 3.0, 2.0, "#2B231E");
    let main = jobs.first();
    let mw = match main.map(|m| m.lane) {
        Some(Lane::NeedsYou) | Some(Lane::Failed) => 500.0,
        _ => 470.0,
    };
    let (top, bottom) = (12.0f32, 400.0f32);
    let col_x = 12.0 + mw + 12.0;
    let col_w = 800.0 - col_x - 12.0;
    let bg = |l: Option<Lane>| match l {
        Some(Lane::NeedsYou) => "#FBEADB",
        Some(Lane::Fresh) => "#EFF0E1",
        _ => B_CREAM,
    };
    kit::rect(&mut s, 12.0, top, mw, bottom - top, 8.0, bg(main.map(|m| m.lane)));
    match main {
        Some(m) => {
            kit::rect(&mut s, 38.0, top + 22.0, 3.0, 18.0, 0.0, agent_color(&m.t.agent));
            kit::text(&mut s, 50.0, top + 37.0, TextStyle::new(BODONI_T, 14.0, 400, B_SUMI).spacing(1.7), &kit::fit(&m.t.agent.to_uppercase(), 14.0, mw - 200.0));
            if !m.t.workspace.trim().is_empty() {
                t(&mut s, 50.0, top + 58.0, SANS, 13.0, 500, B_SUMI_MUTED, m.t.workspace.trim());
            }
            b_seal(&mut s, m.lane, 12.0 + mw - 24.0, top + 20.0, 40.0);
            let mut y = top + 104.0;
            for l in kit::wrap(headline(m), 29.0, mw - 52.0, 2) {
                t(&mut s, 38.0, y, SERIF, 29.0, 700, B_SUMI, &l);
                y += 40.0;
            }
            let mc = if m.lane == Lane::Fresh { B_MATCHA } else { B_SUMI_MUTED };
            t(&mut s, 38.0, y - 6.0, SANS, 15.0, 500, mc, &kit::fit(&d_meta(now, m), 15.0, mw - 52.0));
            if let (Lane::Running, Some(st)) = (m.lane, m.t.steps.as_ref().filter(|st| st.total > 0 && st.total <= 16)) {
                let (l, r) = (38.0, 12.0 + mw - 26.0);
                let gap = (r - l) / st.total as f32;
                let cy = top + 226.0;
                for i in 0..st.total {
                    let x = l + gap * (i as f32 + 0.5);
                    if i < st.done {
                        kit::circle(&mut s, x, cy, 6.0, B_SUMI);
                    } else if i == st.done {
                        kit::circle(&mut s, x, cy, 6.0, B_VERMILION);
                    } else {
                        kit::ring(&mut s, x, cy, 5.2, B_SUMI_MUTED, 1.5);
                    }
                    if i + 1 < st.total {
                        kit::rect(&mut s, x + 9.0, cy - 0.75, gap - 18.0, 1.5, 0.0, if i < st.done { B_SUMI } else { "#D9CEBB" });
                    }
                }
                kit::text(&mut s, 38.0, top + 202.0, TextStyle::new(BODONI_T, 13.0, 400, B_SUMI_MUTED).italic(), &format!("step {} of {}", (st.done + 1).min(st.total), st.total));
            }
            let mut by = bottom - 28.0;
            if m.lane == Lane::Fresh {
                t(&mut s, 38.0, by, SERIF, 17.0, 700, B_MATCHA, "点一下，收进盒底");
                by -= 34.0;
            }
            let act = d_doing(m);
            if !act.is_empty() {
                t(&mut s, 38.0, by, MONO, 14.0, 500, B_SUMI, &kit::fit(&format!("▸ {act}"), 14.0, mw - 52.0));
                by -= 24.0;
            }
            kit::rect(&mut s, 38.0, by - 8.0, mw - 52.0, 1.0, 0.0, "#E2D8C6");
        }
        None => {
            t(&mut s, 40.0, top + 76.0, SERIF, 30.0, 700, B_SUMI, "今日无事");
            t(&mut s, 40.0, top + 110.0, SANS, 16.0, 500, B_SUMI_MUTED, "盒子空着，有 AI 开始干活就会装进来");
        }
    }
    let active: Vec<&Job> = jobs.iter().skip(1).filter(|j| matches!(j.lane, Lane::NeedsYou | Lane::Failed | Lane::Running)).take(2).collect();
    let fresh: Vec<&Job> = jobs.iter().skip(1).filter(|j| j.lane == Lane::Fresh).collect();
    let done_w = if fresh.is_empty() { 0.6 } else { 0.85 };
    let unit = (bottom - top - 12.0 * active.len() as f32) / (active.len() as f32 + done_w);
    let mut y = top;
    for j in &active {
        kit::rect(&mut s, col_x, y, col_w, unit, 8.0, bg(Some(j.lane)));
        kit::rect(&mut s, col_x + 18.0, y + 18.0, 2.5, 14.0, 0.0, agent_color(&j.t.agent));
        kit::text(&mut s, col_x + 27.0, y + 30.0, TextStyle::new(BODONI_T, 12.0, 400, B_SUMI).spacing(1.2), &kit::fit(&j.t.agent.to_uppercase(), 12.0, col_w - 80.0));
        b_seal(&mut s, j.lane, col_x + col_w - 16.0, y + 14.0, 30.0);
        let mut ly = y + 64.0;
        let n = if unit > 140.0 { 3 } else if unit > 104.0 { 2 } else { 1 };
        for l in kit::wrap(headline(j), 18.0, col_w - 34.0, n) {
            t(&mut s, col_x + 18.0, ly, SERIF, 18.0, 700, B_SUMI, &l);
            ly += 25.0;
        }
        t(&mut s, col_x + 18.0, (y + unit - 14.0).min(ly + 4.0), SANS, 12.0, 500, B_SUMI_MUTED, &kit::fit(&d_meta(now, j), 12.0, col_w - 34.0));
        y += unit + 12.0;
    }
    let dh = bottom - y;
    let any = !fresh.is_empty();
    kit::rect(&mut s, col_x, y, col_w, dh, 8.0, if any { "#EFF0E1" } else { B_CREAM });
    t(&mut s, col_x + 20.0, y + 26.0, SANS, 13.0, 500, if any { B_MATCHA } else { B_SUMI_MUTED }, if any { "已完成 · 点一下全部收下" } else { "已完成" });
    let size = if dh > 110.0 { 58.0 } else { 40.0 };
    t(&mut s, col_x + 20.0, y + 34.0 + size * 0.82, BODONI, size, 400, if any { B_SUMI } else { B_SUMI_MUTED }, &fresh.len().to_string());
    if any {
        let (cx, cy) = (col_x + col_w - 42.0, y + 40.0 + size * 0.42);
        let _ = write!(s, r##"<g transform="rotate(-10 {cx:.1} {cy:.1})"><circle cx="{cx:.1}" cy="{cy:.1}" r="24" fill="none" stroke="{B_VERMILION}" stroke-width="2.5"/><circle cx="{cx:.1}" cy="{cy:.1}" r="19.5" fill="none" stroke="{B_VERMILION}" stroke-width="1"/>"##);
        tm(&mut s, cx, cy + 7.0, SERIF, 20.0, 700, B_VERMILION, "済");
        s.push_str("</g>");
    }
    let mut ty = y + 34.0 + size + 22.0;
    for j in fresh.iter().take(3) {
        if ty > bottom - 12.0 {
            break;
        }
        t(&mut s, col_x + 20.0, ty, SERIF, 14.0, 700, B_SUMI, &kit::fit(j.title(), 14.0, col_w - 40.0));
        ty += 22.0;
    }
    // Gold lettering on the lid rail.
    let mut right = 772.0;
    kit::text(&mut s, right, 446.0, TextStyle::new(BODONI_T, 16.0, 400, B_GOLD).end(), &hhmm(now));
    right -= 70.0;
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    let x = 30.0;
    let w = if qs.is_empty() { 0.0 } else { (right - x) / qs.len() as f32 };
    for (i, q) in qs.iter().enumerate() {
        let pct = quota_pct(q);
        let (qx, qw) = (x + i as f32 * w, w - 26.0);
        let gc = if pct <= 20.0 { "#E2654C" } else { B_GOLD };
        t(&mut s, qx, 434.0, SANS, 13.0, 500, "#B79A63", &kit::fit(&q.name, 13.0, qw - 70.0));
        tr(&mut s, qx + qw, 438.0, SANS, 11.0, 500, gc, "%");
        kit::text(&mut s, qx + qw - 11.0, 438.0, TextStyle::new(BODONI_T, 20.0, 400, gc).end(), &format!("{}", pct.round()));
        kit::rect(&mut s, qx, 445.0, qw, 1.5, 0.0, "#3A2F27");
        kit::rect(&mut s, qx, 444.5, (qw * (pct / 100.0).min(1.0)).max(3.0), 2.5, 0.0, gc);
    }
    s.push_str("</svg>");
    s
}

// ---- 手牌: card room ----

const H_IVORY: &str = "#FBF7EE";
const H_INK: &str = "#2A2522";
const H_MUTED: &str = "#8A7F72";
const H_RED: &str = "#B3242E";
const H_GOLD: &str = "#C8A85A";
const H_BURGUNDY: &str = "#6B1D28";

fn h_suit(l: Lane) -> (&'static str, bool) {
    match l {
        Lane::NeedsYou => ("♥", true),
        Lane::Fresh | Lane::Seen => ("♦", true),
        Lane::Failed => ("♣", false),
        Lane::Running => ("♠", false),
    }
}

fn h_rank(agent: &str) -> String {
    if agent.to_lowercase().contains("codex") {
        return "X".into();
    }
    agent.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())
}

fn h_back(s: &mut String, x: f32, y: f32, w: f32, h: f32, rot: f32) {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let _ = write!(s, r##"<g transform="rotate({rot:.1} {cx:.1} {cy:.1})">"##);
    let _ = write!(s, r##"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" rx="8" fill="#000" fill-opacity="0.28"/>"##, x + 2.0, y + 3.0);
    kit::rect(s, x, y, w, h, 8.0, H_BURGUNDY);
    kit::rect_stroke(s, x + 5.0, y + 5.0, w - 10.0, h - 10.0, 4.0, H_GOLD, 1.2);
    let _ = write!(s, r##"<ellipse cx="{cx:.1}" cy="{cy:.1}" rx="{:.1}" ry="{:.1}" fill="{H_BURGUNDY}" stroke="{H_GOLD}" stroke-width="1.2"/>"##, w * 0.19, h * 0.13);
    kit::text(s, cx, cy + h * 0.05, TextStyle::new(BODONI_T, h * 0.13, 400, H_GOLD).middle().italic(), "AI");
    s.push_str("</g>");
}

fn h_corners(s: &mut String, j: &Job, x: f32, y: f32, w: f32, h: f32, size: f32) {
    let (st, red) = h_suit(j.lane);
    let col = if red { H_RED } else { H_INK };
    let rk = h_rank(&j.t.agent);
    let ix = x + 13.0 + size * 0.5;
    tm(s, ix, y + 12.0 + size * 0.95, BODONI, size, 400, col, &rk);
    tm(s, ix, y + 12.0 + size * 1.85, SANS, size * 0.82, 400, col, st);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let _ = write!(s, r##"<g transform="rotate(180 {cx:.1} {cy:.1})">"##);
    tm(s, ix, y + 12.0 + size * 0.95, BODONI, size, 400, col, &rk);
    tm(s, ix, y + 12.0 + size * 1.85, SANS, size * 0.82, 400, col, st);
    s.push_str("</g>");
}

/// HandPage.java at rest.
fn hand(ctx: &RenderContext) -> String {
    let mut s = open("#0E3A2C");
    let now = ctx.now_ts;
    let jobs = ordered(ctx);
    s.push_str(r##"<defs><radialGradient id="bz" cx="400" cy="230" r="520" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#14513D"/><stop offset="0.55" stop-color="#0E3A2C"/><stop offset="1" stop-color="#082519"/></radialGradient></defs><rect width="800" height="480" fill="url(#bz)"/>"##);
    let _ = write!(s, r##"<rect x="58" y="54" width="684" height="466" rx="230" fill="none" stroke="{H_GOLD}" stroke-opacity="0.35" stroke-width="1.2"/>"##);
    // Chip stacks.
    let mut x = 22.0f32;
    for q in ctx.active_quotas.iter().take(3) {
        let pct = quota_pct(q);
        let chips = ((pct / 20.0).round() as i32).clamp(0, 5);
        let col = if pct <= 20.0 { "#B3242E" } else if pct <= 50.0 { "#2E5C9A" } else { "#1F1F1F" };
        let (cx, base) = (x + 16.0, 48.0);
        for i in 0..chips {
            let yy = base - i as f32 * 4.5;
            let _ = write!(s, r##"<ellipse cx="{cx:.1}" cy="{:.1}" rx="14" ry="4" fill="{col}" stroke="#EDE3CC" stroke-width="2" stroke-dasharray="4 5"/>"##, yy - 4.0);
        }
        let nm = kit::fit(&q.name, 14.0, 120.0);
        t(&mut s, x + 38.0, 30.0, KAI, 14.0, 400, H_IVORY, &nm);
        let pv = format!("{}", pct.round());
        t(&mut s, x + 38.0, 47.0, BODONI_T, 14.0, 400, if pct <= 20.0 { "#E58A7E" } else { H_GOLD }, &pv);
        t(&mut s, x + 40.0 + kit::width(&pv, 14.0) * 0.62, 47.0, SANS, 10.0, 500, H_GOLD, "%");
        x += 38.0 + kit::width(&nm, 14.0).max(40.0) + 30.0;
    }
    kit::text(&mut s, 784.0, 38.0, TextStyle::new(BODONI_T, 18.0, 400, H_GOLD).end(), &hhmm(now));
    for i in (0..3).rev() {
        let o = i as f32 * 2.5;
        h_back(&mut s, 26.0 - o, 356.0 - o, 80.0, 100.0, 0.0);
    }
    let running = jobs.iter().filter(|j| j.lane == Lane::Running).count();
    tm(&mut s, 66.0, 474.0, KAI, 13.0, 400, H_GOLD, &if running > 0 { format!("{running} 局在打") } else { "牌库".into() });
    let seen = jobs.iter().filter(|j| j.lane == Lane::Seen).count();
    h_back(&mut s, 694.0, 356.0, 80.0, 100.0, 8.0);
    tm(&mut s, 737.0, 474.0, KAI, 13.0, 400, H_GOLD, &if seen > 0 { format!("已收下 {seen}") } else { "弃牌堆".into() });
    let live: Vec<&Job> = jobs.iter().filter(|j| j.lane != Lane::Seen).collect();
    let hand: Vec<&&Job> = live.iter().skip(1).take(7).collect();
    let n = hand.len();
    let spacing = if n <= 1 { 0.0 } else { (470.0 / (n - 1) as f32).min(104.0) };
    for (i, j) in hand.iter().enumerate() {
        let d = i as f32 - (n as f32 - 1.0) / 2.0;
        let (lx, ly) = (400.0 + d * spacing - 56.0, 336.0 + d * d * 3.2);
        let _ = write!(s, r##"<g transform="rotate({:.1} {:.1} {:.1})">"##, d * 5.5, lx + 56.0, ly + 70.0);
        let _ = write!(s, r##"<rect x="{:.1}" y="{:.1}" width="112" height="140" rx="8" fill="#000" fill-opacity="0.28"/>"##, lx + 2.0, ly + 4.0);
        kit::rect(&mut s, lx, ly, 112.0, 140.0, 8.0, H_IVORY);
        kit::rect_stroke(&mut s, lx + 5.0, ly + 5.0, 102.0, 130.0, 4.0, H_GOLD, 1.0);
        h_corners(&mut s, j, lx, ly, 112.0, 140.0, 15.0);
        for (k, l) in kit::wrap(headline(j), 16.0, 68.0, 4).iter().enumerate() {
            t(&mut s, lx + 30.0, ly + 34.0 + k as f32 * 21.0, KAI, 16.0, 400, H_INK, l);
        }
        s.push_str("</g>");
    }
    match live.first() {
        Some(m) => {
            let _ = write!(s, r##"<rect x="154" y="68" width="500" height="260" rx="14" fill="#000" fill-opacity="0.3"/>"##);
            kit::rect(&mut s, 150.0, 62.0, 500.0, 260.0, 14.0, if m.lane == Lane::NeedsYou { "#FFF1DC" } else { H_IVORY });
            kit::rect_stroke(&mut s, 168.0, 80.0, 464.0, 224.0, 7.0, H_GOLD, 1.0);
            h_corners(&mut s, m, 150.0, 62.0, 500.0, 260.0, 22.0);
            let (st, red) = h_suit(m.lane);
            s.push_str(r##"<g opacity="0.06">"##);
            kit::text(&mut s, 610.0, 282.0, TextStyle::new(SANS, 150.0, 400, if red { H_RED } else { H_INK }).end(), st);
            s.push_str("</g>");
            let x = 208.0;
            let cw = 384.0;
            let head = if m.t.workspace.trim().is_empty() { m.t.agent.to_uppercase() } else { format!("{}  ·  {}", m.t.agent.to_uppercase(), m.t.workspace.trim()) };
            kit::text(&mut s, x, 102.0, TextStyle::new(BODONI_T, 12.0, 400, H_MUTED).spacing(1.7), &kit::fit(&head, 12.0, cw));
            let mut y = 144.0;
            for l in kit::wrap(headline(m), 28.0, cw, 2) {
                t(&mut s, x, y, KAI, 28.0, 400, H_INK, &l);
                y += 36.0;
            }
            let (_, lbl) = match m.lane {
                Lane::NeedsYou => ("", "等你确认"),
                Lane::Failed => ("", "出错了"),
                Lane::Running => ("", "在干活"),
                Lane::Fresh => ("", "完成了"),
                Lane::Seen => ("", "已收下"),
            };
            t(&mut s, x, y - 4.0, KAI, 15.0, 400, if red { H_RED } else { H_MUTED }, &kit::fit(&format!("{lbl} · {}", d_meta(now, m)), 15.0, cw));
            let act = d_doing(m);
            if !act.is_empty() {
                t(&mut s, x, y + 18.0, MONO, 14.0, 500, H_INK, &kit::fit(&format!("▸ {act}"), 14.0, cw));
            }
            let hint = match m.lane {
                Lane::Fresh => "点一下或往下甩，收进弃牌堆",
                Lane::Failed => "点开看看出了什么事",
                _ => "点开看详情",
            };
            t(&mut s, x, 276.0, KAI, 14.0, 400, if red { H_RED } else { H_MUTED }, hint);
            let p = d_progress(now, m);
            kit::rect(&mut s, x, 288.0, cw, 2.0, 0.0, "#E6DCC6");
            kit::rect(&mut s, x, 287.5, (cw * p).max(4.0), 3.0, 0.0, H_GOLD);
        }
        None => {
            let _ = write!(s, r##"<rect x="150" y="62" width="500" height="260" rx="18" fill="none" stroke="{H_GOLD}" stroke-opacity="0.5" stroke-width="1.2" stroke-dasharray="7 6"/>"##);
            tm(&mut s, 400.0, 188.0, KAI, 30.0, 400, H_IVORY, "这一局还没开始");
            tm(&mut s, 400.0, 222.0, KAI, 16.0, 400, "#B9C9BF", "有 AI 开始干活，就发一张牌给你");
        }
    }
    s.push_str("</svg>");
    s
}

// ---- 放大镜: Swiss table of contents ----

const L_PAPER: &str = "#F3F0E8";
const L_SHEET: &str = "#FBF9F4";
const L_INK: &str = "#111111";
const L_GREY: &str = "#8C877C";
const L_HAIR: &str = "#D6D0C3";
const L_ORANGE: &str = "#FF5A1F";

fn l_state(l: Lane) -> (&'static str, &'static str) {
    match l {
        Lane::NeedsYou => (L_ORANGE, "WAITING · 等你确认"),
        Lane::Failed => (L_ORANGE, "ERROR · 出错了"),
        Lane::Running => (L_INK, "RUNNING · 在干活"),
        Lane::Fresh => (L_GREY, "DONE · 完成"),
        Lane::Seen => (L_GREY, "FILED · 已收下"),
    }
}

/// LensPage.java at rest.
fn lens(ctx: &RenderContext) -> String {
    let mut s = open(L_PAPER);
    let now = ctx.now_ts;
    let jobs = ordered(ctx);
    kit::text(&mut s, 28.0, 27.0, TextStyle::new(MONO, 11.0, 700, L_INK).spacing(1.8), "INDEX");
    let n = format!("{:02}", jobs.len());
    t(&mut s, 84.0, 30.0, BODONI_T, 24.0, 400, L_INK, &n);
    let mut x = 84.0 + kit::width(&n, 24.0) * 0.6 + 20.0;
    for (lane, label, col) in [(Lane::NeedsYou, "等你", L_ORANGE), (Lane::Running, "在跑", L_INK), (Lane::Fresh, "完成", L_GREY)] {
        let c = jobs.iter().filter(|j| j.lane == lane).count();
        if c == 0 {
            continue;
        }
        kit::rect(&mut s, x, 19.0, 7.0, 7.0, 0.0, col);
        let txt = format!("{c} {label}");
        t(&mut s, x + 12.0, 27.0, MONO, 12.0, 500, col, &txt);
        x += 12.0 + kit::width(&txt, 12.0) + 18.0;
    }
    kit::text(&mut s, 772.0, 30.0, TextStyle::new(BODONI_T, 24.0, 400, L_INK).end(), &hhmm(now));
    kit::rect(&mut s, 28.0, 40.0, 744.0, 1.0, 0.0, L_INK);
    if jobs.is_empty() {
        t(&mut s, 40.0, 258.0, BODONI, 64.0, 400, L_INK, "00");
        t(&mut s, 170.0, 232.0, SERIF, 30.0, 700, L_INK, "目录是空的");
        t(&mut s, 172.0, 260.0, MONO, 13.0, 500, L_GREY, "有 AI 开始干活，会按轻重缓急排进来");
    }
    // Rows below the magnified entry.
    let mag = |d: f32| (-d * d * 1.5).exp();
    let mut y = 236.0 + 118.0 + 10.0;
    for (i, j) in jobs.iter().enumerate().skip(1) {
        let k = mag(i as f32);
        let h = 58.0 + 178.0 * k;
        let w = 580.0 + 164.0 * k;
        if y > 420.0 {
            break;
        }
        let op = 0.4 + 0.6 * k;
        let _ = write!(s, r##"<g opacity="{op:.2}">"##);
        let x0 = 400.0 - w / 2.0;
        let (col, word) = l_state(j.lane);
        let tag = word.split(" · ").nth(1).unwrap_or(word);
        t(&mut s, x0 + 14.0, y + h / 2.0 + 8.0, BODONI_T, 22.0, 400, if j.lane == Lane::NeedsYou { L_ORANGE } else { L_INK }, &format!("{:02}", i + 1));
        let tw = kit::width(tag, 11.0);
        tr(&mut s, x0 + w - 14.0, y + h / 2.0 + 4.0, MONO, 11.0, 500, col, tag);
        kit::rect(&mut s, x0 + w - 26.0 - tw, y + h / 2.0 - 4.0, 6.0, 6.0, 0.0, col);
        t(&mut s, x0 + 62.0, y + h / 2.0 + 6.0, SANS, 17.0, 500, L_INK, &kit::fit(headline(j), 17.0, w - 150.0 - tw));
        kit::rect(&mut s, x0, y + h + 4.5, w, 1.0, 0.0, L_HAIR);
        s.push_str("</g>");
        y += h + 10.0;
    }
    if let Some(m) = jobs.first() {
        let (x0, y0) = (28.0, 118.0);
        let need = m.lane == Lane::NeedsYou;
        kit::rect(&mut s, x0, y0, 744.0, 236.0, 0.0, if need { "#FFE9DD" } else { L_SHEET });
        kit::rect(&mut s, x0, y0, 744.0, 3.0, 0.0, if need { L_ORANGE } else { L_INK });
        t(&mut s, x0 + 22.0, y0 + 120.0, BODONI, 92.0, 400, if need { L_ORANGE } else { L_INK }, "01");
        let (col, word) = l_state(m.lane);
        kit::text(&mut s, x0 + 26.0, y0 + 152.0, TextStyle::new(MONO, 11.0, 700, col).spacing(0.7), word);
        let x = x0 + 170.0;
        let cw = 744.0 - 170.0 - 26.0;
        let who = m.t.agent.to_uppercase();
        kit::text(&mut s, x, y0 + 36.0, TextStyle::new(MONO, 11.0, 700, L_INK).spacing(1.5), &kit::fit(&who, 11.0, 260.0));
        if !m.t.workspace.trim().is_empty() {
            t(&mut s, x + kit::width(&who, 11.0).min(260.0) + 22.0, y0 + 36.0, MONO, 11.0, 500, L_GREY, &format!("— {}", m.t.workspace.trim()));
        }
        let mut yy = y0 + 78.0;
        for l in kit::wrap(headline(m), 30.0, cw, 2) {
            t(&mut s, x, yy, SERIF, 30.0, 700, L_INK, &l);
            yy += 38.0;
        }
        t(&mut s, x, yy - 8.0, MONO, 12.0, 500, L_GREY, &kit::fit(&d_meta(now, m), 12.0, cw));
        let act = d_doing(m);
        if !act.is_empty() {
            t(&mut s, x, yy + 20.0, MONO, 13.0, 500, L_INK, &kit::fit(&format!("▸ {act}"), 13.0, cw));
        }
        if m.lane == Lane::Running {
            let p = d_progress(now, m);
            let (l, r, py) = (x, x0 + 744.0 - 26.0, y0 + 212.0);
            kit::rect(&mut s, l, py - 1.0, r - l, 2.0, 0.0, L_HAIR);
            kit::rect(&mut s, l, py - 1.0, (r - l) * p, 2.0, 0.0, L_INK);
            kit::rect(&mut s, l + (r - l) * p - 4.0, py - 4.0, 8.0, 8.0, 0.0, L_ORANGE);
        } else if m.lane == Lane::Fresh {
            t(&mut s, x, y0 + 214.0, SERIF, 15.0, 700, L_INK, "点一下收下 →");
        }
        let n = jobs.len();
        if n > 1 {
            let step = (220.0 / n as f32).min(16.0);
            let top = 236.0 - step * (n as f32 - 1.0) / 2.0;
            for i in 0..n {
                let k = mag(i as f32);
                let yy = top + i as f32 * step;
                let wv = 6.0 + 10.0 * k;
                kit::rect(&mut s, 786.0 - wv, yy - 0.75, wv, 1.5, 0.0, if k > 0.5 { L_ORANGE } else { "#9A958B" });
            }
        }
    }
    kit::rect(&mut s, 0.0, 420.0, 800.0, 60.0, 0.0, L_PAPER);
    kit::rect(&mut s, 28.0, 424.0, 744.0, 1.0, 0.0, L_INK);
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    let w = if qs.is_empty() { 0.0 } else { (744.0 - 120.0) / qs.len() as f32 };
    for (i, q) in qs.iter().enumerate() {
        let pct = quota_pct(q);
        let low = pct <= 20.0;
        let (qx, qw) = (28.0 + i as f32 * w, w - 24.0);
        let ink = if low { L_ORANGE } else { L_INK };
        kit::text(&mut s, qx, 446.0, TextStyle::new(MONO, 11.0, 700, ink).spacing(0.9), &kit::fit(&q.name.to_uppercase(), 11.0, qw - 60.0));
        let v = format!("{}", pct.round());
        let vw = kit::width(&v, 26.0) * 0.6;
        kit::text(&mut s, qx + qw - 12.0, 460.0, TextStyle::new(BODONI_T, 26.0, 400, ink).end(), &v);
        t(&mut s, qx + qw - 10.0, 460.0, MONO, 11.0, 500, if low { L_ORANGE } else { L_GREY }, "%");
        kit::rect(&mut s, qx, 456.0, qw - 20.0 - vw, 1.0, 0.0, L_HAIR);
        kit::rect(&mut s, qx, 455.0, ((qw - 20.0 - vw) * (pct / 100.0).min(1.0)).max(2.0), 3.0, 0.0, ink);
    }
    s.push_str("</svg>");
    s
}

// ---- 天气 / 报纸 -------------------------------------------------------------------------------
// WeatherPage and NewsPage on the speaker; these are the same designs at rest for the Mac
// preview and the theme gallery.

fn weather(ctx: &RenderContext) -> String {
    let now = ctx.now_ts;
    let jobs = ordered(ctx);
    let running: Vec<&Job> = jobs.iter().filter(|j| j.lane == Lane::Running).collect();
    let failed = jobs.iter().find(|j| j.lane == Lane::Failed);
    let alert = jobs.iter().find(|j| j.lane == Lane::NeedsYou);
    let (top, bottom) = if failed.is_some() {
        ("#3C475F", "#6F7C96")
    } else if running.is_empty() {
        ("#3F95F2", "#A6D4FF")
    } else {
        ("#5F88BF", "#B7CCE6")
    };
    let mut s = String::with_capacity(16_000);
    s.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" viewBox="0 0 800 480">"##);
    let _ = write!(
        s,
        r##"<defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/></linearGradient></defs><rect width="800" height="480" fill="url(#sky)"/>"##
    );
    let white = "#FFFFFF";
    t(&mut s, 40.0, 52.0, SANS, 16.0, 500, white, &format!("AI 天气 · {}", hhmm(now)));
    let done = jobs.iter().filter(|j| j.t.status == AgentStatus::Done).count();
    let big = if running.is_empty() { done } else { running.len() }.to_string();
    t(&mut s, 32.0, 186.0, SANS, 132.0, 200, white, &big);
    let bw = kit::width(&big, 132.0) + 6.0;
    t(&mut s, 40.0 + bw, 96.0, SANS, 20.0, 300, white, if running.is_empty() { "件今日完成" } else { "个任务在跑" });
    let cond = match (failed, running.is_empty()) {
        (Some(f), _) => format!("雷阵雨 · {} 出错了", f.t.agent),
        (None, true) => "晴 · 没有任务在跑".to_string(),
        (None, false) => {
            let mut names: Vec<&str> = Vec::new();
            for j in &running {
                if !names.contains(&j.t.agent.as_str()) {
                    names.push(&j.t.agent);
                }
            }
            format!("多云 · {} 在工作", names.join("、"))
        }
    };
    t(&mut s, 40.0, 232.0, SANS, 24.0, 500, white, &kit::fit(&cond, 24.0, 380.0));
    let waits = jobs.iter().filter(|j| j.lane == Lane::NeedsYou).count();
    let fails = jobs.iter().filter(|j| j.lane == Lane::Failed).count();
    t(&mut s, 40.0, 262.0, SANS, 16.0, 500, "#E8F0FA", &format!("等你 {waits} · 出错 {fails} · 完成 {done}"));
    // Sky objects.
    let shifted = alert.is_some();
    if running.is_empty() && failed.is_none() {
        let cy = if shifted { 230.0 } else { 140.0 };
        kit::circle(&mut s, 640.0, cy, 74.0, "#FFE9A8");
        kit::circle(&mut s, 640.0, cy, 44.0, "#FFD45C");
    }
    let spots = if shifted { [(510.0, 256.0), (650.0, 262.0), (760.0, 256.0)] } else { [(600.0, 92.0), (700.0, 196.0), (520.0, 214.0)] };
    let scale = if shifted { 0.72 } else { 1.0 };
    let mut slot = 0;
    let cloud = |s: &mut String, cx: f32, cy: f32, fill: &str, label: &str, line: &str, ink: &str| {
        let (w, h) = (150.0 * scale, 62.0 * scale);
        let b = cy + h / 2.0;
        kit::rect(s, cx - w / 2.0, b - h * 0.55, w, h * 0.55, h * 0.27, fill);
        kit::circle(s, cx - w * 0.18, b - h * 0.55, h * 0.36, fill);
        kit::circle(s, cx + w * 0.12, b - h * 0.62, h * 0.48, fill);
        let lw = w + 24.0;
        let lx = (cx - w * 0.48).min(780.0 - lw);
        t(s, lx, b + 22.0, SANS, 13.0, 700, ink, &kit::fit(label, 13.0, lw));
        t(s, lx, b + 39.0, SANS, 12.0, 500, ink, &kit::fit(line, 12.0, lw));
    };
    if let Some(f) = failed {
        cloud(&mut s, spots[0].0, spots[0].1, "#5C6886", &format!("出错 · {}", f.t.agent), headline(f), white);
        slot = 1;
    }
    for j in running.iter().take(3 - slot) {
        let (cx, cy) = spots[slot];
        let act = j.t.action.trim();
        let ink = if failed.is_some() { white } else { "#1E3350" };
        cloud(&mut s, cx, cy, "#F7FAFF", &j.t.agent, if act.is_empty() { headline(j) } else { act }, ink);
        slot += 1;
    }
    if let Some(a) = alert {
        kit::rect(&mut s, 424.0, 28.0, 352.0, 128.0, 18.0, "#00000022");
        kit::rect(&mut s, 424.0, 24.0, 352.0, 128.0, 18.0, "#FFF6D6");
        kit::rect(&mut s, 432.0, 40.0, 5.0, 96.0, 2.5, "#FFC53D");
        t(&mut s, 482.0, 56.0, SANS, 15.0, 700, "#8A5A00", &kit::fit(&format!("黄色预警 · {}", a.t.agent), 15.0, 270.0));
        t(&mut s, 482.0, 74.0, SANS, 12.0, 500, "#8A6A2A", &format!("等你 {}", mins(now - a.t.updated_at)));
        for (i, l) in kit::wrap(headline(a), 20.0, 308.0, 2).iter().enumerate() {
            t(&mut s, 446.0, 108.0 + i as f32 * 26.0, SANS, 20.0, 700, "#2B2205", l);
        }
        let _ = write!(s, r##"<path d="M458 43 L472 67 L444 67 Z" fill="#F0A300"/>"##);
    }
    // Hourly strip and quotas on frosted glass.
    kit::rect(&mut s, 24.0, 352.0, 752.0, 114.0, 18.0, "#FFFFFF3D");
    t(&mut s, 42.0, 376.0, SANS, 12.0, 500, white, "今日逐时");
    let hour = ((now - ctx.now_ts.rem_euclid(86_400)) % 86_400 / 7_200).clamp(0, 11) as usize;
    let _ = hour;
    for b in 0..12 {
        let cx = 42.0 + 38.0 * b as f32 + 19.0;
        let h = 6.0 + if b < 6 { 0.0 } else { 0.0 };
        kit::rect(&mut s, cx - 5.0, 432.0 - h, 10.0, h, 5.0, "#FFFFFF66");
        if b % 3 == 0 {
            tm(&mut s, cx, 452.0, SANS, 11.0, 500, white, &format!("{}时", b * 2));
        }
    }
    let qx = 42.0 + 38.0 * 12.0 + 26.0;
    let qw = 776.0 - 18.0 - qx;
    for (i, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let y = 382.0 + i as f32 * 32.0;
        let p = quota_pct(q);
        t(&mut s, qx, y, SANS, 12.0, 500, white, &kit::fit(&q.name, 12.0, qw - 60.0));
        tr(&mut s, qx + qw, y, SANS, 13.0, 700, if p <= 20.0 { "#FFB4A8" } else { white }, &format!("{}%", p.round()));
        kit::rect(&mut s, qx, y + 6.0, qw, 3.0, 1.5, "#FFFFFF40");
        kit::rect(&mut s, qx, y + 6.0, (qw * (p / 100.0).min(1.0)).max(3.0), 3.0, 1.5, if p <= 20.0 { "#FF8A7A" } else { white });
    }
    s.push_str("</svg>");
    s
}

const N_PAPER: &str = "#F3EEE3";
const N_INK: &str = "#1D1A16";
const N_GREY: &str = "#7B7266";
const N_RULE: &str = "#CFC6B6";
const N_RED: &str = "#B3261E";
const N_GREEN: &str = "#2F6B3A";

fn n_kicker(l: Lane) -> (&'static str, &'static str) {
    match l {
        Lane::NeedsYou => ("号外", N_RED),
        Lane::Failed => ("事故", N_RED),
        Lane::Running => ("进行中", N_GREY),
        Lane::Fresh => ("头条", N_GREEN),
        Lane::Seen => ("回顾", N_GREY),
    }
}

fn news(ctx: &RenderContext) -> String {
    let now = ctx.now_ts;
    let jobs = ordered(ctx);
    let mut s = open(N_PAPER);
    tm(&mut s, 400.0, 62.0, SERIF, 42.0, 700, N_INK, "AI 日报");
    let done = jobs.iter().filter(|j| j.t.status == AgentStatus::Done).count();
    t(&mut s, 34.0, 50.0, BODONI_T, 12.0, 400, N_GREY, "No. 1");
    t(&mut s, 34.0, 68.0, SANS, 13.0, 500, N_GREY, &format!("今日完成 {done} 件"));
    tr(&mut s, 766.0, 68.0, SANS, 13.0, 500, N_GREY, &format!("{} 出版", hhmm(now)));
    kit::rect(&mut s, 32.0, 80.0, 736.0, 2.5, 0.0, N_INK);
    kit::rect(&mut s, 32.0, 85.0, 736.0, 1.0, 0.0, N_INK);
    kit::rect(&mut s, 527.0, 98.0, 1.0, 306.0, 0.0, N_RULE);
    match jobs.first() {
        None => {
            t(&mut s, 32.0, 176.0, SERIF, 40.0, 700, N_INK, "今日无大事");
            t(&mut s, 32.0, 214.0, SERIF, 16.0, 400, N_GREY, "AI 们都歇着，有任务开工就会上头版。");
        }
        Some(m) => {
            let (kick, kc) = n_kicker(m.lane);
            kit::text(&mut s, 46.0, 116.0, TextStyle::new(SANS, 13.0, 700, kc).spacing(4.0), kick);
            t(&mut s, 122.0, 116.0, SANS, 12.0, 500, N_GREY, &kit::fit(&format!("本报讯 · {}", m.t.agent), 12.0, 360.0));
            let mut y = 160.0;
            for l in kit::wrap(headline(m), 34.0, 484.0, 3) {
                t(&mut s, 32.0, y, SERIF, 34.0, 700, N_INK, &l);
                y += 44.0;
            }
            t(&mut s, 32.0, y + 2.0, SERIF, 16.0, 400, if kc == N_GREY { N_GREY } else { kc }, &d_meta(now, m));
            let act = m.t.action.trim();
            if !act.is_empty() {
                t(&mut s, 32.0, y + 32.0, SERIF, 15.0, 400, N_INK, &kit::fit(&format!("现场：{act}"), 15.0, 484.0));
            }
        }
    }
    // The photo frame (the buddy is drawn on the speaker).
    kit::rect(&mut s, 540.0, 100.0, 228.0, 150.0, 0.0, "#E7E0D2");
    kit::rect_stroke(&mut s, 540.0, 100.0, 228.0, 150.0, 0.0, N_INK, 1.2);
    t(&mut s, 540.0, 268.0, SERIF, 12.0, 400, N_GREY, "图｜伙伴在报社");
    t(&mut s, 540.0, 294.0, SERIF, 13.0, 700, N_INK, "简讯");
    kit::rect(&mut s, 574.0, 289.0, 194.0, 1.0, 0.0, N_INK);
    let mut y = 316.0;
    for j in jobs.iter().skip(1).filter(|j| j.lane != Lane::Seen).take(3) {
        let (kick, kc) = n_kicker(j.lane);
        let k = format!("【{kick}】");
        t(&mut s, 536.0, y, SANS, 11.0, 700, kc, &k);
        let kw = kit::width(&k, 11.0);
        t(&mut s, 536.0 + kw, y, SERIF, 13.0, 700, N_INK, &kit::fit(headline(j), 13.0, 228.0 - kw));
        t(&mut s, 540.0, y + 15.0, SANS, 11.0, 500, N_GREY, &kit::fit(&format!("{} · {}", j.t.agent, d_meta(now, j)), 11.0, 228.0));
        y += 34.0;
    }
    kit::rect(&mut s, 32.0, 416.0, 736.0, 1.0, 0.0, N_INK);
    t(&mut s, 32.0, 446.0, SERIF, 13.0, 700, N_INK, "额度行情");
    let n = ctx.active_quotas.len().min(3).max(1) as f32;
    let w = (768.0 - 124.0) / n;
    for (i, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let x = 124.0 + i as f32 * w;
        let p = quota_pct(q);
        let low = p <= 20.0;
        t(&mut s, x, 446.0, SANS, 13.0, 500, N_INK, &kit::fit(&q.name, 13.0, w - 92.0));
        tr(&mut s, x + w - 34.0, 447.0, BODONI_T, 18.0, 400, if low { N_RED } else { N_GREEN }, &format!("{p:.1}"));
        t(&mut s, x + w - 30.0, 446.0, SANS, 12.0, 700, if low { N_RED } else { N_GREEN }, if low { "▼" } else { "▲" });
    }
    s.push_str("</svg>");
    s
}
