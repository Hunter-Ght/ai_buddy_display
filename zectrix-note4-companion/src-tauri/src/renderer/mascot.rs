//! Character themes: 噜噜 and 豆姐 keep you company on the e-ink screen.
//!
//! The character is a pre-processed greyscale sticker (precise cut-out, soft tone mapping,
//! bold outline) bundled with the app. Layout is the same for both: the character on the
//! left, a speech bubble that says the status in the character's own voice, and a plain
//! status line + labelled quota bars on the right, so it stays readable at a glance.
//! "等你确认" inverts the bubble, exactly like the other glanceable themes.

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

static LULU_PNG: &[u8] = include_bytes!("../../assets/characters/lulu.png");
static DOU_PNG: &[u8] = include_bytes!("../../assets/characters/doujie.png");

fn data_uri(cell: &'static OnceLock<String>, bytes: &[u8]) -> &'static str {
    cell.get_or_init(|| {
        format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
    })
}

fn lulu_uri() -> &'static str {
    static C: OnceLock<String> = OnceLock::new();
    data_uri(&C, LULU_PNG)
}

fn dou_uri() -> &'static str {
    static C: OnceLock<String> = OnceLock::new();
    data_uri(&C, DOU_PNG)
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

/// What the character says (big) for each state.
fn line(who: Who, h: &Hero) -> String {
    if h.active.len() > 1 {
        return match who {
            Who::Lulu => format!("{} 个一起忙！", h.active.len()),
            Who::Dou => format!("{} 个都在跑", h.active.len()),
        };
    }
    match (who, h.status) {
        (Who::Lulu, AgentStatus::Working) => "在写啦…".into(),
        (Who::Lulu, AgentStatus::Waiting) => "等你点头！".into(),
        (Who::Lulu, AgentStatus::Done) => "搞定啦～".into(),
        (Who::Lulu, AgentStatus::Error) => "呜，出错了".into(),
        (Who::Lulu, AgentStatus::Idle) => "躺平中…".into(),
        (Who::Dou, AgentStatus::Working) => "我盯着呢".into(),
        (Who::Dou, AgentStatus::Waiting) => "等你确认！".into(),
        (Who::Dou, AgentStatus::Done) => "辛苦啦，干杯～".into(),
        (Who::Dou, AgentStatus::Error) => "出了点状况".into(),
        (Who::Dou, AgentStatus::Idle) => "今天也辛苦啦".into(),
    }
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
    let mut s = String::with_capacity(260_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);

    // Character sticker
    let (uri, x, y, w, hh) = match who {
        // 435 x 520 source
        Who::Lulu => (lulu_uri(), -4.0, 52.0, 208.0, 248.6),
        // 378 x 440 source
        Who::Dou => (dou_uri(), 6.0, 70.0, 196.0, 228.1),
    };
    let _ = write!(
        s,
        r##"<image x="{x}" y="{y}" width="{w}" height="{hh:.1}" preserveAspectRatio="xMidYMid meet" href="{uri}" xlink:href="{uri}"/>"##
    );

    // Little state props around the head
    let (hx, hy) = match who {
        Who::Lulu => (172.0, 70.0),
        Who::Dou => (176.0, 82.0),
    };
    props(&mut s, h.status, hx, hy, ctx.anim_frame);

    // Speech bubble (tail points down-left toward the character)
    let loud = h.status == AgentStatus::Waiting;
    let (bg, fg, sub) = if loud { (INK, WHITE, "#CFCFCF") } else { (WHITE, INK, GREY) };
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
    let said = line(who, &h);
    let size = if kit::width(&said, 22.0) > bw - 28.0 { 19.0 } else { 22.0 };
    tc(&mut s, bx + bw / 2.0, by + 41.0, size, 700, fg, &said);
    let bubble_sub = match h.task {
        _ if h.active.len() > 1 => h.active.iter().map(|t| t.title.as_str()).collect::<Vec<_>>().join(" / "),
        Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
        _ => apple::date_cn(ctx.now_ts),
    };
    tc(&mut s, bx + bw / 2.0, by + 63.0, 11.0, 400, sub, &kit::fit(&bubble_sub, 11.0, bw - 30.0));

    // Status line
    let sx = 214.0;
    status_icon(&mut s, sx + 7.0, 135.0, 7.5, h.status, ctx.anim_frame, INK, WHITE);
    t(&mut s, sx + 20.0, 140.0, 13.0, 700, INK, &kit::fit(&status_text(&h), 13.0, 150.0));
    if h.fresh {
        kit::circle(&mut s, 382.0, 135.0, 4.0, INK);
    }
    let when = match h.task {
        Some(t) if h.status == AgentStatus::Done => format!("{} · 用时 {}", hhmm(apple::event_ts(t)), duration(t, ctx.now_ts)),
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
            for (i, (dx, dy, sz)) in [(0.0, 8.0, 11.0), (10.0, -4.0, 14.0), (22.0, -18.0, 17.0)].iter().enumerate() {
                let _ = i;
                kit::text(s, x - 6.0 + dx, y + dy, kit::TextStyle::new("Inter", *sz, 700, INK), "z");
            }
        }
        AgentStatus::Working => {
            for i in 0..3 {
                let lit = i == frame % 3;
                kit::circle(s, x - 6.0 + i as f32 * 9.0, y + 4.0, 3.2, if lit { INK } else { LIGHT });
            }
        }
    }
}
