//! Full-canvas overview layouts for the newer e-ink themes.
//!
//! Each theme owns the whole 400×300 overview (its own header, hero and quota area) instead of
//! re-skinning the shared card layout, so the three looks are structurally different:
//! * `LabPanel`   – instrument panel / mixer console: giant mono status word, dial, channel strips.
//! * `DotMatrix`  – 1-bit pixel aesthetic: pixel sprite, LED dot-matrix numerals, block meters.
//! * `Broadsheet` – newspaper front page: serif masthead, headline column, "quota market" sidebar.

use std::f32::consts::{FRAC_PI_2, TAU};

use chrono::{DateTime, Local, Timelike, Utc};

use super::kit::{self, TextStyle, KAI, MONO, SANS, SERIF};
use super::select_primary_and_active_tasks;
use crate::models::{
    format_date_cn, format_hhmm, AgentStatus, AgentTask, DeviceLinkStatus, EInkTheme,
    ProviderQuota, QuotaWindow, RenderContext,
};

pub fn overview(ctx: &RenderContext) -> Option<String> {
    match ctx.theme {
        EInkTheme::LabPanel => Some(lab_panel(ctx)),
        EInkTheme::DotMatrix => Some(dot_matrix(ctx)),
        EInkTheme::Broadsheet => Some(broadsheet(ctx)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Shared bits
// ---------------------------------------------------------------------------

struct Hero<'a> {
    status: AgentStatus,
    task: Option<&'a AgentTask>,
    active: Vec<&'a AgentTask>,
    fresh_done: bool,
}

fn hero(ctx: &RenderContext) -> Hero<'_> {
    let (active, task) = select_primary_and_active_tasks(&ctx.tasks);
    let status = task.map(|t| t.status).unwrap_or(AgentStatus::Idle);
    Hero {
        status,
        task,
        active,
        fresh_done: status == AgentStatus::Done && task.is_some_and(|t| !t.acknowledged),
    }
}

fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

fn primary(q: &ProviderQuota) -> Option<&QuotaWindow> {
    q.primary.as_ref().or(q.secondary.as_ref())
}

fn pct_of(q: &ProviderQuota) -> u8 {
    primary(q).map(|w| w.remaining_rounded()).unwrap_or(0)
}

fn reset_of(q: &ProviderQuota, now: i64) -> String {
    primary(q)
        .and_then(|w| w.reset_countdown(now))
        .unwrap_or_else(|| "实时".into())
}

fn last_done(ctx: &RenderContext) -> Option<&AgentTask> {
    ctx.tasks.iter().find(|t| t.status == AgentStatus::Done)
}

fn battery_text(ctx: &RenderContext) -> String {
    ctx.device
        .battery_percent
        .map(|b| format!("{b}%"))
        .unwrap_or_else(|| "--".into())
}

// ===========================================================================
// 1. LAB PANEL — instrument panel / mixer console
// ===========================================================================

const LAB_INK: &str = "#0A0A0A";
const LAB_SOFT: &str = "#3A3A3A";
const LAB_MUTED: &str = "#7A7A7A";
const LAB_FAINT: &str = "#C4C4C4";

fn lab_panel(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);

    // ---- Header strip ------------------------------------------------------
    let connected = ctx.device.status == DeviceLinkStatus::Connected;
    if connected {
        kit::circle(&mut s, 18.0, 15.0, 3.5, LAB_INK);
    } else {
        kit::ring(&mut s, 18.0, 15.0, 3.0, LAB_MUTED, 1.4);
    }
    kit::text(&mut s, 27.0, 19.0, TextStyle::new(MONO, 10.5, 700, LAB_INK).spacing(1.0), "NOTE4");
    kit::text(&mut s, 66.0, 19.0, TextStyle::new(MONO, 10.5, 500, LAB_MUTED).spacing(1.0), "/ LAB");
    if ctx.demo_mode {
        kit::rect_stroke(&mut s, 110.5, 8.5, 30.0, 14.0, 2.0, LAB_SOFT, 1.0);
        kit::text(&mut s, 125.5, 19.0, TextStyle::new(SANS, 8.5, 700, LAB_SOFT).middle(), "演示");
    }
    // page indicator: three squares, first filled
    for i in 0..3 {
        let x = 186.0 + i as f32 * 11.0;
        if i == 0 {
            kit::rect(&mut s, x, 10.0, 7.0, 7.0, 0.0, LAB_INK);
        } else {
            kit::rect_stroke(&mut s, x + 0.5, 10.5, 6.0, 6.0, 0.0, LAB_MUTED, 1.0);
        }
    }
    kit::text(
        &mut s,
        386.0,
        19.0,
        TextStyle::new(MONO, 10.5, 700, LAB_INK).end(),
        &format!("BAT {}  {}", battery_text(ctx), format_hhmm(ctx.now_ts)),
    );
    kit::line(&mut s, 14.0, 27.0, 386.0, 27.0, LAB_INK, 1.4);

    // ---- Module A: status word + title -------------------------------------
    let (word, attention) = match h.status {
        AgentStatus::Working => ("RUN", false),
        AgentStatus::Waiting => ("WAIT", true),
        AgentStatus::Done => ("DONE", h.fresh_done),
        AgentStatus::Error => ("ERR!", true),
        AgentStatus::Idle => ("IDLE", false),
    };
    let agent = h.task.map(|t| t.agent.to_uppercase()).unwrap_or_else(|| "NO AGENT".into());
    kit::text(&mut s, 14.0, 44.0, TextStyle::new(MONO, 8.5, 700, LAB_MUTED).spacing(1.4), "AGENT/01");
    kit::text(
        &mut s,
        250.0,
        44.0,
        TextStyle::new(MONO, 8.5, 700, LAB_INK).end().spacing(1.0),
        &kit::fit(&agent, 8.5, 140.0),
    );

    let word_size = 46.0;
    let word_w = kit::width(word, word_size) * 1.04;
    let (word_fill, word_x) = if attention {
        kit::rect(&mut s, 14.0, 52.0, word_w + 14.0, 50.0, 0.0, LAB_INK);
        ("#FFFFFF", 21.0)
    } else {
        (LAB_INK, 12.0)
    };
    kit::text(
        &mut s,
        word_x,
        94.0,
        TextStyle::new(MONO, word_size, 700, word_fill).spacing(-1.5),
        word,
    );
    // live indicator next to the word
    let ind_x = word_x + word_w + if attention { 16.0 } else { 8.0 };
    match h.status {
        AgentStatus::Working => {
            if h.active.len() > 1 {
                kit::text(
                    &mut s,
                    ind_x,
                    70.0,
                    TextStyle::new(MONO, 15.0, 700, LAB_INK),
                    &format!("×{}", h.active.len()),
                );
            }
            let on = ctx.anim_frame % 2 == 0;
            if on {
                kit::circle(&mut s, ind_x + 5.0, 88.0, 5.0, LAB_INK);
            } else {
                kit::ring(&mut s, ind_x + 5.0, 88.0, 4.3, LAB_INK, 1.4);
            }
        }
        AgentStatus::Done if h.fresh_done => {
            kit::text(&mut s, ind_x, 72.0, TextStyle::new(MONO, 9.0, 700, LAB_INK), "NEW");
        }
        _ => {}
    }

    if h.active.len() > 1 {
        for (i, t) in h.active.iter().take(3).enumerate() {
            let y = 120.0 + i as f32 * 15.0;
            let badge = if t.status == AgentStatus::Waiting { "!" } else { "▸" };
            let line = format!(
                "{badge} {} · {} · {}",
                t.agent,
                t.workspace,
                t.elapsed_display(ctx.now_ts)
            );
            kit::text(&mut s, 14.0, y, TextStyle::new(MONO, 10.5, 700, LAB_INK), &kit::fit(&line, 10.5, 234.0));
        }
    } else {
        let title = match h.task {
            Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
            _ => "安静待命中".into(),
        };
        kit::text(&mut s, 14.0, 127.0, TextStyle::new(SANS, 15.5, 700, LAB_INK), &kit::fit(&title, 15.5, 236.0));
        let meta = match (h.status, h.task) {
            (AgentStatus::Working, Some(t)) => {
                let d = if t.detail.is_empty() { t.workspace.clone() } else { format!("{} · {}", t.workspace, t.detail) };
                d
            }
            (AgentStatus::Done, Some(t)) if h.fresh_done => format!("{} · 按确认键标记已读", t.workspace),
            (AgentStatus::Done, Some(t)) => format!("{} · 已阅", t.workspace),
            (AgentStatus::Waiting, Some(t)) => format!("回到 {} 审批或回复", t.agent),
            (AgentStatus::Error, Some(t)) => {
                if t.detail.is_empty() { "任务中止，请检查终端日志".into() } else { t.detail.clone() }
            }
            _ => "启动 Codex / Antigravity / Claude 即自动点亮".into(),
        };
        kit::text(&mut s, 14.0, 146.0, TextStyle::new(MONO, 10.0, 500, LAB_MUTED), &kit::fit(&meta, 10.0, 236.0));
    }

    // ---- Module B: dial ------------------------------------------------------
    kit::line(&mut s, 260.0, 36.0, 260.0, 154.0, LAB_FAINT, 1.0);
    lab_dial(&mut s, ctx, &h, 324.0, 88.0);

    // ---- Module C: channel strips ------------------------------------------
    kit::line(&mut s, 14.0, 164.0, 386.0, 164.0, LAB_INK, 1.4);
    let quotas = &ctx.active_quotas;
    if quotas.is_empty() {
        lab_clock_strip(&mut s, ctx);
    } else {
        let n = quotas.len().min(3);
        let gap = 10.0;
        let cw = (372.0 - gap * (n as f32 - 1.0)) / n as f32;
        for (i, q) in quotas.iter().take(3).enumerate() {
            let x = 14.0 + i as f32 * (cw + gap);
            if i > 0 {
                kit::line(&mut s, x - gap / 2.0, 172.0, x - gap / 2.0, 288.0, LAB_FAINT, 1.0);
            }
            lab_channel(&mut s, ctx, q, i, x, cw, n);
        }
    }

    s.push_str("</svg>");
    s
}

