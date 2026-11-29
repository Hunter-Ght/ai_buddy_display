//! Data-driven Character Pack template engine (`mascot.rs`).
//!
//! Renders expressive desk-companion characters (`噜噜`, `豆姐`, `奶牛猫团子`, `佛系水豚`)
//! from a single declarative `CharacterSpec`:
//! - 5 state-matched transparent greyscale stickers (`Working`, `Waiting`, `Done`, `Error`, `Idle`)
//! - Custom bubble silhouette (`Pill`, `Stationery`, `ZenSoft`) and typography
//! - In-character rotating speech lines (stable per task/hour) and gentle quota wording
//! - Subtle posture tilt & breathing rhythm on `Working`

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

// ---------------------------------------------------------------------------
// Bundled 5-state sticker packs
// ---------------------------------------------------------------------------

// 噜噜 (435×520)
static LULU_WORKING: &[u8] = include_bytes!("../../assets/characters/lulu_working.png");
static LULU_WAITING: &[u8] = include_bytes!("../../assets/characters/lulu.png");
static LULU_DONE: &[u8] = include_bytes!("../../assets/characters/lulu_done.png");
static LULU_ERROR: &[u8] = include_bytes!("../../assets/characters/lulu_error.png");
static LULU_IDLE: &[u8] = include_bytes!("../../assets/characters/lulu_idle.png");

// 豆姐 (378×440)
static DOU_WORKING: &[u8] = include_bytes!("../../assets/characters/doujie_working.png");
static DOU_WAITING: &[u8] = include_bytes!("../../assets/characters/doujie_waiting.png");
static DOU_DONE: &[u8] = include_bytes!("../../assets/characters/doujie_done.png");
static DOU_ERROR: &[u8] = include_bytes!("../../assets/characters/doujie_error.png");
static DOU_IDLE: &[u8] = include_bytes!("../../assets/characters/doujie.png");

// 奶牛猫团子 (420×480)
static MOCHI_WORKING: &[u8] = include_bytes!("../../assets/characters/mochi_working.png");
static MOCHI_WAITING: &[u8] = include_bytes!("../../assets/characters/mochi_waiting.png");
static MOCHI_DONE: &[u8] = include_bytes!("../../assets/characters/mochi_done.png");
static MOCHI_ERROR: &[u8] = include_bytes!("../../assets/characters/mochi_error.png");
static MOCHI_IDLE: &[u8] = include_bytes!("../../assets/characters/mochi_idle.png");

// 佛系水豚 (400×480)
static CAPY_WORKING: &[u8] = include_bytes!("../../assets/characters/capy_working.png");
static CAPY_WAITING: &[u8] = include_bytes!("../../assets/characters/capy_waiting.png");
static CAPY_DONE: &[u8] = include_bytes!("../../assets/characters/capy_done.png");
static CAPY_ERROR: &[u8] = include_bytes!("../../assets/characters/capy_error.png");
static CAPY_IDLE: &[u8] = include_bytes!("../../assets/characters/capy_idle.png");

fn data_uri(cell: &'static OnceLock<String>, bytes: &[u8]) -> &'static str {
    cell.get_or_init(|| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    })
}

macro_rules! cached_uri {
    ($bytes:expr) => {{
        static C: OnceLock<String> = OnceLock::new();
        data_uri(&C, $bytes)
    }};
}

// ---------------------------------------------------------------------------
// Declarative Character Pack Specification
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharacterId {
    Lulu,
    Doujie,
    MochiCat,
    Capybara,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BubbleStyle {
    /// Clean bold capsule bubble (Lulu, Doujie).
    Pill,
    /// Hand-drawn stationery note bubble with warm calligraphy voice (MochiCat).
    Stationery,
    /// Soft double-rim zen bubble (Capybara).
    ZenSoft,
}

struct CharacterSpec {
    id: CharacterId,
    /// `(x, y, width, height)` of the character sticker inside 400×300.
    rect: (f32, f32, f32, f32),
    /// `(x, y)` anchor for little state props (`!`, `z z z`, sparkles, dots).
    prop_anchor: (f32, f32),
    bubble: BubbleStyle,
    /// Suffix appended after quota provider name (e.g. `"剩余"` vs `"电量"`).
    quota_suffix: &'static str,
    multi_suffix: &'static str,
    working: &'static [&'static str],
    waiting: &'static [&'static str],
    done: &'static [&'static str],
    error: &'static [&'static str],
    idle: &'static [&'static str],
}

const SPEC_LULU: CharacterSpec = CharacterSpec {
    id: CharacterId::Lulu,
    rect: (-4.0, 52.0, 208.0, 248.6),
    prop_anchor: (168.0, 70.0),
    bubble: BubbleStyle::Pill,
    quota_suffix: "剩余",
    multi_suffix: "个一起忙！",
    working: &["在写啦…", "哒哒哒码字中", "专心干活中…", "冲呀冲呀…"],
    waiting: &["等你点头！", "快来看看呀！", "这个行不行？"],
    done: &["搞定啦～", "写完咯！夸我", "收工！好耶～", "大功告成～"],
    error: &["呜，出错了", "哎呀卡壳啦", "救救噜噜…"],
    idle: &["躺平中…", "呼呼大睡中", "摸鱼发呆中", "歇会儿再战"],
};

