//! Data-driven Full-Color Character Pack template engine (`mascot.rs`) for LX04 800×480 IPS.
//!
//! Renders expressive desk-companion characters (`噜噜`, `豆姐`, `奶牛猫团子`, `佛系水豚`)
//! natively at full-bleed `500×300` (rasterized at 1.6× -> exact `800×480` edge-to-edge!):
//! - 5 state-matched full-color transparent stickers (`Working`, `Waiting`, `Done`, `Error`, `Idle`)
//! - Bespoke warm pastel stationery backdrop & restrained color accents per character
//! - Custom bubble silhouette (`Pill`, `Stationery`, `ZenSoft`) and typography
//! - In-character rotating speech lines and gentle quota wording

use std::fmt::Write as _;
use std::sync::OnceLock;

use base64::Engine as _;

use super::apple::{self, duration, hero, hhmm, name, pct, status_icon, t, tc, te, Hero};
use super::kit;
use crate::models::{AgentStatus, EInkTheme, PageKind, ProviderQuota, RenderContext};

const WHITE: &str = "#FFFFFF";

// ---------------------------------------------------------------------------
// Bundled 5-state full-color sticker packs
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

static CLAWD_WORKING: &[u8] = include_bytes!("../../assets/characters/clawd_working.png");
static CLAWD_WAITING: &[u8] = include_bytes!("../../assets/characters/clawd_waiting.png");
static CLAWD_DONE: &[u8] = include_bytes!("../../assets/characters/clawd_done.png");
static CLAWD_ERROR: &[u8] = include_bytes!("../../assets/characters/clawd_error.png");
static CLAWD_IDLE: &[u8] = include_bytes!("../../assets/characters/clawd_idle.png");

// Codex 奶白云 (480×394, same framing as Clawd)
static CODEX_WORKING: &[u8] = include_bytes!("../../assets/characters/codex_working.png");
static CODEX_WAITING: &[u8] = include_bytes!("../../assets/characters/codex_waiting.png");
static CODEX_DONE: &[u8] = include_bytes!("../../assets/characters/codex_done.png");
static CODEX_ERROR: &[u8] = include_bytes!("../../assets/characters/codex_error.png");
static CODEX_IDLE: &[u8] = include_bytes!("../../assets/characters/codex_idle.png");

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
// Declarative Character Pack Specification (Full-Bleed 500x300 = 800x480 @ 1.6x)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharacterId {
    Lulu,
    Doujie,
    MochiCat,
    Capybara,
    Clawd,
    Codex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BubbleStyle {
    Pill,
    Stationery,
    ZenSoft,
}

struct CharacterPalette {
    paper: &'static str,
    halo: &'static str,
    ink: &'static str,
    muted: &'static str,
    hairline: &'static str,
    accent: &'static str,
    waiting_bg: &'static str,
    done_color: &'static str,
    error_color: &'static str,
    bar_fill: &'static str,
    bar_track: &'static str,
}