fn lab_dial(s: &mut String, ctx: &RenderContext, h: &Hero, cx: f32, cy: f32) {
    let r_out = 46.0;
    // Fraction of the ring that is lit + needle angle.
    let (frac, center_big, center_small): (f32, String, &str) = match (h.status, h.task) {
        (AgentStatus::Working, Some(t)) => {
            let secs = (ctx.now_ts - t.started_at).max(0) as f32;
            ((secs % 3600.0) / 3600.0, t.elapsed_display(ctx.now_ts), "ELAPSED")
        }
        (AgentStatus::Done, Some(t)) => (1.0, t.finish_time_hhmm(), "DONE AT"),
        (AgentStatus::Waiting, _) => (0.75, "!".into(), "YOUR TURN"),
        (AgentStatus::Error, Some(t)) => (0.0, t.finish_time_hhmm(), "HALTED"),
        _ => (-1.0, String::new(), "LOCAL"),
    };

    for i in 0..60 {
        let a = i as f32 / 60.0 * TAU - FRAC_PI_2;
        let major = i % 5 == 0;
        let r_in = if major { r_out - 8.0 } else { r_out - 4.5 };
        let lit = frac >= 0.0 && (i as f32) < frac * 60.0;
        let color = if lit { LAB_INK } else { LAB_FAINT };
        let sw = if major { 1.8 } else { 1.1 };
        kit::line(
            s,
            cx + a.cos() * r_in,
            cy + a.sin() * r_in,
            cx + a.cos() * r_out,
            cy + a.sin() * r_out,
            color,
            sw,
        );
    }

    if frac < 0.0 {
        // Idle: a real analog clock.
        let t = local(ctx.now_ts);
        let m = t.minute() as f32 + t.second() as f32 / 60.0;
        let hr = (t.hour() % 12) as f32 + m / 60.0;
        let am = m / 60.0 * TAU - FRAC_PI_2;
        let ah = hr / 12.0 * TAU - FRAC_PI_2;
        kit::line(s, cx, cy, cx + ah.cos() * 21.0, cy + ah.sin() * 21.0, LAB_INK, 3.2);
        kit::line(s, cx, cy, cx + am.cos() * 32.0, cy + am.sin() * 32.0, LAB_INK, 1.8);
        kit::circle(s, cx, cy, 3.4, LAB_INK);
        kit::text(s, cx, cy + 62.0, TextStyle::new(MONO, 8.0, 700, LAB_MUTED).middle().spacing(1.4), center_small);
        return;
    }

    if h.status == AgentStatus::Working {
        // needle on the elapsed position + a "sweep" tick driven by the animation frame
        let a = frac * TAU - FRAC_PI_2;
        kit::line(s, cx + a.cos() * 26.0, cy + a.sin() * 26.0, cx + a.cos() * 36.0, cy + a.sin() * 36.0, LAB_INK, 2.4);
        let sweep = (ctx.anim_frame % 6) as f32 / 6.0 * TAU - FRAC_PI_2;
        kit::circle(s, cx + sweep.cos() * (r_out + 5.0), cy + sweep.sin() * (r_out + 5.0), 2.2, LAB_INK);
    }

    let big_size = if center_big.chars().count() > 4 { 17.0 } else { 22.0 };
    kit::text(s, cx, cy + 7.0, TextStyle::new(MONO, big_size, 700, LAB_INK).middle().spacing(-0.5), &center_big);
    kit::text(s, cx, cy + 62.0, TextStyle::new(MONO, 8.0, 700, LAB_MUTED).middle().spacing(1.4), center_small);
}

