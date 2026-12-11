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
    /// 焦点卡: the speaker draws it natively — one big card for whatever matters most right now
    /// (waiting / failed / low quota / just done / running / idle), the buddy living on the card,
    /// other jobs on the side and quota rings below. Scene changes are animations, not layouts.
    /// Keys of retired e-ink-era themes land here.
    #[default]
    #[serde(
        alias = "braun_hardware", alias = "paper_zen", alias = "console_lanes",
        alias = "console_roster", alias = "clean_lanes", alias = "clean_roster",
        alias = "ink_kanban", alias = "ink_lanes", alias = "ink_roster", alias = "ink_tiles",
        alias = "lock_screen", alias = "live_activity", alias = "editorial_lock", alias = "note",
        alias = "tamagotchi", alias = "rhythm", alias = "grid", alias = "maison", alias = "noir",
        alias = "cover", alias = "studio", alias = "gallery_label", alias = "poetry_page",
        alias = "almanac", alias = "lab_panel", alias = "dot_matrix", alias = "broadsheet",
        alias = "receipt", alias = "glance", alias = "multi_session",
        alias = "daily_recap", alias = "workbook", alias = "couplet", alias = "ink_landscape",
        alias = "aurora_studio", alias = "apple_standby", alias = "warm_atelier", alias = "cyber_hud"
    )]
    FocusCard,
    /// 伙伴舞台: the chosen buddy (`Settings::buddy`) as a full-color sticker + speech bubble +
    /// quota bars. Kept under the old `lulu` key; the three variants below are legacy keys that
    /// migrate to this theme plus a buddy on load.
    Lulu,
    Doujie,
    MochiCat,
    Capybara,
    /// 任务看板: the speaker draws every job as a card in 需要你 / 进行中 / 完成 columns; cards
    /// slide between columns when their state changes.
    Board,
    /// 伙伴小屋: the buddy's room; tasks are things happening in it (typing computer, a visitor
    /// at the door, a gift to unwrap, quota jars on the shelf).
    Room,
    /// 任务花园: every job a plant that grows with its steps and blooms when done.
    Garden,
    /// 驾驶舱: quota gauges, agent lamps and real controls (sound, volume, 全部收下).
    Cockpit,
    /// 主次赛道: the most important job owns a big lane (its car on a track, its quota as fuel);
    /// two small lanes below; finished work parks in the ✓ pocket.
    Lanes,
    /// 自适应便当盒: compartments sized by urgency; the main one swells for a request.
    Bento,
    /// 手牌: the main job is the card in play, the rest a fanned hand, quotas as mana crystals.
    Hand,
    /// 放大镜列表: one column; the item in the middle is magnified, the rest shrink with distance.
    Lens,
    /// 天气: the desk as a weather report; clouds are running jobs, a storm a failure, a yellow
    /// 预警 banner what waits for you; hourly activity and quotas along the bottom.
    Weather,
    /// 报纸: the morning paper; the lead story is what matters most (号外 for a request), briefs
    /// for the rest, quotas as a market table.
    News,
    /// Airport split-flap departures board.
    FlapBoard,
    /// Tokyo-night terminal: typed output, process pane, quota meters.
    Terminal,
    /// Subway line map: 出发 → 写代码 → 等你确认 → 完成; quotas as colored transfer lines.
    Metro,
    /// Classic Swiss editorial layout with restrained Swiss vermilion & alpine green accents.
    EditorialSwiss,
}