struct CharacterSpec {
    id: CharacterId,
    /// `(x, y, width, height)` of the character sticker inside 500×300.
    rect: (f32, f32, f32, f32),
    /// `(x, y)` anchor for little state props (`!`, `z z z`, sparkles, dots).
    prop_anchor: (f32, f32),
    bubble: BubbleStyle,
    palette: CharacterPalette,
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
    rect: (10.0, 44.0, 214.0, 256.0),
    prop_anchor: (192.0, 64.0),
    bubble: BubbleStyle::Pill,
    palette: CharacterPalette {
        paper: "#FFFBF2",
        halo: "#FCECD0",
        ink: "#221A14",
        muted: "#7D6C5D",
        hairline: "#EDE0CC",
        accent: "#E36E1E",
        waiting_bg: "#D95B16",
        done_color: "#2E8458",
        error_color: "#C93B3B",
        bar_fill: "#E36E1E",
        bar_track: "#F5E7D0",
    },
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
    rect: (18.0, 56.0, 206.0, 240.0),
    prop_anchor: (192.0, 74.0),
    bubble: BubbleStyle::Pill,
    palette: CharacterPalette {
        paper: "#FCF8F6",
        halo: "#F4E6E4",
        ink: "#1C1718",
        muted: "#7A6A6C",
        hairline: "#E8D9D8",
        accent: "#C44965",
        waiting_bg: "#B83B57",
        done_color: "#2B7D5B",
        error_color: "#C43B3B",
        bar_fill: "#C44965",
        bar_track: "#F3E2E5",
    },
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
    rect: (8.0, 52.0, 218.0, 248.0),
    prop_anchor: (190.0, 68.0),
    bubble: BubbleStyle::Stationery,
    palette: CharacterPalette {
        paper: "#FBF8F0",
        halo: "#F5ECE0",
        ink: "#211C1A",
        muted: "#7D726A",
        hairline: "#E6DDD0",
        accent: "#E37B90",
        waiting_bg: "#D95D76",
        done_color: "#4B8662",
        error_color: "#C94646",
        bar_fill: "#4B8662",
        bar_track: "#E8ECE2",
    },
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
    rect: (16.0, 48.0, 208.0, 248.0),
    prop_anchor: (190.0, 72.0),
    bubble: BubbleStyle::ZenSoft,
    palette: CharacterPalette {
        paper: "#FAF6EC",
        halo: "#F3E9D6",
        ink: "#231E19",
        muted: "#7C7061",
        hairline: "#E4D9C5",
        accent: "#E37922",
        waiting_bg: "#D66B16",
        done_color: "#4B7D54",
        error_color: "#C44536",
        bar_fill: "#4B7D54",
        bar_track: "#E6ECDF",
    },
    quota_suffix: "电量",
    multi_suffix: "个稳稳跑着",
    working: &["稳住，在跑了", "戴上眼镜盯紧", "慢慢来，不急", "稳步推进中…"],
    waiting: &["嗯？等你拍板", "来点个头吧～", "橘子等你确认"],
    done: &["搞定啦，泡个澡", "太棒啦，歇会儿", "情绪稳定收工", "今天也很顺利～"],
    error: &["别慌，豚稳得住", "橘子歪了，看看", "出了点小插曲"],
    idle: &["佛系发呆中…", "顶着橘子放空", "一切都会好的", "泡汤休息中…"],
};

const SPEC_CLAWD: CharacterSpec = CharacterSpec {
    id: CharacterId::Clawd,
    rect: (10.0, 103.0, 218.0, 179.0),
    prop_anchor: (196.0, 105.0),
    bubble: BubbleStyle::Pill,
    palette: CharacterPalette {
        paper: "#FFF8F1",
        halo: "#F5DFD1",
        ink: "#2A1C17",
        muted: "#7F675D",
        hairline: "#E9D8CD",
        accent: "#BE5E40",
        waiting_bg: "#AC4B34",
        done_color: "#347955",
        error_color: "#B9433A",
        bar_fill: "#BE5E40",
        bar_track: "#F1E3D8",
    },
    quota_suffix: "剩余",
    multi_suffix: "个任务在忙",
    working: &["敲两下，想一想…", "小电脑开工啦", "正在处理…"],
    waiting: &["举手！等你确认", "这里需要你看看", "等你点头哦"],
    done: &["搞定啦！", "收工，蹦一下", "这件做完啦"],
    error: &["卡住了，看看？", "这里出了点状况", "等你来看看"],
    idle: &["在这儿陪你", "歇一小会儿", "随时叫我"],
};

const SPEC_CODEX: CharacterSpec = CharacterSpec {
    id: CharacterId::Codex,
    rect: (10.0, 103.0, 218.0, 179.0),
    prop_anchor: (196.0, 105.0),
    bubble: BubbleStyle::Pill,
    palette: CharacterPalette {
        paper: "#F8F7F4",
        halo: "#E4E7FA",
        ink: "#1B1E33",
        muted: "#6E7186",
        hairline: "#DDDFEA",
        accent: "#2A3AE0",
        waiting_bg: "#2230B8",
        done_color: "#2F7A55",
        error_color: "#C0413A",
        bar_fill: "#2A3AE0",
        bar_track: "#E6E8F4",
    },
    quota_suffix: "剩余",
    multi_suffix: "朵云在跑",
    working: &["光标闪闪，在写呢", "飘过来敲代码", "跑一下试试…"],
    waiting: &["等你回个 y", "这步要你点头", "停在这儿等你"],
    done: &["跑通啦！", "提交好啦，眨个眼", "这件搞定了"],
    error: &["报错了，来看看？", "云有点塌了…", "卡在这一步了"],
    idle: &["> 随时待命_", "飘着陪你", "敲我就来"],
};