fn lab_channel(s: &mut String, ctx: &RenderContext, q: &ProviderQuota, idx: usize, x: f32, w: f32, n: usize) {
    let pct = pct_of(q);
    // channel tag
    kit::rect(s, x, 173.0, 24.0, 13.0, 0.0, LAB_INK);
    kit::text(s, x + 12.0, 183.0, TextStyle::new(MONO, 8.5, 700, "#FFFFFF").middle(), &format!("CH{}", idx + 1));
    kit::text(s, x + 30.0, 184.0, TextStyle::new(SANS, 11.0, 700, LAB_INK), &kit::fit(&q.name, 11.0, w - 32.0));

    // big number
    let big = match n {
        1 => 50.0,
        2 => 38.0,
        _ => 32.0,
    };
    let num = pct.to_string();
    let base_y = match n {
        1 => 236.0,
        2 => 228.0,
        _ => 224.0,
    };
    kit::text(s, x - 1.0, base_y, TextStyle::new(MONO, big, 700, LAB_INK).spacing(-1.5), &num);
    let num_w = kit::width(&num, big) - 1.5 * num.len() as f32;
    kit::text(s, x + num_w + 2.0, base_y, TextStyle::new(MONO, big * 0.38, 700, LAB_SOFT), "%");

    if n == 1 {
        // wide layout: details on the right side of the big number
        let rx = x + 150.0;
        let win = primary(q).map(|w| w.label.to_uppercase()).unwrap_or_else(|| "NOW".into());
        kit::text(s, rx, 206.0, TextStyle::new(MONO, 9.0, 700, LAB_MUTED).spacing(1.0), &format!("{win} WINDOW"));
        kit::text(s, rx, 222.0, TextStyle::new(MONO, 11.0, 700, LAB_INK), &reset_of(q, ctx.now_ts));
        if let Some(plan) = &q.plan {
            kit::text(s, x + w, 184.0, TextStyle::new(MONO, 9.0, 700, LAB_MUTED).end().spacing(1.0), &kit::fit(plan, 9.0, 80.0));
        }
        super::draw_progress_bar(s, x as i32, 246, w as i32, 14, pct, EInkTheme::LabPanel, &lab_pal());
        if let Some(sec) = &q.secondary {
            let sp = sec.remaining_rounded();
            kit::text(s, x, 283.0, TextStyle::new(MONO, 9.5, 700, LAB_SOFT), &format!("{} {sp}%", sec.label.to_uppercase()));
            super::draw_progress_bar(s, (x + 70.0) as i32, 275, (w - 170.0) as i32, 8, sp, EInkTheme::LabPanel, &lab_pal());
            if let Some(cd) = sec.reset_countdown(ctx.now_ts) {
                kit::text(s, x + w, 283.0, TextStyle::new(MONO, 9.0, 500, LAB_MUTED).end(), &cd);
            }
        }
        return;
    }

    let meter_y = if n == 2 { 238 } else { 234 };
    super::draw_progress_bar(s, x as i32, meter_y, w as i32, 12, pct, EInkTheme::LabPanel, &lab_pal());
    let win = primary(q).map(|w| w.label.to_uppercase()).unwrap_or_default();
    kit::text(
        s,
        x,
        meter_y as f32 + 26.0,
        TextStyle::new(MONO, 8.5, 500, LAB_MUTED),
        &kit::fit(&format!("{win} · {}", reset_of(q, ctx.now_ts)), 8.5, w),
    );
    if let Some(sec) = &q.secondary {
        kit::text(
            s,
            x,
            meter_y as f32 + 41.0,
            TextStyle::new(MONO, 8.5, 700, LAB_SOFT),
            &kit::fit(&format!("{} {}%", sec.label.to_uppercase(), sec.remaining_rounded()), 8.5, w),
        );
    } else if let Some(note) = &q.extra_note {
        kit::text(s, x, meter_y as f32 + 41.0, TextStyle::new(MONO, 8.5, 500, LAB_MUTED), &kit::fit(note, 8.5, w));
    }
}

