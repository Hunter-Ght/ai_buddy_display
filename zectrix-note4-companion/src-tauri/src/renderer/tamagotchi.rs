//! Retro Tamagotchi pocket-pet E-Ink theme ("电子宠物").
//!
//! Turns the entire 400×300 screen into a crisp, zero-blur retro LCD handheld pet:
//! pixel-art mascot across all 5 states (`Working`, `Waiting`, `Done`, `Error`, `Idle`),
//! mood hearts synced to AI quota energy (hollow when unknown), and a bottom status deck
//! where exactly one key lights up per state.

use std::fmt::Write as _;

use super::apple::{self, duration, hero, hhmm, name, pct, t, tc, te, Hero};
use super::kit;
use crate::models::{AgentStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

const INK: &str = "#1D2B1B";
const MID: &str = "#4F624B";
const SOFT: &str = "#A6B598";
const SHELL: &str = "#F4EFE4";
const LCD_BG: &str = "#DCE4C8";
const HEART_RED: &str = "#DF4858";
const BTN_WAIT: &str = "#E05A2B";
const BTN_DONE: &str = "#2B8A5B";
const BTN_WORK: &str = "#2E5EAA";
const BTN_ERR: &str = "#C92A2A";
const WHITE: &str = "#FFFFFF";

pub fn render(ctx: &RenderContext) -> Option<String> {
    if ctx.theme != EInkTheme::Tamagotchi {
        return None;
    }
    Some(match ctx.page {
        PageKind::Timeline => apple::journal(ctx),
        PageKind::QuotaDetail => apple::allowance(ctx),
        _ => overview(ctx),
    })
}

/// Draw a pixel bitmap (each '#' = ink, '+' = mid grey, '.' = transparent) at `(ox, oy)` with cell size `px`.
fn draw_sprite_colored(s: &mut String, rows: &[&str], ox: f32, oy: f32, px: f32, ink: &str, soft: &str) {
    let mut ink_d = String::new();
    let mut mid_d = String::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            let x = ox + c as f32 * px;
            let y = oy + r as f32 * px;
            match ch {
                '#' => {
                    let _ = write!(ink_d, "M{x:.1} {y:.1}h{px:.1}v{px:.1}h-{px:.1}z");
                }
                '+' => {
                    let _ = write!(mid_d, "M{x:.1} {y:.1}h{px:.1}v{px:.1}h-{px:.1}z");
                }
                _ => {}
            }
        }
    }
    if !mid_d.is_empty() {
        let _ = write!(s, r##"<path d="{mid_d}" fill="{soft}"/>"##);
    }
    if !ink_d.is_empty() {
        let _ = write!(s, r##"<path d="{ink_d}" fill="{ink}"/>"##);
    }
}

fn draw_sprite(s: &mut String, rows: &[&str], ox: f32, oy: f32, px: f32) {
    draw_sprite_colored(s, rows, ox, oy, px, INK, SOFT);
}

const HEART_FULL: &[&str] = &[
    ".##.##.",
    "#######",
    "#######",
    ".#####.",
    "..###..",
    "...#...",
];

const HEART_EMPTY: &[&str] = &[
    ".##.##.",
    "#..#..#",
    "#.....#",
    ".#...#.",
    "..#.#..",
    "...#...",
];

// 20×18 cute round bunny-cat pixel pet sprites (5 expressions!)
const PET_WORKING: &[&str] = &[
    "....###......###....",
    "...#...#....#...#...",
    "...#...######...#...",
    "...#............#...",
    "..#..............#..",
    "..#..##......##..#..",
    "..#....#....#....#..",
    "..#..##......##..#..",
    "..#..++..##..++..#..",
    "..#......##......#..",
    "...#............#...",
    "....##........##....",
    "...#..########..#...",
    "..#..#++++++++#..#..",
    "..#..#++++++++#..#..",
    "..####++++++++####..",
    ".....##########.....",
    "....................",
];

const PET_WAITING: &[&str] = &[
    "....###......###....",
    "...#...#....#...#...",
    "...#...######...#...",
    "...#............#...",
    "..#..............#..",
    "..#...##....##...#..",
    "..#..#.#...#.#...#..",
    "..#...##....##...#..",
    "..#..++......++..#..",
    "..#.....####.....#..",
    "..#......##......#..",
    "...#............#...",
    "....###......###....",
    "...#...######...#...",
    "..#..............#..",
    "..###..........###..",
    ".....##########.....",
    "....................",
];

const PET_DONE: &[&str] = &[
    ".#..###......###..#.",
    "###.#..#....#..#.###",
    ".#.#...######...#.#.",
    "...#............#...",
    "..#..............#..",
    "..#...##....##...#..",
    "..#..#..#..#..#..#..",
    "..#..++......++..#..",
    "..#....#....#....#..",
    "..#.....####.....#..",
    "...#............#...",
    "..##............##..",
    ".#..###......###..#.",
    "..#....######....#..",
    "...#............#...",
    "....###......###....",
    ".......######.......",
    "....................",
];

const PET_ERROR: &[&str] = &[
    "....###......###....",
    "...#...#....#...#...",
    "...#...######...#...",
    "...#............#...",
    "..#..............#..",
    "..#..#.#....#.#..#..",
    "..#...#......#...#..",
    "..#..#.#....#.#..#..",
    "..#..++......++..#..",
    "..#.....####.....#..",
    "..#....#....#....#..",
    "...#............#...",
    "....###......###....",
    "...#...######...#...",
    "...#............#...",
    "....###......###....",
    ".......######.......",
    "....................",
];

const PET_IDLE: &[&str] = &[
    "....................",
    "....................",
    "....###......###....",
    "...#...#....#...#...",
    "...#...######...#...",
    "..#..............#..",
    "..#..............#..",
    "..#..###....###..#..",
    "..#..++......++..#..",
    "..#......##......#..",
    "..#..............#..",
    "..#..............#..",
    "...#............#...",
    "...##############...",
    "..#++++++++++++++#..",
    "..################..",
    "....................",
    "....................",
];

fn pet_phrase(h: &Hero) -> &'static str {
    if h.active.len() > 1 {
        return "双倍努力中!";
    }
    match h.status {
        AgentStatus::Working => "敲代码哒哒哒…",
        AgentStatus::Waiting => "主人快看我!",
        AgentStatus::Done => "耶! 喂小蛋糕~",
        AgentStatus::Error => "呜呜晕掉了…",
        AgentStatus::Idle => "呼呼打盹中…",
    }
}

