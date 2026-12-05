use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::lx04_server::{default_mac_host_name, DiscoveredLanLx04, DEFAULT_LX04_SYNC_PORT};

pub const DEFAULT_EVENT_PORT: u16 = 47890;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    /// Smart Auto (recommended): prefers USB ADB tunnel at office, seamlessly falls back to Wi-Fi LAN at home.
    #[default]
    #[serde(alias = "auto_direct")]
    Auto,
    /// Office USB ADB Reverse mode (zero Wi-Fi required, bypasses corporate 802.1X).
    #[serde(alias = "usb_direct", alias = "ble_direct")]
    UsbAdb,
    /// Home Wi-Fi LAN mode (zero-config UDP discovery + optional manual IP).
    #[serde(alias = "active", alias = "passive")]
    WifiLan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayColorMode {
    /// Full 24-bit color native for LX04 4.0" 800x480 IPS display.
    #[default]
    VividColor,
    /// Gentle warm paper tint for reduced blue light during long desk sessions.
    WarmPaper,
    /// Classic high-contrast monochrome ink aesthetic.
    EInkMono,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EInkTheme {
    /// Classic Swiss editorial layout with restrained Swiss vermilion & alpine green accents (default).
    #[default]
    #[serde(
        alias = "ink_landscape",
        alias = "aurora_studio",
        alias = "apple_standby",
        alias = "warm_atelier",
        alias = "cyber_hud"
    )]
    EditorialSwiss,
    BraunHardware,
    PaperZen,
    /// Tech boards (see `renderer::tech`): dark console and clean light skins, each as
    /// swimlanes or a KPI roster for several agents running in parallel.
    #[serde(alias = "bridge_lanes")]
    ConsoleLanes,
    #[serde(alias = "bridge_roster")]
    ConsoleRoster,
    CleanLanes,
    CleanRoster,
    /// 纸墨·三栏看板: parallel jobs in 需要你 / 进行中 / 已完成 columns.
    InkKanban,
    /// 纸墨·泳道卷轴: one swimlane per job over the last hours, so overlap is visible.
    InkLanes,
    /// 纸墨·印章名册: big counters on top, a dense list of seals, quotas on one line.
    InkRoster,
    /// 纸墨·方格茶席: six large tiles, readable from across the desk.
    InkTiles,
    /// iPhone lock-screen layout: big time, quota rings, one notification card.
    LockScreen,
    /// Live-Activity layout: one big verb, 4-step progress, quotas as batteries.
    LiveActivity,
    /// Lock-screen skeleton with magazine typography: Didone time, thin rings, caption.
    EditorialLock,
    /// Handwritten note from the agent: one plain sentence with greeting and signature.
    Note,
    /// 焦点卡: the speaker draws it natively — one big card for whatever matters most right now
    /// (waiting / failed / low quota / just done / running / idle), the buddy living on the card,
    /// other jobs on the side and quota rings below. Scene changes are animations, not layouts.
    FocusCard,
    /// 伙伴舞台: the chosen buddy (`Settings::buddy`) as a full-color sticker + speech bubble +
    /// quota bars. Kept under the old `lulu` key; the three variants below are legacy keys that
    /// migrate to this theme plus a buddy on load.
    Lulu,
    /// 豆姐 keeps you company: full-color character sticker + speech bubble + quota bars.
    Doujie,
    /// 奶牛猫团子: Japanese hand-drawn tuxedo kitten with blush cheeks & cloud speech bubble.
    MochiCat,
    /// 佛系水豚: 3D matte clay caramel capybara with orange tangerine + gentle healing wording.
    Capybara,
    /// 像素电子宠物机: retro Tamagotchi olive-LCD handheld pet with pixel red hearts & energy bars.
    Tamagotchi,
    /// Müller-Brockmann concert-poster rhythm: quotas as concentric arcs.
    Rhythm,
    /// Crouwel-style constructed numerals on a visible module grid.
    Grid,
    /// Luxury-poster collection: centred Didone figure, tracked wordmarks.
    Maison,
    /// Black campaign block with the agent as a bold tracked wordmark.
    Noir,
    /// Fashion-magazine cover with Didone masthead and quota cover lines.
    Cover,
    /// Product-page minimalism: two-tone headline, ultra-thin giant numerals.
    Studio,
    /// Museum wall label: the running task is "the work", finished work gets the red dot.
    GalleryLabel,
    /// Poetry page: a classical line for the current solar term, status as a footnote.
    PoetryPage,
    /// Almanac / tear-off calendar with status-aware 宜 / 忌.
    Almanac,
    /// Instrument-panel / mixer-console look: giant mono numerals, channel strips, dial.
    LabPanel,
    /// 1-bit pixel aesthetic: dot-matrix digits, pixel sprite, dithered tracks.
    DotMatrix,
    /// Newspaper front page: serif masthead, headline column, "quota market" sidebar.
    Broadsheet,
    /// htop / systemd terminal: `[  OK  ]` tags, process table and `[||| ]` quota meters.
    Terminal,
    /// Convenience-store receipt: tasks as line items, quotas as balance, red rubber stamp.
    Receipt,
    /// Airport split-flap departures board.
    FlapBoard,
    /// Subway line map: 出发 → 写代码 → 等你确认 → 完成; quotas as colored transfer lines.
    Metro,
    /// Weather forecast: status as the sky, quotas as forecast cards.
    Weather,
    /// Readable from two metres away: one giant word + one number.
    Glance,
    /// 2×2 control-room grid for several agents running in parallel.
    MultiSession,
    /// End-of-day summary with a 24-hour activity heatmap.
    DailyRecap,
    /// 田字格作业本 with green grids and teacher's red marks & comments.
    Workbook,
    /// 春联: real crimson-red rice paper couplets, gold ink and an (upside-down when done) 福.
    Couplet,
}