fn lab_clock_strip(s: &mut String, ctx: &RenderContext) {
    let t = local(ctx.now_ts);
    kit::text(s, 14.0, 182.0, TextStyle::new(MONO, 8.5, 700, LAB_MUTED).spacing(1.4), "CLOCK/00");
    kit::text(s, 10.0, 256.0, TextStyle::new(MONO, 64.0, 700, LAB_INK).spacing(-3.0), &format_hhmm(ctx.now_ts));
    kit::text(
        s,
        14.0,
        282.0,
        TextStyle::new(MONO, 10.0, 700, LAB_SOFT).spacing(1.0),
        &t.format("%Y.%m.%d  %a").to_string().to_uppercase(),
    );
    kit::line(s, 214.0, 174.0, 214.0, 288.0, LAB_FAINT, 1.0);
    kit::text(s, 226.0, 182.0, TextStyle::new(MONO, 8.5, 700, LAB_MUTED).spacing(1.4), "LAST/RUN");
    if let Some(d) = last_done(ctx) {
        kit::text(s, 226.0, 214.0, TextStyle::new(MONO, 22.0, 700, LAB_INK), &d.finish_time_hhmm());
        kit::text(s, 226.0, 238.0, TextStyle::new(SANS, 11.5, 700, LAB_INK), &kit::fit(&d.title, 11.5, 160.0));
        kit::text(
            s,
            226.0,
            256.0,
            TextStyle::new(MONO, 9.0, 500, LAB_MUTED),
            &format!("{} · {}", d.agent, d.elapsed_display(ctx.now_ts)),
        );
    } else {
        kit::text(s, 226.0, 214.0, TextStyle::new(SANS, 13.0, 700, LAB_INK), "专注时刻");
        kit::text(s, 226.0, 234.0, TextStyle::new(SANS, 10.0, 400, LAB_MUTED), "未登录的额度模块已隐藏");
    }
}

fn lab_pal() -> super::Palette {
    super::theme_palette(EInkTheme::LabPanel)
}

// ===========================================================================
// 2. DOT MATRIX — 1-bit pixel aesthetic
// ===========================================================================

const PX_INK: &str = "#000000";
const PX_MID: &str = "#8C8C8C";

/// 16×16 robot sprite; rows 5..=8, cols 4..=11 are the visor where faces are stamped.
const ROBOT: [&str; 16] = [
    ".......##.......",
    "........#.......",
    ".##############.",
    ".#............#.",
    ".#.##########.#.",
    ".#.#........#.#.",
    "##.#........#.##",
    "##.#........#.##",
    ".#.#........#.#.",
    ".#.##########.#.",
    ".#............#.",
    ".##############.",
    "...#........#...",
    "................",
    "................",
    "................",
];

fn robot_rows(status: AgentStatus, frame: usize) -> Vec<String> {
    let face: [&str; 4] = match status {
        AgentStatus::Working if frame % 3 == 2 => ["........", "........", ".##..##.", "...##..."],
        AgentStatus::Working => ["........", ".##..##.", ".##..##.", "...##..."],
        AgentStatus::Done => [".#....#.", "#.#..#.#", "........", "..####.."],
        AgentStatus::Waiting => [".##..##.", ".##..##.", "........", "...##..."],
        AgentStatus::Error => ["#.#..#.#", ".#....#.", "#.#..#.#", "........"],
        AgentStatus::Idle => ["........", "........", "##....##", "...##..."],
    };
    let mut rows: Vec<String> = ROBOT.iter().map(|r| r.to_string()).collect();
    for (i, f) in face.iter().enumerate() {
        let row = &mut rows[5 + i];
        let mut chars: Vec<char> = row.chars().collect();
        for (j, c) in f.chars().enumerate() {
            chars[4 + j] = c;
        }
        *row = chars.into_iter().collect();
    }
    // lower body per state
    let (r13, r14, r15) = match status {
        AgentStatus::Working => {
            // typing paws alternate + keyboard
            if frame % 2 == 0 {
                ("..##.......#....", "..############..", "..+.+.+.+.+.+.+.")
            } else {
                ("....#.......##..", "..############..", "..+.+.+.+.+.+.+.")
            }
        }
        AgentStatus::Done => ("#.##........##.#", "................", "....++++++++...."),
        _ => ("..###......###..", "................", "....++++++++...."),
    };
    rows[13] = r13.into();
    rows[14] = r14.into();
    rows[15] = r15.into();
    rows
}