impl EInkTheme {
    /// Gallery / tray / touch-swipe order. The first `FEATURED_COUNT` are the curated set.
    pub const ALL: [EInkTheme; 16] = [
        // Most useful first (task status + approvals + quota at a glance), playful ones last.
        EInkTheme::FocusCard,
        EInkTheme::Lulu,
        EInkTheme::Bento,
        EInkTheme::Lanes,
        EInkTheme::Board,
        EInkTheme::Lens,
        EInkTheme::Weather,
        EInkTheme::News,
        EInkTheme::Cockpit,
        EInkTheme::Terminal,
        EInkTheme::Hand,
        EInkTheme::Room,
        EInkTheme::Garden,
        EInkTheme::FlapBoard,
        EInkTheme::Metro,
        EInkTheme::EditorialSwiss,
    ];
    pub const FEATURED_COUNT: usize = 16;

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
            EInkTheme::Board => (0xF3, 0xF4, 0xF7),
            EInkTheme::Room => (0xF6, 0xEA, 0xDB),
            EInkTheme::Garden => (0xDD, 0xF3, 0xE8),
            EInkTheme::Cockpit => (0x16, 0x19, 0x1F),
            EInkTheme::Lanes | EInkTheme::Bento | EInkTheme::Lens => (0xF1, 0xF2, 0xF5),
            EInkTheme::Hand => (0xDC, 0xE8, 0xE2),
            EInkTheme::Weather => (0x5F, 0x88, 0xBF),
            EInkTheme::News => (0xF3, 0xEE, 0xE3),
            EInkTheme::FlapBoard => (0x16, 0x18, 0x1D),
            EInkTheme::Terminal => (0x14, 0x17, 0x1C),
            EInkTheme::Metro => (0xFF, 0xFF, 0xFF),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            EInkTheme::FocusCard => "焦点卡",
            EInkTheme::Lulu => "伙伴舞台",
            EInkTheme::Doujie => "豆姐",
            EInkTheme::MochiCat => "奶牛猫团子",
            EInkTheme::Capybara => "佛系水豚",
            EInkTheme::Board => "任务看板",
            EInkTheme::Room => "伙伴小屋",
            EInkTheme::Garden => "任务花园",
            EInkTheme::Cockpit => "驾驶舱",
            EInkTheme::Lanes => "主次赛道",
            EInkTheme::Bento => "便当盒",
            EInkTheme::Hand => "手牌",
            EInkTheme::Lens => "放大镜",
            EInkTheme::Weather => "天气",
            EInkTheme::News => "报纸",
            EInkTheme::EditorialSwiss => "瑞士极简杂志",
            EInkTheme::Terminal => "终端",
            EInkTheme::FlapBoard => "翻牌屏",
            EInkTheme::Metro => "地铁线路",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            EInkTheme::FocusCard => "focus_card",
            EInkTheme::Lulu => "lulu",
            EInkTheme::Doujie => "doujie",
            EInkTheme::MochiCat => "mochi_cat",
            EInkTheme::Capybara => "capybara",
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
            EInkTheme::EditorialSwiss => "editorial_swiss",
            EInkTheme::Terminal => "terminal",
            EInkTheme::FlapBoard => "flap_board",
            EInkTheme::Metro => "metro",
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
    /// A step is marked in progress: the agent stopped in the middle of its plan. Pending steps
    /// alone don't count (they are often a backlog for later).
    #[serde(default)]
    pub doing: bool,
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
    /// How the latest turn ended, see `finish::Outcome` ("" while it runs, or from older saves).
    #[serde(default)]
    pub outcome: String,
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
            title: crate::edition::GIFT_TITLE.into(),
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
    /// `capy`, `clawd`, `codex`). Independent of the layout so any layout can host any buddy.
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
    /// Phones play to the speaker over Bluetooth: keep it connectable for paired phones
    /// (XiaoAi makes it unreachable 15 minutes after its Bluetooth button).
    #[serde(default = "default_true")]
    pub lx04_bt_speaker: bool,
    /// The speaker shows up in music apps' 投放 (DLNA) lists.
    #[serde(default = "default_true")]
    pub lx04_dlna: bool,
    #[serde(default = "default_true")]
    pub night_dim_enabled: bool,
    /// Away from the Mac, Claude Code's permission prompts can be answered on the speaker.
    #[serde(default = "default_true")]
    pub speaker_approval: bool,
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
    /// Follow Claude Code by reading its local transcripts (no hooks needed; stands aside while
    /// the hooks are installed).
    #[serde(default = "default_true")]
    pub claude_auto_follow: bool,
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
/// The buddies on offer (picker, wheel, validation).
pub const BUDDIES: [&str; 5] = ["lulu", "doujie", "capy", "clawd", "codex"];
/// Hidden for now (2026-12-08, to keep the set to five): art and renderer stay, the picker and
/// the speaker's wheel do not offer them, and a saved pick falls back to the default.
pub const HIDDEN_BUDDIES: [&str; 1] = ["mochi"];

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
            lx04_bt_speaker: true,
            lx04_dlna: true,
            night_dim_enabled: true,
            speaker_approval: true,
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
            claude_auto_follow: true,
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
                let mut changed = parsed.migrate_buddy_theme();
                changed |= crate::edition::adopt_gift_defaults(&mut parsed.gift_card);
                if changed {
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
            EInkTheme::MochiCat => "lulu", // 团子 is hidden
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
