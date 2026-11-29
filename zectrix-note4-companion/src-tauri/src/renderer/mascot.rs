//! Character themes: 噜噜 and 豆姐 keep you company on the e-ink screen.
//!
//! Each character ships with 5 state-matched greyscale stickers (`Working`, `Waiting`,
//! `Done`, `Error`, `Idle`) rendered with matching cut-out, E-Ink tone curve, and bold
//! sticker outline. Layout stays glanceable: expressive character on the left, an
//! in-character speech bubble (inverting on `Waiting`), and status + labelled quota bars
//! on the right.

use std::fmt::Write as _;
use std::sync::OnceLock;

use base64::Engine as _;

use super::apple::{self, duration, hero, hhmm, name, pct, status_icon, t, tc, te, Hero};
use super::kit;
use crate::models::{AgentStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

const INK: &str = "#111111";
const GREY: &str = "#6E6E6E";
const LIGHT: &str = "#D4D4D4";
const WHITE: &str = "#FFFFFF";

// 噜噜 — 5 state expressions (original lulu.png starry eyes shines as Waiting)
static LULU_WORKING_PNG: &[u8] = include_bytes!("../../assets/characters/lulu_working.png");
static LULU_WAITING_PNG: &[u8] = include_bytes!("../../assets/characters/lulu.png");
static LULU_DONE_PNG: &[u8] = include_bytes!("../../assets/characters/lulu_done.png");
static LULU_ERROR_PNG: &[u8] = include_bytes!("../../assets/characters/lulu_error.png");
static LULU_IDLE_PNG: &[u8] = include_bytes!("../../assets/characters/lulu_idle.png");

// 豆姐 — 5 state expressions (original doujie.png calm smile shines as Idle)
static DOU_WORKING_PNG: &[u8] = include_bytes!("../../assets/characters/doujie_working.png");
static DOU_WAITING_PNG: &[u8] = include_bytes!("../../assets/characters/doujie_waiting.png");
static DOU_DONE_PNG: &[u8] = include_bytes!("../../assets/characters/doujie_done.png");
static DOU_ERROR_PNG: &[u8] = include_bytes!("../../assets/characters/doujie_error.png");
static DOU_IDLE_PNG: &[u8] = include_bytes!("../../assets/characters/doujie.png");

fn data_uri(cell: &'static OnceLock<String>, bytes: &[u8]) -> &'static str {
    cell.get_or_init(|| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    })
}

fn sticker_uri(who: Who, status: AgentStatus) -> &'static str {
    match (who, status) {
        (Who::Lulu, AgentStatus::Working) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, LULU_WORKING_PNG)
        }
        (Who::Lulu, AgentStatus::Waiting) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, LULU_WAITING_PNG)
        }
        (Who::Lulu, AgentStatus::Done) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, LULU_DONE_PNG)
        }
        (Who::Lulu, AgentStatus::Error) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, LULU_ERROR_PNG)
        }
        (Who::Lulu, AgentStatus::Idle) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, LULU_IDLE_PNG)
        }
        (Who::Dou, AgentStatus::Working) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, DOU_WORKING_PNG)
        }
        (Who::Dou, AgentStatus::Waiting) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, DOU_WAITING_PNG)
        }
        (Who::Dou, AgentStatus::Done) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, DOU_DONE_PNG)
        }
        (Who::Dou, AgentStatus::Error) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, DOU_ERROR_PNG)
        }
        (Who::Dou, AgentStatus::Idle) => {
            static C: OnceLock<String> = OnceLock::new();
            data_uri(&C, DOU_IDLE_PNG)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Lulu,
    Dou,
}

pub fn render(ctx: &RenderContext) -> Option<String> {
    let who = match ctx.theme {
        EInkTheme::Lulu => Who::Lulu,
        EInkTheme::Doujie => Who::Dou,
        _ => return None,
    };
    Some(match ctx.page {
        PageKind::Timeline => apple::journal(ctx),
        PageKind::QuotaDetail => apple::allowance(ctx),
        _ => overview(ctx, who),
    })
}