fn dot_matrix(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(24_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);

    // ---- Header --------------------------------------------------------------
    let connected = ctx.device.status == DeviceLinkStatus::Connected;
    // pixel signal bars
    for i in 0..3 {
        let bh = 3.0 + i as f32 * 3.0;
        let fill = if connected || i == 0 { PX_INK } else { "#BDBDBD" };
        kit::rect(&mut s, 14.0 + i as f32 * 5.0, 20.0 - bh, 3.0, bh, 0.0, fill);
    }
    kit::text(&mut s, 34.0, 19.0, TextStyle::new(MONO, 11.0, 700, PX_INK), "NOTE4.SYS");
    kit::text(&mut s, 108.0, 19.0, TextStyle::new(MONO, 11.0, 500, PX_INK), "[总览 1/3]");
    if ctx.demo_mode {
        kit::text(&mut s, 186.0, 19.0, TextStyle::new(MONO, 11.0, 700, PX_INK), "*DEMO*");
    }
    kit::text(
        &mut s,
        386.0,
        19.0,
        TextStyle::new(MONO, 11.0, 700, PX_INK).end(),
        &format!("BAT:{} {}", battery_text(ctx), format_hhmm(ctx.now_ts)),
    );
    // dotted rule
    let mut x = 14.0;
    while x < 386.0 {
        kit::rect(&mut s, x, 26.0, 2.0, 2.0, 0.0, PX_INK);
        x += 4.0;
    }

    // ---- Hero frame (stepped pixel corners) --------------------------------
    pixel_frame(&mut s, 12.0, 36.0, 376.0, 116.0, 3.0);
    let rows = robot_rows(h.status, ctx.anim_frame);
    let row_refs: Vec<&str> = rows.iter().map(|r| r.as_str()).collect();
    kit::sprite(&mut s, 24.0, 52.0, 5.0, PX_INK, PX_MID, &row_refs);
    // speech marks
    match h.status {
        AgentStatus::Waiting => {
            kit::text(&mut s, 100.0, 62.0, TextStyle::new(MONO, 17.0, 700, PX_INK), "?");
        }
        AgentStatus::Idle => {
            kit::text(&mut s, 98.0, 68.0, TextStyle::new(MONO, 9.0, 700, PX_INK), "z");
            kit::text(&mut s, 104.0, 59.0, TextStyle::new(MONO, 12.0, 700, PX_INK), "Z");
        }
        _ => {}
    }

    let tx = 120.0;
    let tw = 386.0 - 12.0 - tx;
    let prompt = match (h.status, h.task) {
        (AgentStatus::Working, _) if h.active.len() > 1 => format!("> {} AGENTS RUNNING", h.active.len()),
        (AgentStatus::Working, _) => "> WORKING".into(),
        (AgentStatus::Done, Some(t)) => format!("> DONE @{}", t.finish_time_hhmm()),
        (AgentStatus::Waiting, _) => "> NEED YOUR OK".into(),
        (AgentStatus::Error, Some(t)) => format!("> ERROR @{}", t.finish_time_hhmm()),
        _ => "> STANDBY".into(),
    };
    let attention = h.fresh_done || matches!(h.status, AgentStatus::Waiting | AgentStatus::Error);
    let pw = kit::width(&prompt, 12.0) * 1.03 + 10.0;
    if attention {
        kit::rect(&mut s, tx - 4.0, 50.0, pw, 18.0, 0.0, PX_INK);
        kit::text(&mut s, tx + 1.0, 63.5, TextStyle::new(MONO, 12.0, 700, "#FFFFFF"), &prompt);
    } else {
        kit::text(&mut s, tx, 63.5, TextStyle::new(MONO, 12.0, 700, PX_INK), &prompt);
        // blinking block cursor
        if h.status != AgentStatus::Working || ctx.anim_frame % 2 == 0 {
            kit::rect(&mut s, tx + pw - 8.0, 53.0, 7.0, 12.0, 0.0, PX_INK);
        }
    }

    if h.active.len() > 1 {
        for (i, t) in h.active.iter().take(3).enumerate() {
            let line = format!("{} {} · {}", if t.status == AgentStatus::Waiting { "!" } else { "*" }, t.agent, t.workspace);
            kit::text(&mut s, tx, 90.0 + i as f32 * 18.0, TextStyle::new(MONO, 11.0, 700, PX_INK), &kit::fit(&line, 11.0, tw - 44.0));
            kit::text(&mut s, 374.0, 90.0 + i as f32 * 18.0, TextStyle::new(MONO, 10.0, 500, PX_INK).end(), &t.elapsed_display(ctx.now_ts));
        }
    } else {
        let title = match h.task {
            Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
            _ => "安静待命中".into(),
        };
        kit::text(&mut s, tx, 95.0, TextStyle::new(SANS, 17.0, 700, PX_INK), &kit::fit(&title, 17.0, tw));
        let meta = match (h.status, h.task) {
            (AgentStatus::Working, Some(t)) => format!("{} · {} · {}", t.agent, t.workspace, t.elapsed_display(ctx.now_ts)),
            (AgentStatus::Done, Some(t)) if h.fresh_done => format!("{} · 按确认键标记已读", t.agent),
            (AgentStatus::Done, Some(t)) => format!("{} · 耗时 {}", t.agent, t.elapsed_display(ctx.now_ts)),
            (AgentStatus::Waiting, Some(t)) => format!("请回到 {} 审批或回复", t.agent),
            (AgentStatus::Error, Some(t)) => if t.detail.is_empty() { format!("{} · 请检查终端日志", t.agent) } else { t.detail.clone() },
            _ => "启动 Agent 即自动点亮".into(),
        };
        kit::text(&mut s, tx, 116.0, TextStyle::new(MONO, 10.0, 500, PX_INK), &kit::fit(&meta, 10.0, tw));

        // marquee loading bar while working
        if h.status == AgentStatus::Working {
            let blocks = 16;
            let head = ctx.anim_frame % 6;
            for i in 0..blocks {
                let lit = (i + 18 - head * 3) % 6 < 2;
                let bx = tx + i as f32 * 10.0;
                if lit {
                    kit::rect(&mut s, bx, 128.0, 8.0, 8.0, 0.0, PX_INK);
                } else {
                    kit::rect_stroke(&mut s, bx + 0.5, 128.5, 7.0, 7.0, 0.0, PX_INK, 1.0);
                }
            }
        }
    }

    // ---- Quota rows ------------------------------------------------------------
    let quotas = &ctx.active_quotas;
    if quotas.is_empty() {
        let clock = format_hhmm(ctx.now_ts);
        let px = 8.0;
        let w = kit::dot_width(&clock, px);
        kit::dot_text(&mut s, 200.0 - w / 2.0, 172.0, px, PX_INK, &clock);
        kit::text(
            &mut s,
            200.0,
            250.0,
            TextStyle::new(SANS, 12.0, 700, PX_INK).middle(),
            &format_date_cn(ctx.now_ts),
        );
        let recap = last_done(ctx)
            .map(|d| format!("LAST DONE {} · {}", d.finish_time_hhmm(), d.title))
            .unwrap_or_else(|| "FOCUS MODE · 额度模块已隐藏".into());
        kit::text(&mut s, 200.0, 274.0, TextStyle::new(MONO, 10.0, 500, PX_INK).middle(), &kit::fit(&recap, 10.0, 360.0));
    } else {
        let n = quotas.len().min(3);
        let top = 162.0;
        let row_h = 128.0 / n as f32;
        for (i, q) in quotas.iter().take(3).enumerate() {
            let y = top + i as f32 * row_h;
            if i > 0 {
                let mut x = 14.0;
                while x < 386.0 {
                    kit::rect(&mut s, x, y - 1.0, 2.0, 2.0, 0.0, PX_INK);
                    x += 6.0;
                }
            }
            dot_quota_row(&mut s, ctx, q, y, row_h, n);
        }
    }

    s.push_str("</svg>");
    s
}