const SPEC_DOUJIE: CharacterSpec = CharacterSpec {
    id: CharacterId::Doujie,
    rect: (6.0, 70.0, 196.0, 228.1),
    prop_anchor: (166.0, 82.0),
    bubble: BubbleStyle::Pill,
    quota_suffix: "剩余",
    multi_suffix: "个都在跑",
    working: &["我盯着呢", "放心，在跑着", "稳稳推进中", "交给我吧"],
    waiting: &["等你确认！", "来把把关？", "等你拍板啦"],
    done: &["辛苦啦，干杯～", "漂亮，搞定了", "收工喝一杯～", "这波很稳！"],
    error: &["出了点状况", "卡住了，看看？", "别急，排查下"],
    idle: &["今天也辛苦啦", "歇口气吧～", "随时叫我哦", "保持好节奏"],
};

const SPEC_MOCHI: CharacterSpec = CharacterSpec {
    id: CharacterId::MochiCat,
    rect: (-4.0, 62.0, 212.0, 242.0),
    prop_anchor: (166.0, 72.0),
    bubble: BubbleStyle::Stationery,
    quota_suffix: "电量",
    multi_suffix: "只一起踩键盘!",
    working: &["哒哒踩键盘中", "喵～认真写呢", "小爪飞速码字", "马上就好喵…"],
    waiting: &["喵？等你点头", "拍拍你，快看!", "主人来确认喵"],
    done: &["写完啦！赏鱼干", "好耶～搞定喵", "摸摸猫头夸我", "大功告成喵～"],
    error: &["喵呜…炸毛了", "哎呀卡住啦喵", "快来救救猫猫"],
    idle: &["呼噜呼噜中…", "蜷成团子睡觉", "晒太阳发呆喵", "摸鱼打盹中…"],
};

const SPEC_CAPY: CharacterSpec = CharacterSpec {
    id: CharacterId::Capybara,
    rect: (2.0, 56.0, 200.0, 240.0),
    prop_anchor: (165.0, 76.0),
    bubble: BubbleStyle::ZenSoft,
    quota_suffix: "电量",
    multi_suffix: "个稳稳跑着",
    working: &["稳住，在跑了", "戴上眼镜盯紧", "慢慢来，不急", "稳步推进中…"],
    waiting: &["嗯？等你拍板", "来点个头吧～", "橘子等你确认"],
    done: &["搞定啦，泡个澡", "太棒啦，歇会儿", "情绪稳定收工", "今天也很顺利～"],
    error: &["别慌，豚稳得住", "橘子歪了，看看", "出了点小插曲"],
    idle: &["佛系发呆中…", "顶着橘子放空", "一切都会好的", "泡汤休息中…"],
};

fn spec_for(theme: EInkTheme) -> Option<&'static CharacterSpec> {
    match theme {
        EInkTheme::Lulu => Some(&SPEC_LULU),
        EInkTheme::Doujie => Some(&SPEC_DOUJIE),
        EInkTheme::MochiCat => Some(&SPEC_MOCHI),
        EInkTheme::Capybara => Some(&SPEC_CAPY),
        _ => None,
    }
}

fn sticker_uri(id: CharacterId, status: AgentStatus) -> &'static str {
    match (id, status) {
        (CharacterId::Lulu, AgentStatus::Working) => cached_uri!(LULU_WORKING),
        (CharacterId::Lulu, AgentStatus::Waiting) => cached_uri!(LULU_WAITING),
        (CharacterId::Lulu, AgentStatus::Done) => cached_uri!(LULU_DONE),
        (CharacterId::Lulu, AgentStatus::Error) => cached_uri!(LULU_ERROR),
        (CharacterId::Lulu, AgentStatus::Idle) => cached_uri!(LULU_IDLE),
        (CharacterId::Doujie, AgentStatus::Working) => cached_uri!(DOU_WORKING),
        (CharacterId::Doujie, AgentStatus::Waiting) => cached_uri!(DOU_WAITING),
        (CharacterId::Doujie, AgentStatus::Done) => cached_uri!(DOU_DONE),
        (CharacterId::Doujie, AgentStatus::Error) => cached_uri!(DOU_ERROR),
        (CharacterId::Doujie, AgentStatus::Idle) => cached_uri!(DOU_IDLE),
        (CharacterId::MochiCat, AgentStatus::Working) => cached_uri!(MOCHI_WORKING),
        (CharacterId::MochiCat, AgentStatus::Waiting) => cached_uri!(MOCHI_WAITING),
        (CharacterId::MochiCat, AgentStatus::Done) => cached_uri!(MOCHI_DONE),
        (CharacterId::MochiCat, AgentStatus::Error) => cached_uri!(MOCHI_ERROR),
        (CharacterId::MochiCat, AgentStatus::Idle) => cached_uri!(MOCHI_IDLE),
        (CharacterId::Capybara, AgentStatus::Working) => cached_uri!(CAPY_WORKING),
        (CharacterId::Capybara, AgentStatus::Waiting) => cached_uri!(CAPY_WAITING),
        (CharacterId::Capybara, AgentStatus::Done) => cached_uri!(CAPY_DONE),
        (CharacterId::Capybara, AgentStatus::Error) => cached_uri!(CAPY_ERROR),
        (CharacterId::Capybara, AgentStatus::Idle) => cached_uri!(CAPY_IDLE),
    }
}