// ---------------------------------------------------------------------------
// Buddy: which character every layout uses (independent of the layout)
// ---------------------------------------------------------------------------

static BUDDY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Sets the buddy from settings (`lulu`, `doujie`, `mochi`, `capy`, `clawd`, `codex`); unknown keys fall back to lulu.
pub fn set_buddy(key: &str) {
    let i = ALL_SPECS.iter().position(|s| char_key(s.id) == key).unwrap_or(0);
    BUDDY.store(i as u8, std::sync::atomic::Ordering::Relaxed);
}

fn buddy_spec() -> &'static CharacterSpec {
    ALL_SPECS[(BUDDY.load(std::sync::atomic::Ordering::Relaxed) as usize).min(ALL_SPECS.len() - 1)]
}

pub fn buddy_key() -> &'static str {
    char_key(buddy_spec().id)
}

pub fn buddy_name() -> &'static str {
    char_name(buddy_spec().id)
}

/// Sticker of the buddy in a state, as a data URI for SVG layouts.
pub fn buddy_sticker(status: AgentStatus) -> &'static str {
    sticker_uri(buddy_spec().id, status)
}

/// The buddy's own accent colour and its deeper "needs you" shade.
pub fn buddy_accent() -> (&'static str, &'static str) {
    let p = &buddy_spec().palette;
    (p.accent, p.waiting_bg)
}

fn spec_for(theme: EInkTheme) -> Option<&'static CharacterSpec> {
    match theme {
        EInkTheme::Lulu => Some(buddy_spec()),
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
        (CharacterId::Clawd, AgentStatus::Working) => cached_uri!(CLAWD_WORKING),
        (CharacterId::Clawd, AgentStatus::Waiting) => cached_uri!(CLAWD_WAITING),
        (CharacterId::Clawd, AgentStatus::Done) => cached_uri!(CLAWD_DONE),
        (CharacterId::Clawd, AgentStatus::Error) => cached_uri!(CLAWD_ERROR),
        (CharacterId::Clawd, AgentStatus::Idle) => cached_uri!(CLAWD_IDLE),
        (CharacterId::Codex, AgentStatus::Working) => cached_uri!(CODEX_WORKING),
        (CharacterId::Codex, AgentStatus::Waiting) => cached_uri!(CODEX_WAITING),
        (CharacterId::Codex, AgentStatus::Done) => cached_uri!(CODEX_DONE),
        (CharacterId::Codex, AgentStatus::Error) => cached_uri!(CODEX_ERROR),
        (CharacterId::Codex, AgentStatus::Idle) => cached_uri!(CODEX_IDLE),
    }
}

// ---------------------------------------------------------------------------
// Layered scene support (LX04 animates the character on-device)
// ---------------------------------------------------------------------------

thread_local! {
    static LAYERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with character stickers left out of the overview, so the device can draw them.
pub fn with_layered_character<T>(f: impl FnOnce() -> T) -> T {
    LAYERED.with(|l| l.set(true));
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LAYERED.with(|l| l.set(false));
        }
    }
    let _reset = Reset;
    f()
}

const ALL_SPECS: [&CharacterSpec; 6] = [
    &SPEC_LULU, &SPEC_DOUJIE, &SPEC_MOCHI, &SPEC_CAPY, &SPEC_CLAWD, &SPEC_CODEX,
];

fn char_key(id: CharacterId) -> &'static str {
    match id {
        CharacterId::Lulu => "lulu",
        CharacterId::Doujie => "doujie",
        CharacterId::MochiCat => "mochi",
        CharacterId::Capybara => "capy",
        CharacterId::Clawd => "clawd",
        CharacterId::Codex => "codex",
    }
}