impl EInkTheme {
    /// Gallery / tray / touch-swipe order. The first `FEATURED_COUNT` are the curated set.
    pub const ALL: [EInkTheme; 40] = [
        EInkTheme::FocusCard,
        EInkTheme::Lulu,
        EInkTheme::EditorialSwiss,
        EInkTheme::BraunHardware,
        EInkTheme::PaperZen,
        EInkTheme::ConsoleLanes,
        EInkTheme::ConsoleRoster,
        EInkTheme::CleanLanes,
        EInkTheme::CleanRoster,
        EInkTheme::Tamagotchi,
        EInkTheme::LockScreen,
        EInkTheme::EditorialLock,
        EInkTheme::Note,
        EInkTheme::LiveActivity,
        EInkTheme::InkKanban,
        EInkTheme::InkLanes,
        EInkTheme::InkRoster,
        EInkTheme::InkTiles,
        EInkTheme::Couplet,
        EInkTheme::Workbook,
        EInkTheme::Metro,
        EInkTheme::Weather,
        EInkTheme::Receipt,
        EInkTheme::Terminal,
        EInkTheme::FlapBoard,
        EInkTheme::Glance,
        EInkTheme::MultiSession,
        EInkTheme::DailyRecap,
        EInkTheme::GalleryLabel,
        EInkTheme::Maison,
        EInkTheme::Noir,
        EInkTheme::Cover,
        EInkTheme::Studio,
        EInkTheme::Rhythm,
        EInkTheme::Grid,
        EInkTheme::PoetryPage,
        EInkTheme::Almanac,
        EInkTheme::LabPanel,
        EInkTheme::DotMatrix,
        EInkTheme::Broadsheet,
    ];
    pub const FEATURED_COUNT: usize = 14;