fn overview(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(18_000);
    kit::svg_open(&mut s, SHELL);
    let h = hero(ctx);

    // Outer pocket-pet bezel border
    kit::rect_stroke(&mut s, 6.0, 6.0, 388.0, 288.0, 20.0, INK, 2.4);

    // Top handheld brand strip + pixel mood hearts
    t(&mut s, 22.0, 28.0, 10.5, 700, INK, "LX04 · PET");

    // 5 pixel hearts reflecting average remaining quota (coral-red when filled!)
    let filled_hearts = if ctx.active_quotas.is_empty() {
        0
    } else {
        let sum: u32 = ctx.active_quotas.iter().map(|q| pct(q) as u32).sum();
        let avg = sum / ctx.active_quotas.len() as u32;
        ((avg as f32 / 20.0).ceil() as usize).clamp(1, 5)
    };
    for i in 0..5 {
        if i < filled_hearts {
            draw_sprite_colored(&mut s, HEART_FULL, 134.0 + i as f32 * 18.0, 17.0, 2.0, HEART_RED, SOFT);
        } else {
            draw_sprite_colored(&mut s, HEART_EMPTY, 134.0 + i as f32 * 18.0, 17.0, 2.0, MID, SOFT);
        }
    }
    te(&mut s, 378.0, 28.0, 11.0, 700, INK, &hhmm(ctx.now_ts));

    // Inner recessed LCD screen
    kit::rect(&mut s, 16.0, 38.0, 368.0, 212.0, 10.0, LCD_BG);
    kit::rect_stroke(&mut s, 16.0, 38.0, 368.0, 212.0, 10.0, INK, 2.0);

    // Subtle LCD dot-grid floor line on left stage
    for gx in (26..182).step_by(8) {
        kit::rect(&mut s, gx as f32, 212.0, 4.0, 2.0, 0.0, SOFT);
    }

    // Left LCD stage: animated pixel pet!
    let sprite = match h.status {
        AgentStatus::Working => PET_WORKING,
        AgentStatus::Waiting => PET_WAITING,
        AgentStatus::Done => PET_DONE,
        AgentStatus::Error => PET_ERROR,
        AgentStatus::Idle => PET_IDLE,
    };
    // Static per state: the whole sprite jumping every animation tick would force a
    // large e-ink redraw; the three typing dots carry the "working" motion instead.
    let bob_y = match h.status {
        AgentStatus::Waiting => -5.0,
        AgentStatus::Done => -4.0,
        _ => 0.0,
    };
    draw_sprite(&mut s, sprite, 42.0, 90.0 + bob_y, 6.0);

    // Tiny pixel speech banner above the pet
    let loud = h.status == AgentStatus::Waiting;
    let (pbg, pfg) = if loud { (BTN_WAIT, WHITE) } else { (WHITE, INK) };
    kit::rect(&mut s, 26.0, 48.0, 152.0, 26.0, 6.0, pbg);
    kit::rect_stroke(&mut s, 26.0, 48.0, 152.0, 26.0, 6.0, if loud { BTN_WAIT } else { INK }, 1.6);
    tc(&mut s, 102.0, 65.5, 12.0, 700, pfg, pet_phrase(&h));

    // Pixel state decoration near top-right of pet
    match h.status {
        AgentStatus::Idle => {
            t(&mut s, 154.0, 98.0, 10.0, 700, MID, "z");
            t(&mut s, 163.0, 88.0, 13.0, 700, INK, "Z");
        }
        AgentStatus::Waiting => {
            kit::rect(&mut s, 160.0, 82.0, 16.0, 16.0, 3.0, INK);
            tc(&mut s, 168.0, 94.5, 12.0, 700, WHITE, "!");
        }
        AgentStatus::Working => {
            for i in 0..3 {
                let col = if i == ctx.anim_frame % 3 { INK } else { SOFT };
                kit::rect(&mut s, 152.0 + i as f32 * 8.0, 88.0, 4.0, 4.0, 0.0, col);
            }
        }
        _ => {}
    }

    // Bottom pet caption under floor
    let agent_line = match h.task {
        _ if h.active.len() > 1 => format!("{} 个 Agent 并行", h.active.len()),
        Some(task) if h.status != AgentStatus::Idle => {
            format!("{} · {}", task.agent, duration(task, ctx.now_ts))
        }
        _ => apple::date_cn(ctx.now_ts),
    };
    tc(&mut s, 102.0, 236.0, 10.5, 600, MID, &kit::fit(&agent_line, 10.5, 156.0));

    // Vertical pixel divider inside LCD
    for gy in (48..240).step_by(6) {
        kit::rect(&mut s, 190.0, gy as f32, 1.5, 3.0, 0.0, SOFT);
    }

    // Right LCD panel: Task title + Pixel Energy Quota Bars
    let rx = 202.0;
    let rw = 170.0;
    let state_label = match h.status {
        AgentStatus::Working => "专注模式 · WORKING",
        AgentStatus::Waiting => "等待确认 · WAITING",
        AgentStatus::Done => "任务达成 · DONE",
        AgentStatus::Error => "需要关注 · ERROR",
        AgentStatus::Idle => "休息时间 · IDLE",
    };
    t(&mut s, rx, 62.0, 10.5, 700, if loud { INK } else { MID }, state_label);
    if h.fresh {
        // unread completion, same cue as the other themes
        kit::circle(&mut s, rx + rw - 4.0, 58.5, 4.0, INK);
    }

    let title_str = match h.task {
        Some(task) if h.status != AgentStatus::Idle => task.title.as_str(),
        _ => "暂无进行中任务，放心摸鱼",
    };
    let lines = kit::wrap(title_str, 12.5, rw, 2);
    for (idx, ln) in lines.iter().enumerate() {
        t(&mut s, rx, 83.0 + idx as f32 * 17.0, 12.5, 700, INK, ln);
    }

    kit::rect(&mut s, rx, 114.0, rw, 1.2, 0.0, SOFT);

    // Pixel-block quota energy bars (max 3)
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        t(&mut s, rx, 146.0, 11.0, 400, MID, "未检测到 AI 额度");
    } else {
        let step = if qs.len() >= 3 { 40.0 } else { 46.0 };
        for (i, q) in qs.iter().enumerate() {
            let y = 135.0 + i as f32 * step;
            let p = pct(q);
            t(&mut s, rx, y, 10.5, 600, MID, &format!("{} 能量", name(q)));
            te(&mut s, rx + rw, y, 12.0, 700, INK, &format!("{p}%"));

            // 14 chunky pixel energy segments
            let segs = 14usize;
            let filled = ((p as f32 / 100.0) * segs as f32).round() as usize;
            let seg_w = 9.0;
            let gap = 3.2;
            kit::rect_stroke(&mut s, rx, y + 6.0, rw, 12.0, 2.0, INK, 1.3);
            for k in 0..segs {
                let sx = rx + 3.0 + k as f32 * (seg_w + gap);
                if k < filled {
                    kit::rect(&mut s, sx, y + 8.5, seg_w - 1.0, 7.0, 0.5, INK);
                } else {
                    kit::rect(&mut s, sx, y + 11.0, seg_w - 1.0, 2.0, 0.0, SOFT);
                }
            }
        }
    }

    // Bottom retro handheld status deck: exactly one key lights up per state
    let deck = [
        ("专注", h.status == AgentStatus::Working, BTN_WORK),
        ("确认", h.status == AgentStatus::Waiting, BTN_WAIT),
        ("投喂", h.status == AgentStatus::Done, BTN_DONE),
        ("求助", h.status == AgentStatus::Error, BTN_ERR),
        ("休息", h.status == AgentStatus::Idle, INK),
    ];
    let (kw, gap) = (64.0, 7.0);
    for (i, (lbl, active, col)) in deck.iter().enumerate() {
        let bx = 26.0 + i as f32 * (kw + gap);
        let by = 259.0;
        if *active {
            kit::rect(&mut s, bx, by, kw, 24.0, 12.0, col);
            tc(&mut s, bx + kw / 2.0, by + 16.0, 11.0, 700, WHITE, lbl);
        } else {
            kit::rect(&mut s, bx, by, kw, 24.0, 12.0, WHITE);
            kit::rect_stroke(&mut s, bx, by, kw, 24.0, 12.0, INK, 1.4);
            tc(&mut s, bx + kw / 2.0, by + 16.0, 11.0, 600, MID, lbl);
        }
    }

    s.push_str("</svg>");
    s
}