fn char_name(id: CharacterId) -> &'static str {
    match id {
        CharacterId::Lulu => "噜噜",
        CharacterId::Doujie => "豆姐",
        CharacterId::MochiCat => "团子",
        CharacterId::Capybara => "水豚",
        CharacterId::Clawd => "Clawd",
        CharacterId::Codex => "Codex",
    }
}

pub fn status_key(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Working => "working",
        AgentStatus::Waiting => "waiting",
        AgentStatus::Done => "done",
        AgentStatus::Error => "error",
        AgentStatus::Idle => "idle",
    }
}

const STATES: [AgentStatus; 5] = [
    AgentStatus::Working,
    AgentStatus::Waiting,
    AgentStatus::Done,
    AgentStatus::Error,
    AgentStatus::Idle,
];

/// Bundled sticker file name for a character state (matches `assets/characters/`).
fn sprite_file(id: CharacterId, status: AgentStatus) -> &'static str {
    match (id, status) {
        (CharacterId::Lulu, AgentStatus::Working) => "lulu_working.png",
        (CharacterId::Lulu, AgentStatus::Waiting) => "lulu.png",
        (CharacterId::Lulu, AgentStatus::Done) => "lulu_done.png",
        (CharacterId::Lulu, AgentStatus::Error) => "lulu_error.png",
        (CharacterId::Lulu, AgentStatus::Idle) => "lulu_idle.png",
        (CharacterId::Doujie, AgentStatus::Working) => "doujie_working.png",
        (CharacterId::Doujie, AgentStatus::Waiting) => "doujie_waiting.png",
        (CharacterId::Doujie, AgentStatus::Done) => "doujie_done.png",
        (CharacterId::Doujie, AgentStatus::Error) => "doujie_error.png",
        (CharacterId::Doujie, AgentStatus::Idle) => "doujie.png",
        (CharacterId::MochiCat, AgentStatus::Working) => "mochi_working.png",
        (CharacterId::MochiCat, AgentStatus::Waiting) => "mochi_waiting.png",
        (CharacterId::MochiCat, AgentStatus::Done) => "mochi_done.png",
        (CharacterId::MochiCat, AgentStatus::Error) => "mochi_error.png",
        (CharacterId::MochiCat, AgentStatus::Idle) => "mochi_idle.png",
        (CharacterId::Capybara, AgentStatus::Working) => "capy_working.png",
        (CharacterId::Capybara, AgentStatus::Waiting) => "capy_waiting.png",
        (CharacterId::Capybara, AgentStatus::Done) => "capy_done.png",
        (CharacterId::Capybara, AgentStatus::Error) => "capy_error.png",
        (CharacterId::Capybara, AgentStatus::Idle) => "capy_idle.png",
        (CharacterId::Clawd, AgentStatus::Working) => "clawd_working.png",
        (CharacterId::Clawd, AgentStatus::Waiting) => "clawd_waiting.png",
        (CharacterId::Clawd, AgentStatus::Done) => "clawd_done.png",
        (CharacterId::Clawd, AgentStatus::Error) => "clawd_error.png",
        (CharacterId::Clawd, AgentStatus::Idle) => "clawd_idle.png",
        (CharacterId::Codex, AgentStatus::Working) => "codex_working.png",
        (CharacterId::Codex, AgentStatus::Waiting) => "codex_waiting.png",
        (CharacterId::Codex, AgentStatus::Done) => "codex_done.png",
        (CharacterId::Codex, AgentStatus::Error) => "codex_error.png",
        (CharacterId::Codex, AgentStatus::Idle) => "codex_idle.png",
    }
}