/// Stable lightweight hash so phrase rotation changes per task / hour without flickering per frame.
fn pick_phrase<'a>(pool: &'a [&'a str], seed: &str) -> &'a str {
    let mut h: u64 = 14695981039346656037;
    for b in seed.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    pool[(h as usize) % pool.len()]
}

/// What the character says (big) for each state — multiple in-character lines per state.
fn line(who: Who, h: &Hero, now_ts: i64) -> String {
    if h.active.len() > 1 {
        return match who {
            Who::Lulu => format!("{} 个一起忙！", h.active.len()),
            Who::Dou => format!("{} 个都在跑", h.active.len()),
        };
    }
    let seed = match h.task {
        Some(t) if h.status != AgentStatus::Idle => format!("{}:{}", t.id, t.title),
        _ => format!("idle-{}", now_ts / 3600),
    };
    let pool: &[&str] = match (who, h.status) {
        (Who::Lulu, AgentStatus::Working) => &["在写啦…", "哒哒哒码字中", "专心干活中…", "冲呀冲呀…"],
        (Who::Lulu, AgentStatus::Waiting) => &["等你点头！", "快来看看呀！", "这个行不行？"],
        (Who::Lulu, AgentStatus::Done) => &["搞定啦～", "写完咯！夸我", "收工！好耶～", "大功告成～"],
        (Who::Lulu, AgentStatus::Error) => &["呜，出错了", "哎呀卡壳啦", "救救噜噜…"],
        (Who::Lulu, AgentStatus::Idle) => &["躺平中…", "呼呼大睡中", "摸鱼发呆中", "歇会儿再战"],
        (Who::Dou, AgentStatus::Working) => &["我盯着呢", "放心，在跑着", "稳稳推进中", "交给我吧"],
        (Who::Dou, AgentStatus::Waiting) => &["等你确认！", "来把把关？", "等你拍板啦"],
        (Who::Dou, AgentStatus::Done) => &["辛苦啦，干杯～", "漂亮，搞定了", "收工喝一杯～", "这波很稳！"],
        (Who::Dou, AgentStatus::Error) => &["出了点状况", "卡住了，看看？", "别急，排查下"],
        (Who::Dou, AgentStatus::Idle) => &["今天也辛苦啦", "歇口气吧～", "随时叫我哦", "保持好节奏"],
    };
    pick_phrase(pool, &seed).to_string()
}

/// Plain-language status under the bubble: "Codex 完成了".
fn status_text(h: &Hero) -> String {
    match h.task {
        _ if h.active.len() > 1 => "多个 Agent 正在工作".into(),
        Some(t) if h.status != AgentStatus::Idle => {
            let v = match h.status {
                AgentStatus::Working => "正在写代码",
                AgentStatus::Waiting => "在等你确认",
                AgentStatus::Done => "完成了",
                AgentStatus::Error => "出错了",
                AgentStatus::Idle => "休息中",
            };
            format!("{} {v}", t.agent)
        }
        _ => "没有进行中的任务".into(),
    }
}

fn overview(ctx: &RenderContext, who: Who) -> String {
    let mut s = String::with_capacity(280_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);

    // Character sticker matched to the current AgentStatus + subtle emotional posture tilt
    let uri = sticker_uri(who, h.status);
    let (x, y, w, hh) = match who {
        // 435 x 520 source
        Who::Lulu => (-4.0, 52.0, 208.0, 248.6),
        // 378 x 440 source
        Who::Dou => (6.0, 70.0, 196.0, 228.1),
    };
    let (dy, rot_deg) = match h.status {
        AgentStatus::Working => {
            let phase = ctx.anim_frame % 2;
            if phase == 0 {
                (0.0, 1.2)
            } else {
                (-1.5, -1.0)
            }
        }
        AgentStatus::Waiting => (-1.5, 2.0),
        AgentStatus::Done => (-2.5, -1.2),
        AgentStatus::Error => (2.0, -1.8),
        AgentStatus::Idle => (1.5, -1.4),
    };
    let pivot_x = x + w * 0.5;
    let pivot_y = y + hh * 0.85;
    let _ = write!(
        s,
        r##"<g transform="translate(0,{dy:.1}) rotate({rot_deg:.1} {pivot_x:.1} {pivot_y:.1})"><image x="{x}" y="{y}" width="{w}" height="{hh:.1}" preserveAspectRatio="xMidYMid meet" href="{uri}" xlink:href="{uri}"/></g>"##
    );

    // Little state props around the head
    let (hx, hy) = match who {
        Who::Lulu => (172.0, 70.0),
        Who::Dou => (176.0, 82.0),
    };
    props(&mut s, h.status, hx, hy, ctx.anim_frame);

    // Speech bubble (tail points down-left toward the character)
    let loud = h.status == AgentStatus::Waiting;
    let (bg, fg, sub) = if loud {
        (INK, WHITE, "#CFCFCF")
    } else {
        (WHITE, INK, GREY)
    };
    let (bx, by, bw, bh) = (196.0, 12.0, 192.0, 80.0);
    let _ = write!(
        s,
        r##"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}" fill="{bg}" stroke="{INK}" stroke-width="2.6" stroke-linejoin="round"/>"##,
        bx + 18.0,
        by + bh - 6.0,
        bx - 10.0,
        by + bh + 22.0,
        bx + 44.0,
        by + bh - 2.0
    );
    kit::rect(&mut s, bx, by, bw, bh, 28.0, bg);
    kit::rect_stroke(&mut s, bx, by, bw, bh, 28.0, INK, 2.6);
    // hide the tail seam inside the bubble
    kit::rect(&mut s, bx + 16.0, by + bh - 8.0, 30.0, 6.5, 0.0, bg);
    let said = line(who, &h, ctx.now_ts);
    let size = if kit::width(&said, 22.0) > bw - 28.0 {
        19.0
    } else {
        22.0
    };
    tc(&mut s, bx + bw / 2.0, by + 41.0, size, 700, fg, &said);
    let bubble_sub = match h.task {
        _ if h.active.len() > 1 => h
            .active
            .iter()
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>()
            .join(" / "),
        Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
        _ => apple::date_cn(ctx.now_ts),
    };
    tc(
        &mut s,
        bx + bw / 2.0,
        by + 63.0,
        11.0,
        400,
        sub,
        &kit::fit(&bubble_sub, 11.0, bw - 30.0),
    );

    // Status line
    let sx = 214.0;
    status_icon(&mut s, sx + 7.0, 135.0, 7.5, h.status, ctx.anim_frame, INK, WHITE);
    t(
        &mut s,
        sx + 20.0,
        140.0,
        13.0,
        700,
        INK,
        &kit::fit(&status_text(&h), 13.0, 150.0),
    );
    if h.fresh {
        kit::circle(&mut s, 382.0, 135.0, 4.0, INK);
    }
    let when = match h.task {
        Some(t) if h.status == AgentStatus::Done => {
            format!("{} · 用时 {}", hhmm(apple::event_ts(t)), duration(t, ctx.now_ts))
        }
        Some(t) if h.status != AgentStatus::Idle => format!("已 {}", duration(t, ctx.now_ts)),
        _ => hhmm(ctx.now_ts),
    };
    t(&mut s, sx, 160.0, 11.0, 400, GREY, &when);
    kit::rect(&mut s, sx, 172.0, 388.0 - sx, 1.0, 0.0, LIGHT);

    // Quotas: labelled bars
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        t(&mut s, sx, 198.0, 11.0, 400, GREY, "暂未检测到 AI 额度");
    }
    let step = if qs.len() >= 3 { 36.0 } else { 42.0 };
    for (i, q) in qs.iter().enumerate() {
        let y = 194.0 + i as f32 * step;
        let p = pct(q);
        t(&mut s, sx, y, 11.0, 400, GREY, &format!("{} 剩余", name(q)));
        te(&mut s, 388.0, y, 13.0, 700, INK, &format!("{p}%"));
        let bw = 388.0 - sx;
        kit::rect_stroke(&mut s, sx, y + 7.0, bw, 9.0, 4.5, INK, 1.4);
        let fill = (bw - 4.0) * p.min(100) as f32 / 100.0;
        if fill > 0.5 {
            kit::rect(&mut s, sx + 2.0, y + 9.0, fill.max(5.0), 5.0, 2.5, INK);
        }
    }
    s.push_str("</svg>");
    s
}