fn pixel_frame(s: &mut String, x: f32, y: f32, w: f32, h: f32, t: f32) {
    // A rectangle with 2-step notched corners, drawn as four bars + corner pixels.
    let c = t * 2.0;
    kit::rect(s, x + c, y, w - 2.0 * c, t, 0.0, PX_INK);
    kit::rect(s, x + c, y + h - t, w - 2.0 * c, t, 0.0, PX_INK);
    kit::rect(s, x, y + c, t, h - 2.0 * c, 0.0, PX_INK);
    kit::rect(s, x + w - t, y + c, t, h - 2.0 * c, 0.0, PX_INK);
    for (cx, cy) in [(x + t, y + t), (x + w - 2.0 * t, y + t), (x + t, y + h - 2.0 * t), (x + w - 2.0 * t, y + h - 2.0 * t)] {
        kit::rect(s, cx, cy, t, t, 0.0, PX_INK);
    }
}

fn dot_quota_row(s: &mut String, ctx: &RenderContext, q: &ProviderQuota, y: f32, row_h: f32, n: usize) {
    let pct = pct_of(q);
    let pal = super::theme_palette(EInkTheme::DotMatrix);
    let px = match n {
        1 => 6.0,
        2 => 4.0,
        _ => 3.0,
    };
    let num = format!("{pct}%");
    let num_w = kit::dot_width(&num, px);
    let num_h = 7.0 * px;
    let num_y = y + (row_h - num_h) / 2.0 - if n == 1 { 10.0 } else { 2.0 };
    kit::dot_text(s, 386.0 - num_w, num_y, px, PX_INK, &num);

    let name_y = y + if n == 3 { 14.0 } else { 22.0 };
    kit::text(s, 14.0, name_y, TextStyle::new(MONO, 12.5, 700, PX_INK), &kit::fit(&q.name.to_uppercase(), 12.5, 120.0));
    let bar_x = 14;
    let bar_w = (386.0 - num_w - 14.0 - 16.0) as i32;
    let bar_y = (name_y + if n == 3 { 6.0 } else { 8.0 }) as i32;
    super::draw_progress_bar(s, bar_x, bar_y, bar_w, if n == 3 { 7 } else { 10 }, pct, EInkTheme::DotMatrix, &pal);

    let win = primary(q).map(|w| w.label.to_uppercase()).unwrap_or_default();
    let mut sub = format!("{win} RESET {}", reset_of(q, ctx.now_ts));
    if let Some(sec) = &q.secondary {
        sub.push_str(&format!(" · {} {}%", sec.label.to_uppercase(), sec.remaining_rounded()));
    }
    let sub_y = bar_y as f32 + if n == 3 { 17.0 } else { 24.0 };
    kit::text(s, 14.0, sub_y, TextStyle::new(MONO, 9.0, 500, PX_INK), &kit::fit(&sub, 9.0, bar_w as f32));

    if n == 1 {
        if let Some(sec) = &q.secondary {
            let sp = sec.remaining_rounded();
            kit::text(s, 14.0, y + 104.0, TextStyle::new(MONO, 10.0, 700, PX_INK), &format!("{} {sp}%", sec.label.to_uppercase()));
            super::draw_progress_bar(s, 90, (y + 95.0) as i32, 296, 10, sp, EInkTheme::DotMatrix, &pal);
        }
    }
}

// ===========================================================================
// 3. BROADSHEET — newspaper front page
// ===========================================================================

const NP_INK: &str = "#111111";
const NP_SOFT: &str = "#3A3A3A";
const NP_MUTED: &str = "#6A6A6A";
const NP_RULE: &str = "#9A9A9A";