fn sprite_bytes(id: CharacterId, status: AgentStatus) -> &'static [u8] {
    match (id, status) {
        (CharacterId::Lulu, AgentStatus::Working) => LULU_WORKING,
        (CharacterId::Lulu, AgentStatus::Waiting) => LULU_WAITING,
        (CharacterId::Lulu, AgentStatus::Done) => LULU_DONE,
        (CharacterId::Lulu, AgentStatus::Error) => LULU_ERROR,
        (CharacterId::Lulu, AgentStatus::Idle) => LULU_IDLE,
        (CharacterId::Doujie, AgentStatus::Working) => DOU_WORKING,
        (CharacterId::Doujie, AgentStatus::Waiting) => DOU_WAITING,
        (CharacterId::Doujie, AgentStatus::Done) => DOU_DONE,
        (CharacterId::Doujie, AgentStatus::Error) => DOU_ERROR,
        (CharacterId::Doujie, AgentStatus::Idle) => DOU_IDLE,
        (CharacterId::MochiCat, AgentStatus::Working) => MOCHI_WORKING,
        (CharacterId::MochiCat, AgentStatus::Waiting) => MOCHI_WAITING,
        (CharacterId::MochiCat, AgentStatus::Done) => MOCHI_DONE,
        (CharacterId::MochiCat, AgentStatus::Error) => MOCHI_ERROR,
        (CharacterId::MochiCat, AgentStatus::Idle) => MOCHI_IDLE,
        (CharacterId::Capybara, AgentStatus::Working) => CAPY_WORKING,
        (CharacterId::Capybara, AgentStatus::Waiting) => CAPY_WAITING,
        (CharacterId::Capybara, AgentStatus::Done) => CAPY_DONE,
        (CharacterId::Capybara, AgentStatus::Error) => CAPY_ERROR,
        (CharacterId::Capybara, AgentStatus::Idle) => CAPY_IDLE,
        (CharacterId::Clawd, AgentStatus::Working) => CLAWD_WORKING,
        (CharacterId::Clawd, AgentStatus::Waiting) => CLAWD_WAITING,
        (CharacterId::Clawd, AgentStatus::Done) => CLAWD_DONE,
        (CharacterId::Clawd, AgentStatus::Error) => CLAWD_ERROR,
        (CharacterId::Clawd, AgentStatus::Idle) => CLAWD_IDLE,
        (CharacterId::Codex, AgentStatus::Working) => CODEX_WORKING,
        (CharacterId::Codex, AgentStatus::Waiting) => CODEX_WAITING,
        (CharacterId::Codex, AgentStatus::Done) => CODEX_DONE,
        (CharacterId::Codex, AgentStatus::Error) => CODEX_ERROR,
        (CharacterId::Codex, AgentStatus::Idle) => CODEX_IDLE,
    }
}

static RIG_JSON: &str = include_str!("../../assets/characters/rig.json");

macro_rules! blink_assets {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../assets/characters/blink/", $name)) as &[u8])),*]
    };
}

static BLINK_PATCHES: &[(&str, &[u8])] = blink_assets!(
    "lulu_0.png", "lulu_1.png", "lulu_working_0.png", "lulu_working_1.png",
    "doujie_0.png", "doujie_1.png", "doujie_waiting_0.png", "doujie_waiting_1.png",
    "doujie_working_0.png", "doujie_working_1.png", "capy_waiting_0.png",
    "clawd_idle_0.png", "clawd_idle_1.png", "clawd_working_0.png", "clawd_working_1.png",
    "clawd_waiting_0.png", "clawd_waiting_1.png",
    "codex_idle_0.png", "codex_waiting_0.png", "codex_waiting_1.png",
);

/// Character asset bytes served to the LX04 (`lulu_working.png`, `blink/lulu_0.png`, …).
pub fn asset_bytes(name: &str) -> Option<&'static [u8]> {
    if let Some(patch) = name.strip_prefix("blink/") {
        return BLINK_PATCHES.iter().find(|(n, _)| *n == patch).map(|(_, b)| *b);
    }
    for spec in ALL_SPECS {
        for st in STATES {
            if sprite_file(spec.id, st) == name {
                return Some(sprite_bytes(spec.id, st));
            }
        }
    }
    None
}

/// Fingerprint of all bundled character art; the device keys its disk cache on it.
pub fn asset_rev() -> &'static str {
    static REV: OnceLock<String> = OnceLock::new();
    REV.get_or_init(|| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        RIG_JSON.hash(&mut h);
        for (n, b) in BLINK_PATCHES {
            n.hash(&mut h);
            b.hash(&mut h);
        }
        for spec in ALL_SPECS {
            for st in STATES {
                sprite_bytes(spec.id, st).hash(&mut h);
            }
        }
        format!("{:012x}", h.finish() & 0xFFFF_FFFF_FFFF)
    })
}