    pub fn featured() -> &'static [EInkTheme] {
        &Self::ALL[..Self::FEATURED_COUNT]
    }

    /// True when the theme natively outputs a full-bleed `500x300` (5:3 -> exact 800x480 at 1.6x) SVG!
    pub fn is_native_500x300(self) -> bool {
        matches!(
            self,
            EInkTheme::Lulu
                | EInkTheme::Doujie
                | EInkTheme::MochiCat
                | EInkTheme::Capybara
                | EInkTheme::EditorialSwiss
                | EInkTheme::BraunHardware
                | EInkTheme::PaperZen
        )
    }

    /// Background color used to seamlessly match every theme onto the 800x480 IPS canvas.
    pub fn backdrop_rgb(self) -> (u8, u8, u8) {
        match self {
            EInkTheme::FocusCard => (0xF2, 0xF4, 0xF8),
            EInkTheme::Lulu => (0xFF, 0xFB, 0xF2),
            EInkTheme::Doujie => (0xFC, 0xF8, 0xF6),
            EInkTheme::MochiCat => (0xFB, 0xF8, 0xF0),
            EInkTheme::Capybara => (0xFA, 0xF6, 0xEC),
            EInkTheme::EditorialSwiss => (0xF9, 0xF8, 0xF4),
            EInkTheme::BraunHardware => (0xF3, 0xF1, 0xEB),
            EInkTheme::PaperZen
            | EInkTheme::InkKanban
            | EInkTheme::InkLanes
            | EInkTheme::InkRoster
            | EInkTheme::InkTiles => (0xFA, 0xF6, 0xEE),
            EInkTheme::Tamagotchi => (0xF4, 0xEF, 0xE4),
            EInkTheme::ConsoleLanes | EInkTheme::ConsoleRoster => (0x0B, 0x0F, 0x14),
            EInkTheme::CleanLanes | EInkTheme::CleanRoster => (0xF5, 0xF6, 0xF8),
            EInkTheme::LockScreen
            | EInkTheme::EditorialLock
            | EInkTheme::LiveActivity
            | EInkTheme::Note => (0xFA, 0xF9, 0xF6),
            EInkTheme::Couplet => (0xFB, 0xF6, 0xEC),
            EInkTheme::Workbook => (0xFA, 0xF8, 0xF1),
            EInkTheme::GalleryLabel => (0xFA, 0xF9, 0xF5),
            EInkTheme::PoetryPage | EInkTheme::Almanac => (0xFA, 0xF6, 0xEC),
            EInkTheme::Receipt => (0xFC, 0xFB, 0xF7),
            EInkTheme::Noir => (0x11, 0x11, 0x11),
            EInkTheme::FlapBoard => (0x16, 0x18, 0x1D),
            EInkTheme::Terminal => (0x14, 0x17, 0x1C),
            _ => (0xFF, 0xFF, 0xFF),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            EInkTheme::LockScreen => "锁屏",
            EInkTheme::LiveActivity => "实时活动",
            EInkTheme::EditorialLock => "杂志锁屏",
            EInkTheme::Note => "便签",
            EInkTheme::FocusCard => "焦点卡",
            EInkTheme::Lulu => "伙伴舞台",
            EInkTheme::Doujie => "豆姐",
            EInkTheme::MochiCat => "奶牛猫团子",
            EInkTheme::Capybara => "佛系水豚",
            EInkTheme::Tamagotchi => "像素宠物机",
            EInkTheme::EditorialSwiss => "瑞士极简杂志",
            EInkTheme::BraunHardware => "博朗工业仪表",
            EInkTheme::PaperZen => "和风纸墨治愈",
            EInkTheme::ConsoleLanes => "控制台·泳道",
            EInkTheme::ConsoleRoster => "控制台·名册",
            EInkTheme::CleanLanes => "极简·泳道",
            EInkTheme::CleanRoster => "极简·名册",
            EInkTheme::InkKanban => "纸墨·三栏看板",
            EInkTheme::InkLanes => "纸墨·泳道卷轴",
            EInkTheme::InkRoster => "纸墨·印章名册",
            EInkTheme::InkTiles => "纸墨·方格茶席",
            EInkTheme::Rhythm => "节奏",
            EInkTheme::Grid => "构成",
            EInkTheme::Maison => "MAISON 香氛海报",
            EInkTheme::Noir => "NOIR 黑幕",
            EInkTheme::Cover => "COVER 杂志封面",
            EInkTheme::Studio => "STUDIO 极简科技",
            EInkTheme::GalleryLabel => "展签",
            EInkTheme::PoetryPage => "诗页",
            EInkTheme::Almanac => "月令",
            EInkTheme::LabPanel => "极客调音台",
            EInkTheme::DotMatrix => "像素点阵",
            EInkTheme::Broadsheet => "晨报头版",
            EInkTheme::Terminal => "终端",
            EInkTheme::Receipt => "购物小票",
            EInkTheme::FlapBoard => "翻牌屏",
            EInkTheme::Metro => "地铁线路",
            EInkTheme::Weather => "天气预报",
            EInkTheme::Glance => "远看",
            EInkTheme::MultiSession => "多会话",
            EInkTheme::DailyRecap => "日终总结",
            EInkTheme::Workbook => "作业本",
            EInkTheme::Couplet => "春联",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            EInkTheme::LockScreen => "lock_screen",
            EInkTheme::LiveActivity => "live_activity",
            EInkTheme::EditorialLock => "editorial_lock",
            EInkTheme::Note => "note",
            EInkTheme::FocusCard => "focus_card",
            EInkTheme::Lulu => "lulu",
            EInkTheme::Doujie => "doujie",
            EInkTheme::MochiCat => "mochi_cat",
            EInkTheme::Capybara => "capybara",
            EInkTheme::Tamagotchi => "tamagotchi",
            EInkTheme::EditorialSwiss => "editorial_swiss",
            EInkTheme::BraunHardware => "braun_hardware",
            EInkTheme::PaperZen => "paper_zen",
            EInkTheme::ConsoleLanes => "console_lanes",
            EInkTheme::ConsoleRoster => "console_roster",
            EInkTheme::CleanLanes => "clean_lanes",
            EInkTheme::CleanRoster => "clean_roster",
            EInkTheme::InkKanban => "ink_kanban",
            EInkTheme::InkLanes => "ink_lanes",
            EInkTheme::InkRoster => "ink_roster",
            EInkTheme::InkTiles => "ink_tiles",
            EInkTheme::Rhythm => "rhythm",
            EInkTheme::Grid => "grid",
            EInkTheme::Maison => "maison",
            EInkTheme::Noir => "noir",
            EInkTheme::Cover => "cover",
            EInkTheme::Studio => "studio",
            EInkTheme::GalleryLabel => "gallery_label",
            EInkTheme::PoetryPage => "poetry_page",
            EInkTheme::Almanac => "almanac",
            EInkTheme::LabPanel => "lab_panel",
            EInkTheme::DotMatrix => "dot_matrix",
            EInkTheme::Broadsheet => "broadsheet",
            EInkTheme::Terminal => "terminal",
            EInkTheme::Receipt => "receipt",
            EInkTheme::FlapBoard => "flap_board",
            EInkTheme::Metro => "metro",
            EInkTheme::Weather => "weather",
            EInkTheme::Glance => "glance",
            EInkTheme::MultiSession => "multi_session",
            EInkTheme::DailyRecap => "daily_recap",
            EInkTheme::Workbook => "workbook",
            EInkTheme::Couplet => "couplet",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.key() == key)
    }

    pub fn cycle_next(self) -> Self {
        let f = Self::featured();
        match f.iter().position(|t| *t == self) {
            Some(i) => f[(i + 1) % f.len()],
            None => f[0],
        }
    }

    pub fn cycle_prev(self) -> Self {
        let f = Self::featured();
        match f.iter().position(|t| *t == self) {
            Some(i) => f[(i + f.len() - 1) % f.len()],
            None => f[f.len() - 1],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EInkImageFormat {
    Mono,
    Gray4,
    #[default]
    Gray16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    #[default]
    Overview,
    Timeline,
    QuotaDetail,
    Gallery,
    GiftCard,
}

impl PageKind {
    pub fn cycle_next(self) -> Self {
        self.cycle_next_with_gallery(false)
    }

    pub fn cycle_prev(self) -> Self {
        self.cycle_prev_with_gallery(false)
    }

    pub fn cycle_next_with_gallery(self, has_gallery: bool) -> Self {
        match self {
            PageKind::Overview => PageKind::Timeline,
            PageKind::Timeline => PageKind::QuotaDetail,
            PageKind::QuotaDetail => {
                if has_gallery {
                    PageKind::Gallery
                } else {
                    PageKind::Overview
                }
            }
            PageKind::Gallery | PageKind::GiftCard => PageKind::Overview,
        }
    }

    pub fn cycle_prev_with_gallery(self, has_gallery: bool) -> Self {
        match self {
            PageKind::Overview => {
                if has_gallery {
                    PageKind::Gallery
                } else {
                    PageKind::QuotaDetail
                }
            }
            PageKind::Timeline => PageKind::Overview,
            PageKind::QuotaDetail => PageKind::Timeline,
            PageKind::Gallery | PageKind::GiftCard => PageKind::QuotaDetail,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PageKind::Overview => "总览",
            PageKind::Timeline => "任务记录",
            PageKind::QuotaDetail => "额度详情",
            PageKind::Gallery => "图片画廊",
            PageKind::GiftCard => "开箱贺卡",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PageKind::Overview => "overview",
            PageKind::Timeline => "timeline",
            PageKind::QuotaDetail => "quota_detail",
            PageKind::Gallery => "gallery",
            PageKind::GiftCard => "gift_card",
        }
    }

    pub fn index_badge(self) -> &'static str {
        match self {
            PageKind::Overview => "1/3",
            PageKind::Timeline => "2/3",
            PageKind::QuotaDetail => "3/3",
            PageKind::Gallery => "IMG",
            PageKind::GiftCard => "GIFT",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum AgentStatus {
    Working,
    Waiting,
    Done,
    Error,
    #[default]
    Idle,
}

impl AgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            AgentStatus::Working => "WORKING",
            AgentStatus::Waiting => "WAITING",
            AgentStatus::Done => "DONE",
            AgentStatus::Error => "ERROR",
            AgentStatus::Idle => "STANDBY",
        }
    }

    pub fn zh_label(self) -> &'static str {
        match self {
            AgentStatus::Working => "运行中",
            AgentStatus::Waiting => "等你确认",
            AgentStatus::Done => "已完成",
            AgentStatus::Error => "异常中断",
            AgentStatus::Idle => "安静待机",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, AgentStatus::Done | AgentStatus::Error | AgentStatus::Idle)
    }
}