fn sparkle(s: &mut String, cx: f32, cy: f32, r: f32) {
    let k = r * 0.28;
    let _ = write!(
        s,
        r##"<path d="M{cx:.1} {:.1} L{:.1} {:.1} L{:.1} {cy:.1} L{:.1} {:.1} L{cx:.1} {:.1} L{:.1} {:.1} L{:.1} {cy:.1} L{:.1} {:.1} Z" fill="{INK}"/>"##,
        cy - r,
        cx + k,
        cy - k,
        cx + r,
        cx + k,
        cy + k,
        cy + r,
        cx - k,
        cy + k,
        cx - r,
        cx - k,
        cy - k
    );
}

/// Small hand-drawn props next to the head: sparkles, "!", sweat drop, z z z, typing dots.
fn props(s: &mut String, status: AgentStatus, x: f32, y: f32, frame: usize) {
    match status {
        AgentStatus::Done => {
            sparkle(s, x, y, 9.0);
            sparkle(s, x + 14.0, y + 20.0, 5.0);
            sparkle(s, 16.0, y + 10.0, 6.0);
        }
        AgentStatus::Waiting => {
            kit::circle(s, x + 2.0, y + 2.0, 12.0, INK);
            kit::rect(s, x + 0.2, y - 5.5, 3.6, 9.0, 1.8, WHITE);
            kit::circle(s, x + 2.0, y + 8.0, 2.0, WHITE);
        }
        AgentStatus::Error => {
            let _ = write!(
                s,
                r##"<path d="M{x:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {x:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {x:.1} {:.1} Z" fill="{WHITE}" stroke="{INK}" stroke-width="2.2" stroke-linejoin="round"/>"##,
                y - 10.0,
                x + 9.0,
                y + 2.0,
                x + 7.0,
                y + 10.0,
                y + 10.0,
                x - 7.0,
                y + 10.0,
                x - 9.0,
                y + 2.0,
                y - 10.0
            );
        }
        AgentStatus::Idle => {
            for (dx, dy, sz) in [(0.0, 8.0, 11.0), (10.0, -4.0, 14.0), (22.0, -18.0, 17.0)] {
                kit::text(s, x - 6.0 + dx, y + dy, kit::TextStyle::new("Inter", sz, 700, INK), "z");
            }
        }
        AgentStatus::Working => {
            for i in 0..3 {
                let lit = i == frame % 3;
                kit::circle(
                    s,
                    x - 6.0 + i as f32 * 9.0,
                    y + 4.0,
                    3.2,
                    if lit { INK } else { LIGHT },
                );
            }
        }
    }
}