fn blink_for(sprite: &str, rig: &serde_json::Value) -> serde_json::Value {
    let key = sprite.trim_end_matches(".png");
    rig["blink"][key].clone()
}

/// Everything the device needs to draw and animate every character, keyed by id.
pub fn character_catalog() -> serde_json::Value {
    let rig: serde_json::Value = serde_json::from_str(RIG_JSON).unwrap_or_default();
    let mut out = serde_json::Map::new();
    for spec in ALL_SPECS {
        let mut sprites = serde_json::Map::new();
        let mut lines = serde_json::Map::new();
        let mut blinks = serde_json::Map::new();
        for st in STATES {
            let file = sprite_file(spec.id, st);
            sprites.insert(status_key(st).into(), file.into());
            let b = blink_for(file, &rig);
            if b.is_array() {
                blinks.insert(file.into(), b);
            }
            let pool = match st {
                AgentStatus::Working => spec.working,
                AgentStatus::Waiting => spec.waiting,
                AgentStatus::Done => spec.done,
                AgentStatus::Error => spec.error,
                AgentStatus::Idle => spec.idle,
            };
            lines.insert(status_key(st).into(), serde_json::json!(pool));
        }
        let (rx, ry, rw, rh) = spec.rect;
        out.insert(
            char_key(spec.id).into(),
            serde_json::json!({
                "name": char_name(spec.id),
                "sprites": sprites,
                "blink": blinks,
                "lines": lines,
                // Overview placement in 800×480 device pixels (500×300 SVG × 1.6).
                "rect": [rx * 1.6, ry * 1.6, rw * 1.6, rh * 1.6],
                "palette": palette_value(&spec.palette),
            }),
        );
    }
    serde_json::Value::Object(out)
}

fn palette_value(p: &CharacterPalette) -> serde_json::Value {
    serde_json::json!({
        "bg": p.paper,
        "surface": "#FFFFFF",
        "halo": p.halo,
        "ink": p.ink,
        "muted": p.muted,
        "line": p.hairline,
        "accent": p.accent,
        "ok": p.done_color,
        "alert": p.waiting_bg,
        "error": p.error_color,
        "track": p.bar_track,
    })
}

/// Character key for a character theme (`lulu`, `doujie`, …).
pub fn theme_character(theme: EInkTheme) -> Option<&'static str> {
    spec_for(theme).map(|s| char_key(s.id))
}

pub fn theme_palette_value(theme: EInkTheme) -> Option<serde_json::Value> {
    spec_for(theme).map(|s| palette_value(&s.palette))
}

/// The character currently shown on the overview of a character theme, for the device to animate.
pub fn hero_character(ctx: &RenderContext) -> Option<serde_json::Value> {
    let spec = spec_for(ctx.theme)?;
    let h = hero(ctx);
    Some(serde_json::json!({
        "id": char_key(spec.id),
        "state": status_key(h.status),
        "sprite": sprite_file(spec.id, h.status),
        "line": line(spec, &h, ctx.now_ts),
    }))
}