/// A task's checklist progress, read from the agent's own plan (TodoWrite / TaskCreate,
/// Codex `update_plan`, Antigravity `update_steps`). Never estimated.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSteps {
    pub done: u32,
    pub total: u32,
    /// The step being worked on (or the next one), empty when everything is done.
    #[serde(default)]
    pub current: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTask {
    pub id: String,
    pub agent: String,
    pub workspace: String,
    /// Where the task came from: the session title, trimmed. Least important line on screen.
    pub title: String,
    /// Legacy one-liner for the older themes: the headline, else the action.
    pub detail: String,
    /// The latest thing worth reading: its question, its error, what it last said.
    #[serde(default)]
    pub headline: String,
    /// What it is doing right now, in plain words ("运行 cargo test", "修改 FocusPage.java").
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub steps: Option<TaskSteps>,
    pub status: AgentStatus,
    pub started_at: i64,
    pub updated_at: i64,
    pub finished_at: Option<i64>,
    pub acknowledged: bool,
    pub pid: Option<u32>,
    pub source: String,
}

impl AgentTask {
    pub fn finish_time_hhmm(&self) -> String {
        let ts = self.finished_at.unwrap_or(self.updated_at);
        format_hhmm(ts)
    }

    pub fn elapsed_display(&self, now_ts: i64) -> String {
        let end = self.finished_at.unwrap_or(now_ts);
        let secs = (end - self.started_at).max(0);
        if secs < 60 {
            format!("{}s", secs.max(1))
        } else if secs < 3600 {
            format!("{}m", secs / 60)
        } else {
            format!("{}h{}m", secs / 3600, (secs % 3600) / 60)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuotaWindow {
    pub label: String,
    /// Remaining percentage 0.0 ..= 100.0
    pub remaining_percent: f32,
    /// Optional unix timestamp when this window resets
    pub resets_at: Option<i64>,
}

impl QuotaWindow {
    pub fn remaining_rounded(&self) -> u8 {
        self.remaining_percent.clamp(0.0, 100.0).round() as u8
    }

    pub fn reset_countdown(&self, now_ts: i64) -> Option<String> {
        let reset = self.resets_at?;
        let diff = reset - now_ts;
        if diff <= 0 {
            return Some("即将重置".into());
        }
        let hours = diff / 3600;
        let mins = (diff % 3600) / 60;
        if hours >= 24 {
            let days = hours / 24;
            let rem_h = hours % 24;
            Some(format!("{}d{}h后重置", days, rem_h))
        } else if hours > 0 {
            Some(format!("{}h{:02}m后重置", hours, mins))
        } else {
            Some(format!("{}m后重置", mins.max(1)))
        }
    }

    pub fn reset_clock(&self) -> Option<String> {
        let reset = self.resets_at?;
        let dt = DateTime::<Utc>::from_timestamp(reset, 0)?.with_timezone(&Local);
        Some(dt.format("%m/%d %H:%M").to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderQuota {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub active: bool,
    pub installed: bool,
    pub logged_in: bool,
    pub plan: Option<String>,
    pub primary: Option<QuotaWindow>,
    pub secondary: Option<QuotaWindow>,
    pub extra_note: Option<String>,
    pub updated_at: i64,
    pub status_reason: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GiftCardFrame {
    #[default]
    Exhibition,
    MaisonCard,
    NoirCard,
    MinimalStamp,
    BotanicalInk,
    TechBlueprint,
    BoardingPass,
    WaxSeal,
    PosterBold,
    NightSky,
    RibbonBox,
    VerticalLetter,
    RedEnvelope,
    Christmas,
}

impl GiftCardFrame {
    pub const ALL: [GiftCardFrame; 14] = [
        GiftCardFrame::Exhibition,
        GiftCardFrame::MaisonCard,
        GiftCardFrame::NoirCard,
        GiftCardFrame::MinimalStamp,
        GiftCardFrame::BotanicalInk,
        GiftCardFrame::TechBlueprint,
        GiftCardFrame::BoardingPass,
        GiftCardFrame::WaxSeal,
        GiftCardFrame::PosterBold,
        GiftCardFrame::NightSky,
        GiftCardFrame::RibbonBox,
        GiftCardFrame::VerticalLetter,
        GiftCardFrame::RedEnvelope,
        GiftCardFrame::Christmas,
    ];

    pub fn key(&self) -> &'static str {
        match self {
            GiftCardFrame::Exhibition => "exhibition",
            GiftCardFrame::MaisonCard => "maison_card",
            GiftCardFrame::NoirCard => "noir_card",
            GiftCardFrame::MinimalStamp => "minimal_stamp",
            GiftCardFrame::BotanicalInk => "botanical_ink",
            GiftCardFrame::TechBlueprint => "tech_blueprint",
            GiftCardFrame::BoardingPass => "boarding_pass",
            GiftCardFrame::WaxSeal => "wax_seal",
            GiftCardFrame::PosterBold => "poster_bold",
            GiftCardFrame::NightSky => "night_sky",
            GiftCardFrame::RibbonBox => "ribbon_box",
            GiftCardFrame::VerticalLetter => "vertical_letter",
            GiftCardFrame::RedEnvelope => "red_envelope",
            GiftCardFrame::Christmas => "christmas",
        }
    }

    pub fn backdrop_rgb(self) -> (u8, u8, u8) {
        match self {
            GiftCardFrame::NoirCard | GiftCardFrame::NightSky => (0x0E, 0x0E, 0x10),
            GiftCardFrame::RedEnvelope => (0xFB, 0xF6, 0xEC),
            GiftCardFrame::Christmas => (0xFA, 0xF8, 0xF2),
            GiftCardFrame::MinimalStamp | GiftCardFrame::BotanicalInk => (0xFA, 0xF8, 0xF3),
            GiftCardFrame::TechBlueprint => (0xF3, 0xF1, 0xEB),
            _ => (0xFF, 0xFF, 0xFF),
        }
    }
}

fn default_gift_music_id() -> String {
    crate::gift_audio::DEFAULT_GIFT_MUSIC_ID.into()
}

fn default_gift_music_volume() -> u8 {
    crate::gift_audio::DEFAULT_GIFT_MUSIC_VOLUME
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftCardConfig {
    pub title: String,
    pub message: String,
    pub signature: String,
    pub frame: GiftCardFrame,
    pub photo_base64: Option<String>,
    #[serde(default = "default_gift_music_id")]
    pub music_id: String,
    #[serde(default = "default_gift_music_volume")]
    pub music_volume: u8,
    #[serde(default)]
    pub custom_audio_name: Option<String>,
    #[serde(default)]
    pub custom_audio_base64: Option<String>,
}

impl Default for GiftCardConfig {
    fn default() -> Self {
        Self {
            title: "致 挚友".into(),
            message: "愿这块安静的小屏，像一扇只属于你的桌面之窗：\n挂上灵感，也替你守望每一件作品完成的时刻。".into(),
            signature: "你的朋友".into(),
            frame: GiftCardFrame::Exhibition,
            photo_base64: None,
            music_id: default_gift_music_id(),
            music_volume: default_gift_music_volume(),
            custom_audio_name: None,
            custom_audio_base64: None,
        }
    }
}

impl GiftCardConfig {
    /// Copy without the (up to ~7 MB) custom audio data URL, for payloads that go to the
    /// webview on every state update. `custom_audio_name` stays so the UI still knows it exists.
    pub fn without_custom_audio_payload(&self) -> Self {
        Self {
            custom_audio_base64: None,
            ..self.clone()
        }
    }

    /// The webview never receives the stored custom audio bytes, so configs it sends back carry
    /// only the name. Re-attach the stored audio when the name still matches; a cleared name
    /// (or a freshly imported file that carries its own bytes) wins.
    pub fn restore_custom_audio_from(&mut self, existing: &GiftCardConfig) {
        if self.custom_audio_base64.is_none()
            && self.custom_audio_name.is_some()
            && self.custom_audio_name == existing.custom_audio_name
        {
            self.custom_audio_base64 = existing.custom_audio_base64.clone();
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_brightness() -> u8 {
    82
}

fn default_night_brightness() -> u8 {
    12
}

fn default_standby_mode() -> String {
    "clock".into()
}

fn default_host_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderVisibility {
    #[serde(default = "default_true")]
    pub codex: bool,
    #[serde(default = "default_true")]
    pub antigravity: bool,
    #[serde(default = "default_true")]
    pub cindy: bool,
    #[serde(default = "default_true")]
    pub claude_code: bool,
    #[serde(default = "default_true")]
    pub workbuddy: bool,
}

impl Default for ProviderVisibility {
    fn default() -> Self {
        Self {
            codex: true,
            antigravity: true,
            cindy: true,
            claude_code: true,
            workbuddy: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryFit {
    #[default]
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryTone {
    /// True full-color native rendering for LX04 IPS display.
    #[default]
    Color,
    /// Fine-art monochrome film tone curve.
    Photo,
    /// High-contrast crisp document/diagram sharpening.
    Document,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryFrame {
    #[default]
    Borderless,
    GalleryMat,
    Polaroid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub caption: String,
    pub filename: String,
    #[serde(default)]
    pub fit: GalleryFit,
    #[serde(default)]
    pub tone: GalleryTone,
    #[serde(default)]
    pub frame: GalleryFrame,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GalleryItemView {
    pub id: String,
    pub title: String,
    pub caption: String,
    pub fit: GalleryFit,
    pub tone: GalleryTone,
    pub frame: GalleryFrame,
    pub created_at: i64,
    pub thumb_base64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GallerySettings {
    pub active_item_id: Option<String>,
    pub slideshow_enabled: bool,
    pub slideshow_interval_mins: u64,
    pub yield_to_agent: bool,
}

impl Default for GallerySettings {
    fn default() -> Self {
        Self {
            active_item_id: None,
            slideshow_enabled: false,
            slideshow_interval_mins: 15,
            yield_to_agent: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default = "default_host_id")]
    pub host_id: String,
    #[serde(default = "default_mac_host_name")]
    pub host_name: String,
    pub device_ip: String,
    #[serde(default)]
    pub usb_serial: String,
    #[serde(default = "default_true")]
    pub usb_auto_launch: bool,
    pub connection_mode: ConnectionMode,
    pub auto_connect: bool,
    pub theme: EInkTheme,
    /// The companion character shown by every layout that has one (`lulu`, `doujie`, `mochi`,
    /// `capy`, `clawd`). Independent of the layout so any layout can host any buddy.
    #[serde(default = "default_buddy")]
    pub buddy: String,
    /// Light / dark for layouts the speaker draws itself; `auto` darkens during the night window.
    #[serde(default)]
    pub color_scheme: ColorScheme,
    #[serde(default)]
    pub display_color_mode: DisplayColorMode,
    pub image_format: EInkImageFormat,
    #[serde(default = "default_brightness")]
    pub lx04_brightness: u8,
    #[serde(default = "default_true")]
    pub night_dim_enabled: bool,
    pub night_dim_start_hour: u8,
    pub night_dim_end_hour: u8,
    #[serde(default = "default_night_brightness")]
    pub night_dim_brightness: u8,
    #[serde(default = "default_standby_mode")]
    pub standby_mode: String,
    pub animation_enabled: bool,
    pub poll_interval_secs: u64,
    pub sound_enabled: bool,
    pub sound_volume: u8,
    pub dnd_enabled: bool,
    pub dnd_start_hour: u8,
    pub dnd_end_hour: u8,
    pub launch_at_login: bool,
    pub codex_auto_follow: bool,
    #[serde(default = "default_true")]
    pub cindy_auto_follow: bool,
    /// Follow Antigravity conversations by reading its local conversation databases.
    #[serde(default = "default_true")]
    pub antigravity_auto_follow: bool,
    /// Follow WorkBuddy read-only (its local database and transcripts).
    #[serde(default = "default_true")]
    pub workbuddy_auto_follow: bool,
    /// WorkBuddy plan's monthly credits (0 = unknown: only usage is shown, no remaining ring).
    #[serde(default)]
    pub workbuddy_monthly_credits: u32,
    /// Also reach the speaker over Bluetooth (for when USB / Wi-Fi aren't available). On by
    /// default: the speaker only falls back to it when USB and Wi-Fi are both unavailable.
    #[serde(default = "default_true")]
    pub lx04_bluetooth: bool,
    /// Speakers (device ids) that connected over USB or Wi-Fi: the only ones Bluetooth connects to.
    #[serde(default)]
    pub lx04_ble_speakers: Vec<String>,
    pub provider_visibility: ProviderVisibility,
    pub onboarding_completed: bool,
    pub gift_card: GiftCardConfig,
    pub gallery: GallerySettings,
}

/// Buddy keys in picker order.
pub const BUDDIES: [&str; 5] = ["lulu", "doujie", "mochi", "capy", "clawd"];

fn default_buddy() -> String {
    "lulu".into()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorScheme {
    /// Light by day, dark during the night window.
    #[default]
    Auto,
    Light,
    Dark,
}

impl ColorScheme {
    pub fn key(self) -> &'static str {
        match self {
            ColorScheme::Auto => "auto",
            ColorScheme::Light => "light",
            ColorScheme::Dark => "dark",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host_id: default_host_id(),
            host_name: default_mac_host_name(),
            device_ip: String::new(),
            usb_serial: String::new(),
            usb_auto_launch: true,
            connection_mode: ConnectionMode::Auto,
            auto_connect: true,
            theme: EInkTheme::FocusCard,
            buddy: default_buddy(),
            color_scheme: ColorScheme::Auto,
            display_color_mode: DisplayColorMode::VividColor,
            image_format: EInkImageFormat::Gray16,
            lx04_brightness: 82,
            night_dim_enabled: true,
            night_dim_start_hour: 23,
            night_dim_end_hour: 7,
            night_dim_brightness: 12,
            standby_mode: "clock".into(),
            animation_enabled: true,
            poll_interval_secs: 60,
            sound_enabled: true,
            sound_volume: 75,
            dnd_enabled: false,
            dnd_start_hour: 23,
            dnd_end_hour: 8,
            launch_at_login: false,
            codex_auto_follow: true,
            cindy_auto_follow: true,
            antigravity_auto_follow: true,
            lx04_bluetooth: true,
            lx04_ble_speakers: Vec::new(),
            workbuddy_auto_follow: true,
            workbuddy_monthly_credits: 0,
            provider_visibility: ProviderVisibility::default(),
            onboarding_completed: false,
            gift_card: GiftCardConfig::default(),
            gallery: GallerySettings::default(),
        }
    }
}

impl Settings {
    pub fn storage_dir() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("com.lx04.aicompanion")
    }

    pub fn config_path() -> PathBuf {
        Self::storage_dir().join("settings.json")
    }

    pub fn claude_cache_path() -> PathBuf {
        Self::storage_dir().join("claude_quota_cache.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut parsed) = serde_json::from_str::<Settings>(&raw) {
                if parsed.host_id.trim().is_empty() {
                    parsed.host_id = default_host_id();
                }
                if parsed.host_name.trim().is_empty() {
                    parsed.host_name = default_mac_host_name();
                }
                if parsed.migrate_buddy_theme() {
                    let _ = parsed.save();
                }
                return parsed;
            }
        }
        let fresh = Self::default();
        let _ = fresh.save();
        fresh
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let dir = Self::storage_dir();
        std::fs::create_dir_all(&dir)?;
        let path = Self::config_path();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    /// The old per-character themes become 伙伴舞台 + that buddy. Returns true when changed.
    pub fn migrate_buddy_theme(&mut self) -> bool {
        let buddy = match self.theme {
            EInkTheme::Doujie => "doujie",
            EInkTheme::MochiCat => "mochi",
            EInkTheme::Capybara => "capy",
            _ => {
                if !BUDDIES.contains(&self.buddy.as_str()) {
                    self.buddy = default_buddy();
                    return true;
                }
                return false;
            }
        };
        self.theme = EInkTheme::Lulu;
        self.buddy = buddy.into();
        true
    }

    pub fn is_provider_enabled(&self, id: &str) -> bool {
        match id {
            "codex" => self.provider_visibility.codex,
            "antigravity" => self.provider_visibility.antigravity,
            "cindy" => self.provider_visibility.cindy,
            "claude_code" => self.provider_visibility.claude_code,
            "workbuddy" => self.provider_visibility.workbuddy,
            _ => true,
        }
    }

    pub fn effective_brightness(&self) -> u8 {
        if crate::sound::is_in_night_dim(self) {
            self.night_dim_brightness.clamp(5, 100)
        } else {
            self.lx04_brightness.clamp(5, 100)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceLinkStatus {
    #[default]
    Disconnected,
    Connecting,
    Listening,
    Connected,
    Reconnecting,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceState {
    pub status: DeviceLinkStatus,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub address: Option<String>,
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub wifi_rssi_dbm: Option<i8>,
    #[serde(default)]
    pub free_ram_mb: Option<u32>,
    #[serde(default)]
    pub brightness: Option<u8>,
    #[serde(default)]
    pub gift_sealed: bool,
    pub last_push_at: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DemoPreset {
    pub label: String,
    pub tasks: Vec<AgentTask>,
    pub quotas: Vec<ProviderQuota>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RenderContext {
    pub page: PageKind,
    pub theme: EInkTheme,
    pub anim_frame: usize,
    pub now_ts: i64,
    pub device: DeviceState,
    pub tasks: Vec<AgentTask>,
    pub active_quotas: Vec<ProviderQuota>,
    pub gift_card: GiftCardConfig,
    pub demo_mode: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub edition: String,
    pub settings: Settings,
    pub device: DeviceState,
    pub current_page: PageKind,
    /// Scene page shared by the speaker and the Mac preview (`hero`, `today`, …).
    #[serde(default)]
    pub scene_page: String,
    pub tasks: Vec<AgentTask>,
    pub quotas: Vec<ProviderQuota>,
    pub active_quota_count: usize,
    pub preview_png_base64: String,
    pub demo_active: bool,
    pub hook_port: u16,
    pub sync_port: u16,
    #[serde(default)]
    pub ble_status: String,
    #[serde(default)]
    pub ble_connected: bool,
    pub lan_ips: Vec<String>,
    pub discovered_lan: Vec<DiscoveredLanLx04>,
    pub last_updated: i64,
    pub gallery_count: usize,
}

impl Default for AppSnapshot {
    fn default() -> Self {
        Self {
            edition: "lx04".into(),
            settings: Settings::default(),
            device: DeviceState::default(),
            current_page: PageKind::Overview,
            scene_page: "hero".into(),
            tasks: Vec::new(),
            quotas: Vec::new(),
            active_quota_count: 0,
            preview_png_base64: String::new(),
            demo_active: false,
            hook_port: DEFAULT_EVENT_PORT,
            sync_port: DEFAULT_LX04_SYNC_PORT,
            ble_status: String::new(),
            ble_connected: false,
            lan_ips: Vec::new(),
            discovered_lan: Vec::new(),
            last_updated: 0,
            gallery_count: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HookStatusReport {
    pub codex_installed: bool,
    pub codex_hook_configured: bool,
    pub antigravity_installed: bool,
    pub antigravity_hook_configured: bool,
    pub antigravity_cli_installed: bool,
    pub antigravity_cli_path: Option<String>,
    pub claude_installed: bool,
    pub claude_hook_configured: bool,
    pub claude_statusline_configured: bool,
    pub cindy_installed: bool,
    pub backup_files: HashMap<String, String>,
}

pub fn format_hhmm(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|d| d.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".into())
}

pub fn format_date_cn(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|d| {
            let local = d.with_timezone(&Local);
            let wk = match local.format("%u").to_string().as_str() {
                "1" => "周一",
                "2" => "周二",
                "3" => "周三",
                "4" => "周四",
                "5" => "周五",
                "6" => "周六",
                _ => "周日",
            };
            format!("{} {}", local.format("%m月%d日"), wk)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod gift_custom_audio_tests {
    use super::GiftCardConfig;

    fn stored() -> GiftCardConfig {
        GiftCardConfig {
            music_id: "custom".into(),
            custom_audio_name: Some("song.mp3".into()),
            custom_audio_base64: Some("data:audio/mpeg;base64,AAAA".into()),
            ..Default::default()
        }
    }

    #[test]
    fn snapshot_copy_drops_audio_bytes_but_keeps_name() {
        let slim = stored().without_custom_audio_payload();
        assert_eq!(slim.custom_audio_base64, None);
        assert_eq!(slim.custom_audio_name.as_deref(), Some("song.mp3"));
    }

    #[test]
    fn saving_slim_config_keeps_stored_audio() {
        let mut incoming = stored().without_custom_audio_payload();
        incoming.restore_custom_audio_from(&stored());
        assert_eq!(incoming, stored());
    }

    #[test]
    fn clearing_or_replacing_audio_is_respected() {
        let mut cleared = stored().without_custom_audio_payload();
        cleared.custom_audio_name = None;
        cleared.restore_custom_audio_from(&stored());
        assert_eq!(cleared.custom_audio_base64, None);

        let mut replaced = stored();
        replaced.custom_audio_name = Some("song.mp3".into());
        replaced.custom_audio_base64 = Some("data:audio/mpeg;base64,BBBB".into());
        replaced.restore_custom_audio_from(&stored());
        assert_eq!(
            replaced.custom_audio_base64.as_deref(),
            Some("data:audio/mpeg;base64,BBBB")
        );
    }
}
