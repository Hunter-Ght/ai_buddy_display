use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub const DEFAULT_EVENT_PORT: u16 = 47890;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    #[default]
    Active,
    Passive,
    AutoDirect,
    BleDirect,
    UsbDirect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EInkTheme {
    /// iPhone lock-screen layout: big time, quota rings, one notification card (default).
    #[default]
    LockScreen,
    /// Live-Activity layout: one big verb, 4-step progress, quotas as batteries.
    LiveActivity,
    /// Lock-screen skeleton with magazine typography: Didone time, thin rings, caption.
    EditorialLock,
    /// Handwritten note from the agent: one plain sentence with greeting and signature.
    Note,
    /// 噜噜 keeps you company: character sticker + speech bubble + quota bars.
    Lulu,
    /// 豆姐 keeps you company: character sticker + speech bubble + quota bars.
    Doujie,
    /// 奶牛猫团子: Japanese hand-drawn line-art tuxedo kitten with cloud speech bubble.
    MochiCat,
    /// 佛系水豚: 3D matte clay capybara with tangerine + gentle healing wording.
    Capybara,
    /// 像素电子宠物机: retro Tamagotchi LCD handheld pet with pixel hearts & energy bars.
    Tamagotchi,
    /// Classic card layout.
    #[serde(alias = "ink_landscape")] // removed theme: old settings fall back here
    EditorialSwiss,
    BraunHardware,
    PaperZen,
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
    /// Museum wall label: the running task is "the work", the agent its co-author.
    GalleryLabel,
    /// Poetry page: a classical line for the current solar term, agent status as a footnote.
    PoetryPage,
    /// Almanac / tear-off calendar with status-aware 宜 / 忌.
    Almanac,
    /// Instrument-panel / mixer-console look: giant mono numerals, channel strips, dial.
    LabPanel,
    /// 1-bit pixel aesthetic: dot-matrix digits, pixel sprite, dithered tracks.
    DotMatrix,
    /// Newspaper front page: serif masthead, headline column, "quota market" sidebar.
    Broadsheet,
}

impl EInkTheme {
    /// Gallery / tray / hardware-key order. The first `FEATURED_COUNT` are the curated set.
    pub const ALL: [EInkTheme; 24] = [
        EInkTheme::EditorialSwiss,
        EInkTheme::BraunHardware,
        EInkTheme::PaperZen,
        EInkTheme::LockScreen,
        EInkTheme::EditorialLock,
        EInkTheme::Note,
        EInkTheme::LiveActivity,
        EInkTheme::Lulu,
        EInkTheme::Doujie,
        EInkTheme::MochiCat,
        EInkTheme::Capybara,
        EInkTheme::Tamagotchi,
        EInkTheme::Rhythm,
        EInkTheme::Grid,
        EInkTheme::Studio,
        EInkTheme::GalleryLabel,
        EInkTheme::Maison,
        EInkTheme::Noir,
        EInkTheme::Cover,
        EInkTheme::PoetryPage,
        EInkTheme::Almanac,
        EInkTheme::LabPanel,
        EInkTheme::DotMatrix,
        EInkTheme::Broadsheet,
    ];
    pub const FEATURED_COUNT: usize = 12;

    pub fn featured() -> &'static [EInkTheme] {
        &Self::ALL[..Self::FEATURED_COUNT]
    }

    pub fn label(&self) -> &'static str {
        match self {
            EInkTheme::LockScreen => "锁屏",
            EInkTheme::LiveActivity => "实时活动",
            EInkTheme::EditorialLock => "杂志锁屏",
            EInkTheme::Note => "便签",
            EInkTheme::Lulu => "噜噜",
            EInkTheme::Doujie => "豆姐",
            EInkTheme::MochiCat => "奶牛猫团子",
            EInkTheme::Capybara => "佛系水豚",
            EInkTheme::Tamagotchi => "像素宠物机",
            EInkTheme::EditorialSwiss => "瑞士极简杂志",
            EInkTheme::BraunHardware => "博朗工业仪表",
            EInkTheme::PaperZen => "和风纸墨治愈",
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
        }
    }

    /// Stable snake_case key (matches serde) used by tray menu ids and thumbnails.
    pub fn key(&self) -> &'static str {
        match self {
            EInkTheme::LockScreen => "lock_screen",
            EInkTheme::LiveActivity => "live_activity",
            EInkTheme::EditorialLock => "editorial_lock",
            EInkTheme::Note => "note",
            EInkTheme::Lulu => "lulu",
            EInkTheme::Doujie => "doujie",
            EInkTheme::MochiCat => "mochi_cat",
            EInkTheme::Capybara => "capybara",
            EInkTheme::Tamagotchi => "tamagotchi",
            EInkTheme::EditorialSwiss => "editorial_swiss",
            EInkTheme::BraunHardware => "braun_hardware",
            EInkTheme::PaperZen => "paper_zen",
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
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.key() == key)
    }

    /// Long-press on the device cycles through the curated set only; from a non-featured
    /// theme it jumps back into the set.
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