pub fn render(ctx: &RenderContext) -> Option<String> {
    let spec = spec_for(ctx.theme)?;
    Some(match ctx.page {
        PageKind::Timeline => apple::journal(ctx),
        PageKind::QuotaDetail => apple::allowance(ctx),
        _ => overview(ctx, spec),
    })
}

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
                AgentStatus::Waiting => "等你确认",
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
    let pal = &spec.palette;
    let mut s = String::with_capacity(320_000);
    // Native full-bleed 500x300 (rasterized at 1.6x -> exact 800x480!)
    let _ = write!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="500" height="300" viewBox="0 0 500 300"><rect x="0" y="0" width="500" height="300" fill="{}"/>"##,
        pal.paper
    );
    let h = hero(ctx);

    // Soft warm circular aura behind the character sticker
    let (x, y, w, hh) = spec.rect;
    kit::circle(&mut s, x + w * 0.50, y + hh * 0.56, 98.0, pal.halo);

    // Subtle gentle breathing bounce on LCD when Working
    let dy = if h.status == AgentStatus::Working {
        [0.0, -1.5, -2.5, -1.5, 0.0, 0.5][ctx.anim_frame % 6]
    } else {
        0.0
    };
    // In layered mode the LX04 draws (and animates) the character itself on top of this page.
    if !LAYERED.with(|l| l.get()) {
        let uri = sticker_uri(spec.id, h.status);
        let _ = write!(
            s,
            r##"<image x="{x}" y="{:.1}" width="{w}" height="{hh:.1}" preserveAspectRatio="xMidYMid meet" href="{uri}" xlink:href="{uri}"/>"##,
            y + dy
        );
    }

    // Little state props around the head
    let (hx, hy) = spec.prop_anchor;
    props(&mut s, h.status, hx, hy, ctx.anim_frame, pal);

    // Speech bubble (tail points down-left toward the character)
    let loud = h.status == AgentStatus::Waiting;
    let (bg, fg, sub, border) = if loud {
        (pal.waiting_bg, WHITE, "#FFE8E0", pal.waiting_bg)
    } else {
        (WHITE, pal.ink, pal.muted, pal.ink)
    };
    let (bx, by, bw, bh) = (232.0, 14.0, 250.0, 84.0);
    let (radius, stroke_w) = match spec.bubble {
        BubbleStyle::Pill => (28.0, 2.5),
        BubbleStyle::Stationery => (18.0, 2.1),
        BubbleStyle::ZenSoft => (24.0, 2.0),
    };
    // Tail
    let _ = write!(
        s,
        r##"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}" fill="{bg}" stroke="{border}" stroke-width="{stroke_w}" stroke-linejoin="round"/>"##,
        bx + 20.0,
        by + bh - 6.0,
        bx - 12.0,
        by + bh + 22.0,
        bx + 48.0,
        by + bh - 2.0
    );
    kit::rect(&mut s, bx, by, bw, bh, radius, bg);
    kit::rect_stroke(&mut s, bx, by, bw, bh, radius, border, stroke_w);
    if !loud && matches!(spec.bubble, BubbleStyle::Stationery | BubbleStyle::ZenSoft) {
        let inset = 4.5;
        kit::rect_stroke(
            &mut s,
            bx + inset,
            by + inset,
            bw - inset * 2.0,
            bh - inset * 2.0,
            (radius - inset).max(6.0),
            pal.hairline,
            1.0,
        );
    }
    // hide the tail seam inside the bubble
    kit::rect(&mut s, bx + 18.0, by + bh - 8.5, 32.0, 7.0, 0.0, bg);

    let said = line(spec, &h, ctx.now_ts);
    let size = if kit::width(&said, 22.0) > bw - 30.0 {
        19.0
    } else {
        22.0
    };
    if spec.bubble == BubbleStyle::Stationery {
        kit::text(
            &mut s,
            bx + bw / 2.0,
            by + 42.0,
            kit::TextStyle::new("'LXGW WenKai', 'Noto Sans CJK SC'", size, 700, fg).middle(),
            &said,
        );
    } else {
        tc(&mut s, bx + bw / 2.0, by + 42.0, size, 700, fg, &said);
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
        by + 65.0,
        11.5,
        400,
        sub,
        &kit::fit(&bubble_sub, 11.5, bw - 32.0),
    );

    // Status line (wide 234px column)
    let sx = 248.0;
    let right_edge = 482.0;
    let status_col = match h.status {
        AgentStatus::Done => pal.done_color,
        AgentStatus::Waiting => pal.waiting_bg,
        AgentStatus::Error => pal.error_color,
        AgentStatus::Working => pal.accent,
        AgentStatus::Idle => pal.muted,
    };
    status_icon(&mut s, sx + 7.5, 134.0, 7.5, h.status, ctx.anim_frame, status_col, WHITE);
    t(
        &mut s,
        sx + 21.0,
        139.0,
        13.5,
        700,
        pal.ink,
        &kit::fit(&status_text(&h), 13.5, right_edge - sx - 36.0),
    );
    if h.fresh {
        kit::circle(&mut s, right_edge - 4.0, 134.0, 4.2, pal.done_color);
    }
    let when = match h.task {
        Some(t) if h.status == AgentStatus::Done => {
            format!("{} · 用时 {}", hhmm(apple::event_ts(t)), duration(t, ctx.now_ts))
        }
        Some(t) if h.status != AgentStatus::Idle => format!("已 {}", duration(t, ctx.now_ts)),
        _ => hhmm(ctx.now_ts),
    };
    t(&mut s, sx, 159.0, 11.0, 400, pal.muted, &when);
    te(&mut s, right_edge, 159.0, 11.0, 500, pal.muted, &hhmm(ctx.now_ts));
    kit::rect(&mut s, sx, 171.0, right_edge - sx, 1.0, 0.0, pal.hairline);

    // Quotas: warm tactile colored bars
    let qs: Vec<&ProviderQuota> = ctx.active_quotas.iter().take(3).collect();
    if qs.is_empty() {
        t(&mut s, sx, 198.0, 11.5, 400, pal.muted, "暂未检测到 AI 额度");
    }
    let step = if qs.len() >= 3 { 37.0 } else { 44.0 };
    for (i, q) in qs.iter().enumerate() {
        let y = 194.0 + i as f32 * step;
        let p = pct(q);
        t(
            &mut s,
            sx,
            y,
            11.5,
            500,
            pal.muted,
            &format!("{} {}", name(q), spec.quota_suffix),
        );
        te(&mut s, right_edge, y, 13.5, 700, pal.ink, &format!("{p}%"));
        let bar_w = right_edge - sx;
        kit::rect(&mut s, sx, y + 7.5, bar_w, 9.5, 4.75, pal.bar_track);
        kit::rect_stroke(&mut s, sx, y + 7.5, bar_w, 9.5, 4.75, pal.hairline, 1.0);
        let bar_col = if p <= 20 {
            pal.error_color
        } else if i == 0 {
            pal.bar_fill
        } else if i == 1 {
            pal.done_color
        } else {
            pal.accent
        };
        let fill = (bar_w - 3.0) * p.min(100) as f32 / 100.0;
        if fill > 0.5 {
            kit::rect(&mut s, sx + 1.5, y + 9.0, fill.max(6.0), 6.5, 3.25, bar_col);
        }
    }
    s.push_str("</svg>");
    s
}