fn broadsheet(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let t = local(ctx.now_ts);

    // ---- Masthead --------------------------------------------------------------
    kit::text(&mut s, 14.0, 13.0, TextStyle::new(SANS, 8.5, 400, NP_MUTED), "第 1 版 · 总览");
    let mut dateline = format!("{} · {} 更新", format_date_cn(ctx.now_ts), format_hhmm(ctx.now_ts));
    if ctx.demo_mode {
        dateline = format!("演示版 · {dateline}");
    }
    kit::text(&mut s, 386.0, 13.0, TextStyle::new(SANS, 8.5, 400, NP_MUTED).end(), &dateline);
    kit::line(&mut s, 14.0, 18.0, 386.0, 18.0, NP_INK, 0.8);

    // ears
    kit::rect_stroke(&mut s, 14.5, 23.5, 74.0, 30.0, 0.0, NP_INK, 0.8);
    kit::text(&mut s, 51.5, 35.0, TextStyle::new(SANS, 8.0, 700, NP_INK).middle(), "本报讯");
    kit::text(
        &mut s,
        51.5,
        48.0,
        TextStyle::new(MONO, 8.0, 500, NP_SOFT).middle(),
        &format!("{} 截稿", format_hhmm(ctx.now_ts)),
    );
    kit::rect_stroke(&mut s, 311.5, 23.5, 74.0, 30.0, 0.0, NP_INK, 0.8);
    let ear_r = match ctx.device.battery_percent {
        Some(b) => format!("电量 {b}%"),
        None => "电量 --".into(),
    };
    kit::text(&mut s, 348.5, 35.0, TextStyle::new(SANS, 8.0, 700, NP_INK).middle(), &format!("{} 项行情", ctx.active_quotas.len()));
    kit::text(&mut s, 348.5, 48.0, TextStyle::new(SANS, 8.0, 400, NP_SOFT).middle(), &ear_r);

    kit::text(&mut s, 200.0, 49.0, TextStyle::new(SERIF, 29.0, 700, NP_INK).middle().spacing(5.0), "代码日报");
    kit::line(&mut s, 14.0, 59.0, 386.0, 59.0, NP_INK, 2.2);
    kit::line(&mut s, 14.0, 62.5, 386.0, 62.5, NP_INK, 0.7);

    // ---- Left column: headline story ---------------------------------------
    let col_w = 246.0;
    let (kicker, invert) = match h.status {
        AgentStatus::Done if h.fresh_done => ("号外", true),
        AgentStatus::Done => ("要闻", false),
        AgentStatus::Working => ("头条", false),
        AgentStatus::Waiting => ("急报", true),
        AgentStatus::Error => ("快讯", true),
        AgentStatus::Idle => ("社论", false),
    };
    let kick_tail = match (h.status, h.task) {
        (AgentStatus::Done, Some(t)) => format!("{} · {} 完成", t.agent, t.finish_time_hhmm()),
        (AgentStatus::Working, Some(t)) => format!("{} · 已运行 {}", t.agent, t.elapsed_display(ctx.now_ts)),
        (AgentStatus::Waiting, Some(t)) => format!("{} · 等你批示", t.agent),
        (AgentStatus::Error, Some(t)) => format!("{} · {} 中断", t.agent, t.finish_time_hhmm()),
        _ => "编辑部".into(),
    };
    if invert {
        kit::rect(&mut s, 14.0, 70.0, 34.0, 16.0, 0.0, NP_INK);
        kit::text(&mut s, 31.0, 82.0, TextStyle::new(SERIF, 11.0, 700, "#FFFFFF").middle(), kicker);
    } else {
        kit::rect_stroke(&mut s, 14.5, 70.5, 33.0, 15.0, 0.0, NP_INK, 0.9);
        kit::text(&mut s, 31.0, 82.0, TextStyle::new(SERIF, 11.0, 700, NP_INK).middle(), kicker);
    }
    kit::text(&mut s, 54.0, 82.0, TextStyle::new(SANS, 9.5, 700, NP_SOFT), &kit::fit(&kick_tail, 9.5, col_w - 40.0));

    let headline = match (h.status, h.task) {
        (AgentStatus::Idle, _) | (_, None) => "今日无新稿，编辑部静候佳音".to_string(),
        (_, Some(t)) if h.active.len() > 1 => format!("{} 位 Agent 并肩赶稿：{}", h.active.len(), t.title),
        (_, Some(t)) => t.title.clone(),
    };
    let head_lines = kit::wrap(&headline, 21.0, col_w, 2);
    for (i, l) in head_lines.iter().enumerate() {
        kit::text(&mut s, 14.0, 112.0 + i as f32 * 27.0, TextStyle::new(SERIF, 21.0, 700, NP_INK), l);
    }
    let after_head = 112.0 + (head_lines.len() as f32 - 1.0) * 27.0;
    kit::line(&mut s, 14.0, after_head + 12.0, 14.0 + col_w, after_head + 12.0, NP_RULE, 0.7);

    let lead = match (h.status, h.task) {
        (AgentStatus::Working, Some(_)) if h.active.len() > 1 => {
            let names: Vec<String> = h.active.iter().map(|a| format!("{}（{}）", a.agent, a.workspace)).collect();
            format!("本报讯 {} 正同时工作。完成时本报将第一时间刊发号外。", names.join("、"))
        }
        (AgentStatus::Working, Some(t)) => {
            let what = if t.detail.is_empty() { "本轮任务".to_string() } else { format!("「{}」", t.detail) };
            format!("【{}讯】{} 正在执行{}，已持续 {}。完成时本报将第一时间刊发号外。", t.workspace, t.agent, what, t.elapsed_display(ctx.now_ts))
        }
        (AgentStatus::Done, Some(t)) => {
            let tail = if h.fresh_done { "请回到电脑审阅成果、分配下一项任务；按确认键标记已读。" } else { "稿件已阅。" };
            format!("【{}讯】{} 于 {} 完成本轮任务，耗时 {}。{}", t.workspace, t.agent, t.finish_time_hhmm(), t.elapsed_display(ctx.now_ts), tail)
        }
        (AgentStatus::Waiting, Some(t)) => format!("【{}讯】{} 需要你的授权才能继续，请回到终端审批或回复。", t.workspace, t.agent),
        (AgentStatus::Error, Some(t)) => {
            let d = if t.detail.is_empty() { "请检查终端日志".to_string() } else { t.detail.clone() };
            format!("【{}讯】{} 的任务于 {} 意外中断：{}。", t.workspace, t.agent, t.finish_time_hhmm(), d)
        }
        _ => "启动 Codex、Antigravity 或 Claude Code 后，本报将实时跟进报道每一项任务的进展与完成时刻。".into(),
    };
    let lead_top = after_head + 30.0;
    let lead_lines_max = if after_head > 120.0 { 3 } else { 4 };
    let lead_lines = kit::wrap(&lead, 11.0, col_w, lead_lines_max);
    for (i, l) in lead_lines.iter().enumerate() {
        kit::text(&mut s, 14.0, lead_top + i as f32 * 16.5, TextStyle::new(KAI, 11.0, 400, NP_SOFT), l);
    }

    // "往期回顾" footer: previous finished tasks
    let past: Vec<&AgentTask> = ctx
        .tasks
        .iter()
        .filter(|x| x.status == AgentStatus::Done && Some(x.id.as_str()) != h.task.map(|t| t.id.as_str()))
        .take(2)
        .collect();
    let foot_y = 262.0;
    if !past.is_empty() && lead_top + lead_lines.len() as f32 * 16.5 < foot_y - 4.0 {
        kit::line(&mut s, 14.0, foot_y - 12.0, 14.0 + col_w, foot_y - 12.0, NP_INK, 0.8);
        kit::text(&mut s, 14.0, foot_y + 1.0, TextStyle::new(SERIF, 9.5, 700, NP_INK), "往期");
        for (i, p) in past.iter().enumerate() {
            let line = format!("{} {} · {}", p.finish_time_hhmm(), p.title, p.agent);
            kit::text(&mut s, 42.0, foot_y + 1.0 + i as f32 * 14.0, TextStyle::new(SANS, 9.0, 400, NP_SOFT), &kit::fit(&line, 9.0, col_w - 28.0));
        }
    }

    // ---- Right column: quota market ----------------------------------------
    kit::line(&mut s, 270.0, 70.0, 270.0, 290.0, NP_RULE, 0.8);
    let rx = 280.0;
    let rw = 106.0;
    kit::text(&mut s, rx, 83.0, TextStyle::new(SERIF, 12.5, 700, NP_INK), "额度行情");
    kit::text(&mut s, rx + rw, 83.0, TextStyle::new(MONO, 7.5, 700, NP_MUTED).end().spacing(1.0), "MARKET");
    kit::line(&mut s, rx, 89.0, rx + rw, 89.0, NP_INK, 1.4);

    let quotas = &ctx.active_quotas;
    if quotas.is_empty() {
        kit::text(&mut s, rx + rw / 2.0, 140.0, TextStyle::new(SERIF, 26.0, 700, NP_INK).middle(), "休市");
        kit::text(&mut s, rx + rw / 2.0, 162.0, TextStyle::new(SANS, 9.0, 400, NP_MUTED).middle(), "未检测到额度账号");
        kit::line(&mut s, rx, 186.0, rx + rw, 186.0, NP_RULE, 0.7);
        kit::text(&mut s, rx, 202.0, TextStyle::new(SERIF, 10.0, 700, NP_INK), "本地时间");
        kit::text(&mut s, rx, 236.0, TextStyle::new(MONO, 28.0, 700, NP_INK).spacing(-1.0), &format_hhmm(ctx.now_ts));
        kit::text(&mut s, rx, 256.0, TextStyle::new(SANS, 9.0, 400, NP_MUTED), &t.format("%Y年%m月%d日").to_string());
    } else {
        let n = quotas.len().min(3);
        let row_h = (196.0 / n as f32).min(80.0);
        for (i, q) in quotas.iter().take(3).enumerate() {
            let y = 94.0 + i as f32 * row_h;
            if i > 0 {
                kit::line(&mut s, rx, y, rx + rw, y, NP_RULE, 0.7);
            }
            let pct = pct_of(q);
            let compact = row_h < 70.0;
            let (name_y, num_y, bar_y, reset_y) = if compact {
                (y + 14.0, y + 36.0, y + 41.0, y + 57.0)
            } else {
                (y + 16.0, y + 42.0, y + 48.0, y + 64.0)
            };
            kit::text(&mut s, rx, name_y, TextStyle::new(SERIF, 11.5, 700, NP_INK), &kit::fit(&q.name, 11.5, rw - 30.0));
            if let Some(plan) = &q.plan {
                kit::text(&mut s, rx + rw, name_y, TextStyle::new(MONO, 7.5, 700, NP_MUTED).end(), &kit::fit(plan, 7.5, 34.0));
            }
            let num_size = if compact { 21.0 } else { 24.0 };
            kit::text(&mut s, rx, num_y, TextStyle::new(MONO, num_size, 700, NP_INK).spacing(-1.0), &format!("{pct}"));
            let nw = kit::width(&pct.to_string(), num_size) - pct.to_string().len() as f32;
            kit::text(&mut s, rx + nw + 1.0, num_y, TextStyle::new(MONO, 10.5, 700, NP_SOFT), "%");
            if let Some(sec) = &q.secondary {
                kit::text(
                    &mut s,
                    rx + rw,
                    num_y - 1.0,
                    TextStyle::new(MONO, 8.5, 700, NP_SOFT).end(),
                    &format!("{} {}%", kit::fit(&sec.label, 8.5, 44.0), sec.remaining_rounded()),
                );
            }
            super::draw_progress_bar(&mut s, rx as i32, bar_y as i32, rw as i32, 6, pct, EInkTheme::Broadsheet, &super::theme_palette(EInkTheme::Broadsheet));
            kit::text(&mut s, rx, reset_y, TextStyle::new(SANS, 8.0, 400, NP_MUTED), &kit::fit(&reset_of(q, ctx.now_ts), 8.0, rw));
        }
        if n == 1 {
            kit::line(&mut s, rx, 186.0, rx + rw, 186.0, NP_RULE, 0.7);
            kit::text(&mut s, rx, 202.0, TextStyle::new(SERIF, 10.0, 700, NP_INK), "本地时间");
            kit::text(&mut s, rx, 236.0, TextStyle::new(MONO, 28.0, 700, NP_INK).spacing(-1.0), &format_hhmm(ctx.now_ts));
            kit::text(&mut s, rx, 256.0, TextStyle::new(SANS, 9.0, 400, NP_MUTED), &t.format("%Y年%m月%d日").to_string());
        }
    }

    s.push_str("</svg>");
    s
}