impl From<EInkImageFormat> for zectrix_sdk::ImageFormat {
    fn from(f: EInkImageFormat) -> Self {
        match f {
            EInkImageFormat::Mono => zectrix_sdk::ImageFormat::Mono,
            EInkImageFormat::Gray4 => zectrix_sdk::ImageFormat::Gray4,
            EInkImageFormat::Gray16 => zectrix_sdk::ImageFormat::Gray16,
        }
    }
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTask {
    pub id: String,
    pub agent: String,
    pub workspace: String,
    pub title: String,
    pub detail: String,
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
    /// Solo-exhibition opening invitation addressed to the recipient.
    #[default]
    Exhibition,
    /// Perfume-box style centred card ("pour 挚友").
    MaisonCard,
    /// Black campaign card; photo bleeds off the right edge.
    NoirCard,
    MinimalStamp,
    BotanicalInk,
    TechBlueprint,
    /// Airline boarding pass with perforated stub and barcode.
    BoardingPass,
    /// Envelope flap sealed with a scalloped wax seal.
    WaxSeal,
    /// Swiss typographic poster with a giant inverted glyph block.
    PosterBold,
    /// Full-black starry night with crescent moon and constellation.
    NightSky,
    /// Gift box ribbon + bow with a hanging name tag.
    RibbonBox,
    /// Traditional vertical (right-to-left) Chinese letter paper.
    VerticalLetter,
}

impl GiftCardFrame {
    pub const ALL: [GiftCardFrame; 12] = [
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
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftCardConfig {
    pub title: String,
    pub message: String,
    pub signature: String,
    pub frame: GiftCardFrame,
    /// Optional base64-encoded PNG/JPG photo for postcard mode
    pub photo_base64: Option<String>,
}

impl Default for GiftCardConfig {
    fn default() -> Self {
        Self {
            title: "致 挚友".into(),
            message: "愿这块安静的小屏，像一面只属于你的展墙：\n挂上灵感，也替你守望每一件作品完成的时刻。".into(),
            signature: "你的朋友".into(),
            frame: GiftCardFrame::Exhibition,
            photo_base64: None,
        }
    }
}

fn default_true() -> bool {
    true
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
}

impl Default for ProviderVisibility {
    fn default() -> Self {
        Self {
            codex: true,
            antigravity: true,
            cindy: true,
            claude_code: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryFit {
    /// Fit entire image inside canvas with clean white margins (ideal for diagrams & screenshots).
    #[default]
    Contain,
    /// Center-crop to fill canvas edge-to-edge (ideal for photos & artwork).
    Cover,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryTone {
    /// Fine-art 16-level grayscale photographic tone curve.
    #[default]
    Photo,
    /// High-contrast paper-white lift + crisp black-line sharpening for diagrams & docs.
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
    pub device_ip: String,
    #[serde(default)]
    pub ble_device_id: String,
    #[serde(default)]
    pub ble_pairing_pin: String,
    #[serde(default)]
    pub usb_port: String,
    pub connection_mode: ConnectionMode,
    pub auto_connect: bool,
    pub theme: EInkTheme,
    pub image_format: EInkImageFormat,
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
    pub provider_visibility: ProviderVisibility,
    pub onboarding_completed: bool,
    pub gift_card: GiftCardConfig,
    pub gallery: GallerySettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            device_ip: String::new(),
            ble_device_id: String::new(),
            ble_pairing_pin: String::new(),
            usb_port: String::new(),
            connection_mode: ConnectionMode::Active,
            auto_connect: false,
            theme: EInkTheme::LockScreen,
            image_format: EInkImageFormat::Gray16,
            animation_enabled: true,
            poll_interval_secs: 90,
            sound_enabled: true,
            sound_volume: 75,
            dnd_enabled: false,
            dnd_start_hour: 23,
            dnd_end_hour: 8,
            launch_at_login: false,
            codex_auto_follow: true,
            cindy_auto_follow: true,
            provider_visibility: ProviderVisibility::default(),
            onboarding_completed: false,
            gift_card: GiftCardConfig::default(),
            gallery: GallerySettings::default(),
        }
    }
}

impl Settings {
    pub fn storage_dir() -> PathBuf {
        #[cfg(feature = "direct-firmware")]
        let folder = "com.zectrix.note4.aicompanion.direct";
        #[cfg(not(feature = "direct-firmware"))]
        let folder = "com.zectrix.note4.aicompanion";

        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(folder)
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
            if let Ok(parsed) = serde_json::from_str::<Settings>(&raw) {
                return parsed;
            }
        }
        Self::default()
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

    pub fn is_provider_enabled(&self, id: &str) -> bool {
        match id {
            "codex" => self.provider_visibility.codex,
            "antigravity" => self.provider_visibility.antigravity,
            "cindy" => self.provider_visibility.cindy,
            "claude_code" => self.provider_visibility.claude_code,
            _ => true,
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
    pub fw_version: Option<String>,
    #[serde(default)]
    pub dual_boot_available: bool,
    #[serde(default)]
    pub active_ota_slot: Option<u8>,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub wifi_rssi_dbm: Option<i8>,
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
    pub tasks: Vec<AgentTask>,
    pub quotas: Vec<ProviderQuota>,
    pub active_quota_count: usize,
    pub preview_png_base64: String,
    pub demo_active: bool,
    pub hook_port: u16,
    pub last_updated: i64,
    pub gallery_count: usize,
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