fn sparkle(s: &mut String, cx: f32, cy: f32, r: f32, color: &str) {
    let k = r * 0.28;
    let _ = write!(
        s,
        r##"<path d="M{cx:.1} {:.1} L{:.1} {:.1} L{:.1} {cy:.1} L{:.1} {:.1} L{cx:.1} {:.1} L{:.1} {:.1} L{:.1} {cy:.1} L{:.1} {:.1} Z" fill="{color}"/>"##,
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

fn props(s: &mut String, status: AgentStatus, x: f32, y: f32, frame: usize, pal: &CharacterPalette) {
    match status {
        AgentStatus::Done => {
            sparkle(s, x, y, 9.5, pal.accent);
            sparkle(s, x + 15.0, y + 21.0, 5.5, pal.done_color);
            sparkle(s, 22.0, y + 12.0, 6.5, pal.accent);
        }
        AgentStatus::Waiting => {
            kit::circle(s, x + 2.0, y + 2.0, 12.5, pal.waiting_bg);
            kit::rect(s, x + 0.2, y - 5.5, 3.6, 9.0, 1.8, WHITE);
            kit::circle(s, x + 2.0, y + 8.0, 2.0, WHITE);
        }
        AgentStatus::Error => {
            let _ = write!(
                s,
                r##"<path d="M{x:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {x:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {x:.1} {:.1} Z" fill="#DDF0FF" stroke="#3B82C4" stroke-width="2.0" stroke-linejoin="round"/>"##,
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
                    kit::TextStyle::new("Inter", sz, 700, pal.muted),
                    "z",
                );
            }
        }
        AgentStatus::Working => {
            for i in 0..3 {
                let lit = i == frame % 3;
                kit::circle(
                    s,
                    x - 6.0 + i as f32 * 9.5,
                    y + 4.0,
                    3.4,
                    if lit { pal.accent } else { pal.hairline },
                );
            }
        }
    }
}