pub fn render(ctx: &RenderContext) -> Option<String> {
    let spec = spec_for(ctx.theme)?;
    Some(match ctx.page {
        PageKind::Timeline => apple::journal(ctx),
        PageKind::QuotaDetail => apple::allowance(ctx),
        _ => overview(ctx, spec),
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

fn line(spec: &CharacterSpec, h: &Hero, now_ts: i64) -> String {
    if h.active.len() > 1 {
        return format!("{} {}", h.active.len(), spec.multi_suffix);
    }
    let seed = match h.task {
        Some(t) if h.status != AgentStatus::Idle => format!("{}:{}", t.id, t.title),
        _ => format!("idle-{}", now_ts / 3600),
    };
    let pool = match h.status {
        AgentStatus::Working => spec.working,
        AgentStatus::Waiting => spec.waiting,
        AgentStatus::Done => spec.done,
        AgentStatus::Error => spec.error,
        AgentStatus::Idle => spec.idle,
    };
    pick_phrase(pool, &seed).to_string()
}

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

fn overview(ctx: &RenderContext, spec: &CharacterSpec) -> String {
    let mut s = String::with_capacity(280_000);
    kit::svg_open(&mut s, WHITE);
    let h = hero(ctx);

    // Character sticker matched to the current AgentStatus + subtle emotional posture tilt
    let uri = sticker_uri(spec.id, h.status);
    let (x, y, w, hh) = spec.rect;
    let (dy, rot_deg) = match h.status {
        AgentStatus::Working => {
            if ctx.anim_frame % 2 == 0 {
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
    let (hx, hy) = spec.prop_anchor;
    props(&mut s, h.status, hx, hy, ctx.anim_frame);

    // Speech bubble (tail points down-left toward the character)
    let loud = h.status == AgentStatus::Waiting;
    let (bg, fg, sub) = if loud {
        (INK, WHITE, "#CFCFCF")
    } else {
        (WHITE, INK, GREY)
    };
    let (bx, by, bw, bh) = (196.0, 12.0, 192.0, 80.0);
    let (radius, stroke_w) = match spec.bubble {
        BubbleStyle::Pill => (28.0, 2.6),
        BubbleStyle::Stationery => (18.0, 2.2),
        BubbleStyle::ZenSoft => (24.0, 2.0),
    };
    // Tail
    let _ = write!(
        s,
        r##"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}" fill="{bg}" stroke="{INK}" stroke-width="{stroke_w}" stroke-linejoin="round"/>"##,
        bx + 18.0,
        by + bh - 6.0,
        bx - 10.0,
        by + bh + 22.0,
        bx + 44.0,
        by + bh - 2.0
    );
    kit::rect(&mut s, bx, by, bw, bh, radius, bg);
    kit::rect_stroke(&mut s, bx, by, bw, bh, radius, INK, stroke_w);
    // Decorative inner hairline for Stationery & ZenSoft bubbles
    if !loud && matches!(spec.bubble, BubbleStyle::Stationery | BubbleStyle::ZenSoft) {
        let inset = 4.5;
        kit::rect_stroke(
            &mut s,
            bx + inset,
            by + inset,
            bw - inset * 2.0,
            bh - inset * 2.0,
            (radius - inset).max(6.0),
            LIGHT,
            1.0,
        );
    }
    // hide the tail seam inside the bubble
    kit::rect(&mut s, bx + 16.0, by + bh - 8.5, 30.0, 7.0, 0.0, bg);

    let said = line(spec, &h, ctx.now_ts);
    let size = if kit::width(&said, 21.0) > bw - 28.0 {
        18.0
    } else {
        21.0
    };
    if spec.bubble == BubbleStyle::Stationery {
        kit::text(
            &mut s,
            bx + bw / 2.0,
            by + 41.0,
            kit::TextStyle::new("'LXGW WenKai', 'Noto Sans CJK SC'", size, 700, fg).middle(),
            &said,
        );
    } else {
        tc(&mut s, bx + bw / 2.0, by + 41.0, size, 700, fg, &said);
    }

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
        t(
            &mut s,
            sx,
            y,
            11.0,
            400,
            GREY,
            &format!("{} {}", name(q), spec.quota_suffix),
        );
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
            for (dx, dy, sz) in [(0.0, 8.0, 10.5), (9.0, -3.0, 13.0), (19.0, -16.0, 15.5)] {
                kit::text(
                    s,
                    x - 8.0 + dx,
                    y + dy,
                    kit::TextStyle::new("Inter", sz, 700, INK),
                    "z",
                );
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
