use anyhow::{Context, Result};
use base64::Engine as _;
use resvg::tiny_skia::Pixmap;
use resvg::usvg::{fontdb, Options, Tree};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::models::{
    format_date_cn, format_hhmm, AgentStatus, AgentTask, DeviceLinkStatus, DisplayColorMode,
    EInkTheme, GiftCardConfig, GiftCardFrame, PageKind, ProviderQuota, RenderContext,
};

mod apple;
pub mod focus;
pub mod ink;
pub mod tech;
pub mod mascot;
mod tamagotchi;
mod artsy;
pub mod gallery;
mod gifts;
mod kit;
mod maison;
mod metaphor;
mod utility;
mod folk;
mod modern;
mod themes;

pub const CANVAS_W: u32 = 800;
pub const CANVAS_H: u32 = 480;

pub struct EInkRenderer {
    fontdb: Arc<fontdb::Database>,
}

impl EInkRenderer {
    pub fn new(font_dirs: &[PathBuf]) -> Self {
        let mut db = fontdb::Database::new();
        let mut loaded = 0usize;
        for dir in font_dirs {
            if dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if matches!(
                            p.extension().and_then(|e| e.to_str()),
                            Some("ttf" | "otf" | "ttc")
                        ) {
                            if db.load_font_file(&p).is_ok() {
                                loaded += 1;
                            }
                        }
                    }
                }
            }
            // Stop once bundled fonts are loaded so packaged .app bundles never
            // probe the build-time CARGO_MANIFEST_DIR (which may live inside ~/Documents
            // and trigger a blocking macOS TCC permission prompt).
            if loaded > 0 {
                break;
            }
        }
        // Fallback: load system fonts only if bundled fonts weren't found
        if loaded == 0 {
            db.load_system_fonts();
        }
        db.set_sans_serif_family("Noto Sans CJK SC");
        db.set_monospace_family("JetBrains Mono");
        Self {
            fontdb: Arc::new(db),
        }
    }

    pub fn default_with_bundled_fonts(resource_dir: Option<&Path>) -> Self {
        let mut dirs = Vec::new();
        if let Some(res) = resource_dir {
            dirs.push(res.join("assets/fonts"));
            dirs.push(res.join("fonts"));
            dirs.push(res.to_path_buf());
        }
        // Dev / cargo test fallback
        let manifest_fonts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
        dirs.push(manifest_fonts);
        Self::new(&dirs)
    }

    pub fn render_png(&self, ctx: &RenderContext) -> Result<Vec<u8>> {
        let svg = build_svg(ctx);
        let bg = if ctx.page == PageKind::GiftCard {
            ctx.gift_card.frame.backdrop_rgb()
        } else {
            ctx.theme.backdrop_rgb()
        };
        self.rasterize_svg_with_bg(&svg, bg)
    }

    /// Auto-fits 800x480 (1:1), 500x300 (full-bleed 1.6x -> 800x480), or classic 400x300
    /// (centered 1.6x -> 640x480 on matched theme paper backdrop) SVGs onto the 800x480 canvas.
    pub fn rasterize_svg_with_bg(&self, svg: &str, bg_rgb: (u8, u8, u8)) -> Result<Vec<u8>> {
        let mut opt = Options::default();
        opt.fontdb = self.fontdb.clone();
        opt.font_family = "Noto Sans CJK SC".into();

        let tree = Tree::from_str(svg, &opt).context("SVG 解析失败")?;
        let mut pixmap = Pixmap::new(CANVAS_W, CANVAS_H).context("创建 800x480 画布失败")?;
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(
            bg_rgb.0, bg_rgb.1, bg_rgb.2, 0xFF,
        ));
        let w = tree.size().width();
        let transform = if w >= 790.0 {
            resvg::tiny_skia::Transform::identity()
        } else if w >= 490.0 {
            // Native 500x300 (5:3) -> exact 800x480 full-bleed with zero sidebars!
            resvg::tiny_skia::Transform::from_scale(1.6, 1.6)
        } else {
            // Classic 400x300 (4:3) -> razor-sharp 640x480 centered on matched paper canvas
            resvg::tiny_skia::Transform::from_scale(1.6, 1.6).post_translate(80.0, 0.0)
        };
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        pixmap.encode_png().context("PNG 编码失败")
    }

    pub fn rasterize_native_800x480_svg(&self, svg: &str) -> Result<Vec<u8>> {
        self.rasterize_svg_with_bg(svg, (0x0F, 0x11, 0x15))
    }

    pub fn rasterize_svg(&self, svg: &str) -> Result<Vec<u8>> {
        self.rasterize_svg_with_bg(svg, (255, 255, 255))
    }
}

struct Palette {
    bg: &'static str,
    surface: &'static str,
    surface_alt: &'static str,
    ink: &'static str,
    ink_soft: &'static str,
    ink_muted: &'static str,
    line: &'static str,
    track: &'static str,
    /// Primary brand/editorial accent (e.g. Swiss vermilion, Braun signal orange, Washi matcha)
    accent: &'static str,
    /// Semantic positive accent (Done / Connected)
    accent_ok: &'static str,
    /// Semantic urgent accent (Waiting / Error)
    accent_alert: &'static str,
    radius: u32,
    /// Family used for headlines (hero titles, page titles).
    title_font: &'static str,
}

fn theme_palette(theme: EInkTheme) -> Palette {
    match theme {
        // Literary / luxury / character themes draw every page themselves; this palette backs fallbacks.
        EInkTheme::Maison
        | EInkTheme::Noir
        | EInkTheme::Cover
        | EInkTheme::Studio
        | EInkTheme::GalleryLabel
        | EInkTheme::LockScreen
        | EInkTheme::LiveActivity
        | EInkTheme::EditorialLock
        | EInkTheme::Note
        | EInkTheme::FocusCard
        | EInkTheme::Lulu
        | EInkTheme::Doujie
        | EInkTheme::MochiCat
        | EInkTheme::Capybara
        | EInkTheme::Tamagotchi
        | EInkTheme::Rhythm
        | EInkTheme::Grid
        | EInkTheme::PoetryPage
        | EInkTheme::Almanac
        | EInkTheme::Terminal
        | EInkTheme::Receipt
        | EInkTheme::FlapBoard
        | EInkTheme::Metro
        | EInkTheme::Weather
        | EInkTheme::Glance
        | EInkTheme::MultiSession
        | EInkTheme::DailyRecap
        | EInkTheme::Workbook
        | EInkTheme::Couplet => Palette {
            bg: "#FFFFFF",
            surface: "#FFFFFF",
            surface_alt: "#EFEFEF",
            ink: "#161616",
            ink_soft: "#444444",
            ink_muted: "#7A7A7A",
            line: "#D2D2D2",
            track: "#E2E2E2",
            accent: "#D9381E",
            accent_ok: "#1D7A4F",
            accent_alert: "#C92A2A",
            radius: 0,
            title_font: "Noto Serif SC, Noto Sans CJK SC",
        },
        EInkTheme::EditorialSwiss => Palette {
            bg: "#F9F8F4",
            surface: "#FFFFFF",
            surface_alt: "#EFECE4",
            ink: "#161615",
            ink_soft: "#44423E",
            ink_muted: "#7A766F",
            line: "#DCD7CC",
            track: "#E6E2D8",
            accent: "#D9381E",       // Swiss International Vermilion
            accent_ok: "#1D7A4F",    // Alpine Pine Green
            accent_alert: "#C92A2A",
            radius: 10,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::BraunHardware => Palette {
            bg: "#F3F1EB",
            surface: "#FFFFFF",
            surface_alt: "#E7E3D9",
            ink: "#1A1A18",
            ink_soft: "#42403C",
            ink_muted: "#78746D",
            line: "#CBC5B9",
            track: "#DDD8CC",
            accent: "#E85D04",       // Iconic Dieter Rams Braun Signal Orange
            accent_ok: "#26734D",    // Braun Instrument Green
            accent_alert: "#D9381E",
            radius: 4,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::PaperZen
        | EInkTheme::InkKanban
        | EInkTheme::InkLanes
        | EInkTheme::InkRoster
        | EInkTheme::InkTiles
        | EInkTheme::ConsoleLanes
        | EInkTheme::ConsoleRoster
        | EInkTheme::CleanLanes
        | EInkTheme::CleanRoster => Palette {
            bg: "#FAF6EE",
            surface: "#FFFDF9",
            surface_alt: "#EFE8DA",
            ink: "#231F1B",
            ink_soft: "#574E44",
            ink_muted: "#8C8174",
            line: "#E0D6C4",
            track: "#E8E0D0",
            accent: "#4E7054",       // Calm Matcha Moss
            accent_ok: "#4E7054",
            accent_alert: "#C0392B", // Traditional Vermilion Ink Seal
            radius: 14,
            // Brush-like Kai headlines suit the stationery mood better than a grotesk.
            title_font: "LXGW WenKai, Noto Sans CJK SC",
        },
        EInkTheme::LabPanel => Palette {
            bg: "#F6F7F5",
            surface: "#FFFFFF",
            surface_alt: "#E6EAE6",
            ink: "#121514",
            ink_soft: "#3B4240",
            ink_muted: "#707A77",
            line: "#CFD6D3",
            track: "#DDE2E0",
            accent: "#0D7377",
            accent_ok: "#1E824C",
            accent_alert: "#D64541",
            radius: 2,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::DotMatrix => Palette {
            bg: "#FAF8F2",
            surface: "#FFFFFF",
            surface_alt: "#EAE6DA",
            ink: "#111111",
            ink_soft: "#2D2D2B",
            ink_muted: "#5A5852",
            line: "#1A1A18",
            track: "#D8D4C8",
            accent: "#D9480F",
            accent_ok: "#2B8A3E",
            accent_alert: "#C92A2A",
            radius: 0,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::Broadsheet => Palette {
            bg: "#FAF7F0",
            surface: "#FFFDF8",
            surface_alt: "#EFEADF",
            ink: "#161412",
            ink_soft: "#423D37",
            ink_muted: "#746D63",
            line: "#C5BCAC",
            track: "#E4DDD0",
            accent: "#A62626",       // Financial Times / Editorial Burgundy
            accent_ok: "#266D49",
            accent_alert: "#B82929",
            radius: 0,
            title_font: "Noto Serif SC, Noto Sans CJK SC",
        },
    }
}

fn build_svg(ctx: &RenderContext) -> String {
    if ctx.page == PageKind::GiftCard {
        return gifts::build(&ctx.gift_card, ctx.now_ts)
            .unwrap_or_else(|| build_gift_card_svg(&ctx.gift_card));
    }
    if ctx.page == PageKind::Gallery {
        return gallery::render_empty_gallery_svg();
    }

    // Literary / luxury / mascot themes own every page (overview, journal, allowance).
    if let Some(svg) = focus::render(ctx)
        .or_else(|| tech::render(ctx))
        .or_else(|| ink::render(ctx))
        .or_else(|| mascot::render(ctx))
        .or_else(|| tamagotchi::render(ctx))
        .or_else(|| apple::render(ctx))
        .or_else(|| modern::render(ctx))
        .or_else(|| maison::render(ctx))
        .or_else(|| artsy::render(ctx))
        .or_else(|| metaphor::render(ctx))
        .or_else(|| utility::render(ctx))
        .or_else(|| folk::render(ctx))
    {
        return svg;
    }

    // Newer themes own the whole overview canvas (custom header + layout).
    if ctx.page == PageKind::Overview {
        if let Some(svg) = themes::overview(ctx) {
            return svg;
        }
    }

    let p = theme_palette(ctx.theme);
    let wide = ctx.theme.is_native_500x300();
    let cw: i32 = if wide { 500 } else { 400 };
    let mut s = String::with_capacity(14_000);
    s.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{cw}" height="300" viewBox="0 0 {cw} 300">"##
    ));
    s.push_str(&format!(
        r##"<rect x="0" y="0" width="{cw}" height="300" fill="{}"/>"##,
        p.bg
    ));

    // Theme-specific subtle architectural backdrop details
    match ctx.theme {
        EInkTheme::EditorialSwiss => {
            // Signature Swiss top vermilion hairline accent
            s.push_str(&format!(
                r##"<rect x="0" y="0" width="{cw}" height="3" fill="{}"/>"##,
                p.accent
            ));
        }
        EInkTheme::BraunHardware => {
            // Precision corner registration marks + signature Braun orange power dot
            let r1 = cw - 12;
            let r2 = cw - 6;
            s.push_str(&format!(
                r##"<g stroke="#B8B2A6" stroke-width="1" fill="none">
                    <path d="M6 12 V6 H12 M{r1} 6 H{r2} V12 M6 288 V294 H12 M{r1} 294 H{r2} V288"/>
                   </g>"##
            ));
        }
        EInkTheme::PaperZen => {
            // Delicate Washi stationery inner hairline border
            let iw = cw - 14;
            s.push_str(&format!(
                r##"<rect x="7" y="7" width="{iw}" height="286" rx="12" fill="none" stroke="{}" stroke-width="1"/>"##,
                p.line
            ));
        }
        _ => {}
    }

    draw_top_bar(&mut s, ctx, &p, cw);

    match ctx.page {
        PageKind::Overview => draw_overview_page(&mut s, ctx, &p, cw),
        PageKind::Timeline => draw_timeline_page(&mut s, ctx, &p, cw),
        PageKind::QuotaDetail => draw_quota_detail_page(&mut s, ctx, &p, cw),
        PageKind::Gallery | PageKind::GiftCard => {}
    }

    s.push_str("</svg>");
    s
}

// ---------------------------------------------------------------------------
// Top Telemetry Bar (y = 0..34)
// ---------------------------------------------------------------------------

fn draw_top_bar(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    let connected = ctx.device.status == DeviceLinkStatus::Connected;
    let margin = 18;
    let right_x = cw - margin;

    // Left: semantic connection LED + page label + page index
    if connected {
        s.push_str(&format!(
            r##"<circle cx="22" cy="19" r="3.8" fill="{}"/>"##,
            p.accent_ok
        ));
    } else {
        s.push_str(&format!(
            r##"<circle cx="22" cy="19" r="3.2" fill="none" stroke="{}" stroke-width="1.5"/>"##,
            p.ink_muted
        ));
    }

    let page_title = ctx.page.label();
    s.push_str(&format!(
        r##"<text x="31" y="23" font-family="Noto Sans CJK SC" font-weight="700" font-size="11.5" fill="{}">{}</text>"##,
        p.ink,
        esc(page_title)
    ));

    // Page indicator pill (e.g. 1/3)
    let pill_x = 36 + display_width(page_title) * 6 + 6;
    s.push_str(&format!(
        r##"<rect x="{}" y="11" width="28" height="15" rx="4" fill="{}"/>
           <text x="{}" y="21.5" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="9.5" fill="{}">{}</text>"##,
        pill_x,
        p.surface_alt,
        pill_x + 14,
        p.ink_soft,
        ctx.page.index_badge()
    ));

    if ctx.demo_mode {
        let dx = pill_x + 34;
        s.push_str(&format!(
            r##"<rect x="{}" y="11" width="32" height="15" rx="4" fill="none" stroke="{}" stroke-width="1"/>
               <text x="{}" y="21.5" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="9" fill="{}">演示</text>"##,
            dx,
            p.accent,
            dx + 16,
            p.accent
        ));
    }

    // Right side: USB / Wi-Fi link badge + Timestamp (LX04 is mains-powered, no battery icon!)
    let time_str = format!("{} 更新", format_hhmm(ctx.now_ts));
    s.push_str(&format!(
        r##"<text x="{right_x}" y="22.5" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="10.5" fill="{}">{}</text>"##,
        p.ink_muted,
        esc(&time_str)
    ));

    if connected {
        let link_label = match ctx.device.transport.as_deref() {
            Some("usb") => "USB",
            Some("wifi") => "Wi-Fi",
            _ => "LX04",
        };
        let lx = right_x - 102;
        s.push_str(&format!(
            r##"<rect x="{lx}" y="11.5" width="38" height="14" rx="4" fill="{alt}"/>
               <text x="{tx}" y="21.5" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="8.8" fill="{soft}">{link_label}</text>"##,
            tx = lx + 19,
            alt = p.surface_alt,
            soft = p.ink_soft
        ));
    }

    // Clean architectural header rule
    let rule_stroke = if ctx.theme == EInkTheme::BraunHardware {
        "1.4"
    } else {
        "1"
    };
    s.push_str(&format!(
        r##"<line x1="{margin}" y1="33" x2="{right_x}" y2="33" stroke="{}" stroke-width="{}"/>"##,
        p.line, rule_stroke
    ));
}

// ---------------------------------------------------------------------------
// Page 1: Overview (Agent Hero + Dynamic 0..3 Quota Deck)
// ---------------------------------------------------------------------------

fn draw_overview_page(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    draw_agent_hero_card(s, ctx, p, cw);
    draw_dynamic_quota_deck(s, ctx, p, cw);
}

fn select_primary_and_active_tasks(tasks: &[AgentTask]) -> (Vec<&AgentTask>, Option<&AgentTask>) {
    let active: Vec<&AgentTask> = tasks
        .iter()
        .filter(|t| matches!(t.status, AgentStatus::Working | AgentStatus::Waiting))
        .collect();

    // Priority: Waiting -> Working -> unacknowledged Done/Error (newest first) -> newest task.
    // An error the user already confirmed must not outrank newer finished work.
    let hero = tasks
        .iter()
        .find(|t| t.status == AgentStatus::Waiting)
        .or_else(|| tasks.iter().find(|t| t.status == AgentStatus::Working))
        .or_else(|| {
            tasks.iter().find(|t| {
                matches!(t.status, AgentStatus::Done | AgentStatus::Error) && !t.acknowledged
            })
        })
        .or_else(|| {
            tasks
                .iter()
                .find(|t| !(t.status == AgentStatus::Error && t.acknowledged))
        })
        .or_else(|| tasks.first());

    (active, hero)
}

fn draw_agent_hero_card(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    let tf = p.title_font;
    let (active_tasks, hero_opt) = select_primary_and_active_tasks(&ctx.tasks);
    let hero_status = hero_opt.map(|t| t.status).unwrap_or(AgentStatus::Idle);

    // Card frame: x=18, y=42, w=cw-36, h=110
    let (x, y, w, h) = (18, 42, cw - 36, 110);
    let inverted = hero_status == AgentStatus::Working;

    let card_fill = if inverted {
        "#191918"
    } else if hero_status == AgentStatus::Done && hero_opt.is_some_and(|t| !t.acknowledged) {
        "#FFFFFF"
    } else {
        p.surface
    };

    let (border_color, border_width) = match hero_status {
        AgentStatus::Working => ("#191918", "1.5"),
        AgentStatus::Done if hero_opt.is_some_and(|t| !t.acknowledged) => (p.accent_ok, "2.0"),
        AgentStatus::Waiting => (p.accent_alert, "2.2"),
        AgentStatus::Error => (p.accent_alert, "2.0"),
        _ => (p.line, "1.1"),
    };

    s.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{card_fill}" stroke="{border_color}" stroke-width="{border_width}"/>"##,
        r = p.radius
    ));

    // Signature left color strip on BraunHardware (Dieter Rams orange) or EditorialSwiss
    if ctx.theme == EInkTheme::BraunHardware {
        let strip = match hero_status {
            AgentStatus::Done => p.accent_ok,
            AgentStatus::Waiting | AgentStatus::Error => p.accent_alert,
            _ => p.accent,
        };
        s.push_str(&format!(
            r##"<rect x="{x}" y="{y}" width="5" height="{h}" rx="2" fill="{strip}"/>"##
        ));
    }

    let fg = if inverted { "#FAF9F5" } else { p.ink };
    let fg_sub = if inverted { "#D8D5CE" } else { p.ink_soft };
    let fg_muted = if inverted { "#A6A29A" } else { p.ink_muted };
    let headline_chars: usize = if cw >= 500 { 16 } else { 12 };
    let sub_chars: usize = if cw >= 500 { 26 } else { 18 };
    let content_x = x + 14;

    // Multi-agent parallel Working view (2+ active tasks)
    if active_tasks.len() > 1 {
        // Status pill
        s.push_str(&format!(
            r##"<rect x="{content_x}" y="53" width="112" height="19" rx="5" fill="{pill_bg}"/>
               <text x="{px}" y="66" text-anchor="middle" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="10" fill="{pill_fg}">● {n} AGENTS 运行中</text>"##,
            px = content_x + 56,
            pill_bg = p.accent,
            pill_fg = "#FFFFFF",
            n = active_tasks.len()
        ));

        for (idx, task) in active_tasks.iter().take(3).enumerate() {
            let row_y = 90 + idx as i32 * 20;
            let badge = if task.status == AgentStatus::Waiting {
                "!"
            } else {
                "▸"
            };
            let line = format!(
                "{} {} · {} ({})",
                badge,
                task.agent,
                truncate_cjk(&task.workspace, if cw >= 500 { 18 } else { 14 }),
                task.elapsed_display(ctx.now_ts)
            );
            s.push_str(&format!(
                r##"<text x="{content_x}" y="{row_y}" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="12.5" fill="{fg}">{}</text>"##,
                esc(&line)
            ));
        }
    } else if let Some(task) = hero_opt {
        // Single focused hero task
        match task.status {
            AgentStatus::Working => {
                let elapsed = task.elapsed_display(ctx.now_ts);
                s.push_str(&format!(
                    r##"<rect x="{content_x}" y="53" width="78" height="19" rx="5" fill="{accent}"/>
                       <text x="{px}" y="66" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="#FFFFFF">WORKING</text>
                       <text x="{tx}" y="66" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="11" fill="{fg_sub}">{} · 已运行 {}</text>"##,
                    esc(&task.agent),
                    esc(&elapsed),
                    accent = p.accent,
                    px = content_x + 39,
                    tx = content_x + 88
                ));
                let headline = truncate_cjk(&task.title, headline_chars);
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="99" font-family="{tf}" font-weight="700" font-size="19" fill="{fg}">{}</text>"##,
                    esc(&headline)
                ));
                let sub = if !task.detail.is_empty() {
                    format!("{} · {}", task.workspace, truncate_cjk(&task.detail, sub_chars))
                } else {
                    format!("项目目录：{}", truncate_cjk(&task.workspace, sub_chars))
                };
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="122" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="400" font-size="11.5" fill="{fg_muted}">{}</text>"##,
                    esc(&sub)
                ));
                // Subtle kinetic activity progress bar at bottom of dark hero card
                let seg_active = ctx.anim_frame % 6;
                for i in 0..6 {
                    let sx = content_x + i as i32 * 26;
                    let fill = if i == seg_active { p.accent } else { "#3D3B37" };
                    s.push_str(&format!(
                        r##"<rect x="{sx}" y="135" width="20" height="3.8" rx="1.9" fill="{fill}"/>"##
                    ));
                }
            }

            AgentStatus::Done => {
                let hhmm = task.finish_time_hhmm();
                let is_fresh = !task.acknowledged;
                let stamp_bg = if is_fresh { p.accent_ok } else { p.surface_alt };
                let stamp_fg = if is_fresh { "#FFFFFF" } else { p.ink };
                s.push_str(&format!(
                    r##"<rect x="{content_x}" y="53" width="118" height="21" rx="5" fill="{stamp_bg}"/>
                       <text x="{px}" y="67.5" text-anchor="middle" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="11" fill="{stamp_fg}">✓ 完成于 {hhmm}</text>
                       <text x="{tx}" y="67.5" font-family="JetBrains Mono" font-weight="700" font-size="11" fill="{fg_sub}">{}</text>"##,
                    esc(&task.agent),
                    px = content_x + 59,
                    tx = content_x + 128
                ));
                let headline = truncate_cjk(&task.title, headline_chars);
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="102" font-family="{tf}" font-weight="700" font-size="19" fill="{fg}">{}</text>"##,
                    esc(&headline)
                ));
                let cta = if is_fresh {
                    "任务已就绪 · 可回电脑分配下一项任务"
                } else {
                    "已阅 · 最近完成的 Coding Agent 任务"
                };
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="126" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{fg_muted}">{cta}</text>"##
                ));
                if is_fresh {
                    s.push_str(&format!(
                        r##"<text x="{content_x}" y="142" font-family="Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{fg_muted}">双击屏幕标记已读 · 左右滑动翻页</text>"##
                    ));
                }
            }

            AgentStatus::Waiting => {
                let hhmm = task.finish_time_hhmm();
                s.push_str(&format!(
                    r##"<rect x="{content_x}" y="53" width="104" height="21" rx="5" fill="{alert}"/>
                       <text x="{px}" y="67.5" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="11" fill="#FFFFFF">! 等待确认</text>
                       <text x="{tx}" y="67.5" font-family="JetBrains Mono" font-weight="500" font-size="11" fill="{fg_sub}">{} · {hhmm}</text>"##,
                    esc(&task.agent),
                    alert = p.accent_alert,
                    px = content_x + 52,
                    tx = content_x + 114
                ));
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="102" font-family="{tf}" font-weight="700" font-size="19" fill="{fg}">{}</text>"##,
                    esc(&truncate_cjk(&task.title, headline_chars))
                ));
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="128" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="{fg_sub}">请回到 {} 窗口审批或回复</text>"##,
                    esc(&task.agent)
                ));
            }

            AgentStatus::Error => {
                let hhmm = task.finish_time_hhmm();
                s.push_str(&format!(
                    r##"<rect x="{content_x}" y="53" width="118" height="20" rx="5" fill="{alert}"/>
                       <text x="{px}" y="67" text-anchor="middle" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="10.5" fill="#FFFFFF">× 异常中断 {hhmm}</text>
                       <text x="{tx}" y="67" font-family="JetBrains Mono" font-weight="700" font-size="11" fill="{fg_sub}">{}</text>"##,
                    esc(&task.agent),
                    alert = p.accent_alert,
                    px = content_x + 59,
                    tx = content_x + 128
                ));
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="102" font-family="{tf}" font-weight="700" font-size="19" fill="{fg}">{}</text>"##,
                    esc(&truncate_cjk(&task.title, headline_chars))
                ));
                let detail = if task.detail.is_empty() {
                    "任务执行中止，请检查终端日志"
                } else {
                    &task.detail
                };
                s.push_str(&format!(
                    r##"<text x="{content_x}" y="128" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{fg_muted}">{}</text>"##,
                    esc(&truncate_cjk(detail, sub_chars + 6))
                ));
            }

            AgentStatus::Idle => {
                draw_idle_hero_copy(s, content_x, fg, fg_muted, p);
            }
        }
    } else {
        draw_idle_hero_copy(s, content_x, fg, fg_muted, p);
    }

    // Right side: Animated Vector Desk Companion ("Mochi-Bot")
    let bot_x = x + w - 98;
    draw_desk_companion(s, bot_x, 52, hero_status, ctx.anim_frame, inverted, ctx.theme, p);
}

fn draw_idle_hero_copy(s: &mut String, content_x: i32, fg: &str, fg_muted: &str, p: &Palette) {
    let tf = p.title_font;
    s.push_str(&format!(
        r##"<rect x="{content_x}" y="54" width="76" height="19" rx="5" fill="{}"/>
           <text x="{px}" y="67" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{}">STANDBY</text>"##,
        p.surface_alt,
        p.ink_soft,
        px = content_x + 38
    ));
    s.push_str(&format!(
        r##"<text x="{content_x}" y="102" font-family="{tf}" font-weight="700" font-size="20" fill="{fg}">安静待命中</text>
           <text x="{content_x}" y="126" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{fg_muted}">启动 Codex / Antigravity / Claude 即自动点亮</text>"##
    ));
}

/// Crisp vector-illustrated geometric desk companion with 6-frame kinetic motion for Working state.
fn draw_desk_companion(
    s: &mut String,
    x: i32,
    y: i32,
    status: AgentStatus,
    frame: usize,
    inverted: bool,
    theme: EInkTheme,
    p: &Palette,
) {
    let phase = frame % 6;
    let stroke = if inverted { "#FAF9F5" } else { p.ink };
    let fill_body = if inverted { "#252422" } else { "#FFFFFF" };
    let accent = if inverted { p.accent } else { p.ink_muted };

    let (dx, dy) = if status == AgentStatus::Working {
        ([0, 1, 2, 1, 0, -1][phase], [0, -1, 0, 1, 0, -1][phase])
    } else {
        (0, 0)
    };

    let cx = x + 42 + dx;
    let cy = y + 40 + dy;

    s.push_str(&format!(r##"<g transform="translate({x},{y})">"##));

    // Soft halo circle behind companion on PaperZen / Swiss
    if theme != EInkTheme::BraunHardware {
        let halo_fill = if inverted { "#272522" } else { p.surface_alt };
        s.push_str(&format!(
            r##"<circle cx="42" cy="45" r="36" fill="{halo_fill}"/>"##
        ));
    }

    // Working kinetic orbital dots around the bot (subtle e-ink motion cue!)
    if status == AgentStatus::Working {
        for i in 0..6 {
            let angle = (i as f32) * std::f32::consts::TAU / 6.0 - std::f32::consts::FRAC_PI_2;
            let ox = 42.0 + angle.cos() * 38.0;
            let oy = 44.0 + angle.sin() * 36.0;
            let active = i == phase;
            let r = if active { "2.8" } else { "1.3" };
            let f = if active { stroke } else { accent };
            s.push_str(&format!(
                r##"<circle cx="{ox:.1}" cy="{oy:.1}" r="{r}" fill="{f}"/>"##
            ));
        }
    }

    // Little geometric ears / antennae
    let hx = 17 + dx;
    let hy = 15 + dy;
    s.push_str(&format!(
        r##"<path d="M{e1x} {ey} L{e1t} {et} L{e1r} {ey}" fill="{fill_body}" stroke="{stroke}" stroke-width="2.2" stroke-linejoin="round"/>
           <path d="M{e2x} {ey} L{e2t} {et} L{e2r} {ey}" fill="{fill_body}" stroke="{stroke}" stroke-width="2.2" stroke-linejoin="round"/>"##,
        e1x = hx + 6,
        e1t = hx + 11,
        e1r = hx + 18,
        e2x = hx + 32,
        e2t = hx + 39,
        e2r = hx + 44,
        ey = hy + 3,
        et = hy - 8
    ));

    // Rounded square TV/Robot head
    s.push_str(&format!(
        r##"<rect x="{hx}" y="{hy}" width="50" height="40" rx="11" fill="{fill_body}" stroke="{stroke}" stroke-width="2.4"/>"##
    ));

    // Inner visor screen subtle bezel
    let vx = hx + 6;
    let vy = hy + 7;
    s.push_str(&format!(
        r##"<rect x="{vx}" y="{vy}" width="38" height="26" rx="6" fill="none" stroke="{accent}" stroke-width="1"/>"##
    ));

    // Facial expressions by status
    match status {
        AgentStatus::Working => {
            let blink = phase == 3;
            let eye_y = vy + 11;
            if blink {
                s.push_str(&format!(
                    r##"<line x1="{lx1}" y1="{eye_y}" x2="{lx2}" y2="{eye_y}" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>
                       <line x1="{rx1}" y1="{eye_y}" x2="{rx2}" y2="{eye_y}" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>"##,
                    lx1 = vx + 8,
                    lx2 = vx + 15,
                    rx1 = vx + 23,
                    rx2 = vx + 30
                ));
            } else {
                s.push_str(&format!(
                    r##"<rect x="{lx}" y="{ey}" width="4.5" height="8" rx="2.2" fill="{stroke}"/>
                       <rect x="{rx}" y="{ey}" width="4.5" height="8" rx="2.2" fill="{stroke}"/>"##,
                    lx = vx + 9,
                    rx = vx + 24,
                    ey = vy + 7
                ));
            }
            // Focused tiny mouth
            s.push_str(&format!(
                r##"<line x1="{mx1}" y1="{my}" x2="{mx2}" y2="{my}" stroke="{stroke}" stroke-width="2" stroke-linecap="round"/>"##,
                mx1 = vx + 16,
                mx2 = vx + 22,
                my = vy + 20
            ));

            // Mini mechanical keyboard + alternating typing paws!
            let ky = hy + 46;
            s.push_str(&format!(
                r##"<rect x="14" y="{ky}" width="56" height="15" rx="4" fill="{fill_body}" stroke="{stroke}" stroke-width="2"/>
                   <line x1="21" y1="{k1}" x2="29" y2="{k1}" stroke="{accent}" stroke-width="1.6" stroke-linecap="round"/>
                   <line x1="33" y1="{k1}" x2="41" y2="{k1}" stroke="{accent}" stroke-width="1.6" stroke-linecap="round"/>
                   <line x1="45" y1="{k1}" x2="53" y2="{k1}" stroke="{accent}" stroke-width="1.6" stroke-linecap="round"/>
                   <line x1="57" y1="{k1}" x2="63" y2="{k1}" stroke="{accent}" stroke-width="1.6" stroke-linecap="round"/>
                   <line x1="26" y1="{k2}" x2="58" y2="{k2}" stroke="{accent}" stroke-width="1.6" stroke-linecap="round"/>"##,
                k1 = ky + 5,
                k2 = ky + 10
            ));
            let left_paw_y = if phase % 2 == 0 { ky - 3 } else { ky + 2 };
            let right_paw_y = if phase % 2 == 1 { ky - 3 } else { ky + 2 };
            s.push_str(&format!(
                r##"<circle cx="27" cy="{left_paw_y}" r="4.5" fill="{stroke}"/>
                   <circle cx="57" cy="{right_paw_y}" r="4.5" fill="{stroke}"/>"##
            ));
        }

        AgentStatus::Done => {
            // Joyful ^ ^ eyes + happy smile
            s.push_str(&format!(
                r##"<path d="M{l1} {ey} Q{lm} {et} {l2} {ey}" fill="none" stroke="{stroke}" stroke-width="2.4" stroke-linecap="round"/>
                   <path d="M{r1} {ey} Q{rm} {et} {r2} {ey}" fill="none" stroke="{stroke}" stroke-width="2.4" stroke-linecap="round"/>
                   <path d="M{m1} {my} Q{mm} {mb} {m2} {my}" fill="none" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>"##,
                l1 = vx + 7,
                lm = vx + 11,
                l2 = vx + 15,
                r1 = vx + 23,
                rm = vx + 27,
                r2 = vx + 31,
                ey = vy + 13,
                et = vy + 7,
                m1 = vx + 14,
                mm = vx + 19,
                m2 = vx + 24,
                my = vy + 18,
                mb = vy + 23
            ));
            // Raised cheering arms
            s.push_str(&format!(
                r##"<path d="M16 54 L6 42 M68 54 L78 42" stroke="{stroke}" stroke-width="2.8" stroke-linecap="round"/>"##
            ));
            // Crisp 4-point editorial sparkles
            for (sx, sy, sr) in [(8, 12, 5), (76, 10, 6), (78, 62, 4)] {
                s.push_str(&format!(
                    r##"<path d="M{sx} {t} L{sx} {b} M{l} {sy} L{r} {sy}" stroke="{stroke}" stroke-width="1.8" stroke-linecap="round"/>"##,
                    t = sy - sr,
                    b = sy + sr,
                    l = sx - sr,
                    r = sx + sr
                ));
            }
            // Ground shadow pill
            s.push_str(&format!(
                r##"<ellipse cx="42" cy="70" rx="22" ry="3.5" fill="{accent}" opacity="0.35"/>"##
            ));
        }

        AgentStatus::Waiting => {
            // Wide attentive eyes + 'o' mouth + crisp '?' badge
            s.push_str(&format!(
                r##"<circle cx="{lx}" cy="{ey}" r="3.4" fill="{stroke}"/>
                   <circle cx="{rx}" cy="{ey}" r="3.4" fill="{stroke}"/>
                   <circle cx="{mx}" cy="{my}" r="2.8" fill="none" stroke="{stroke}" stroke-width="2"/>
                   <circle cx="74" cy="12" r="10" fill="{stroke}"/>
                   <text x="74" y="16.5" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="13" fill="#FFFFFF">?</text>"##,
                lx = vx + 11,
                rx = vx + 27,
                ey = vy + 11,
                mx = vx + 19,
                my = vy + 20
            ));
            s.push_str(&format!(
                r##"<ellipse cx="42" cy="68" rx="20" ry="3" fill="{accent}" opacity="0.3"/>"##
            ));
        }

        AgentStatus::Error => {
            // X X eyes + wavy mouth + alert badge
            s.push_str(&format!(
                r##"<path d="M{l1} {t} L{l2} {b} M{l2} {t} L{l1} {b}" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>
                   <path d="M{r1} {t} L{r2} {b} M{r2} {t} L{r1} {b}" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>
                   <path d="M{m1} {my} Q{mm} {mt} {m2} {my}" fill="none" stroke="{stroke}" stroke-width="2" stroke-linecap="round"/>
                   <polygon points="74,2 84,20 64,20" fill="{stroke}"/>
                   <text x="74" y="17.5" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="11" fill="#FFFFFF">!</text>"##,
                l1 = vx + 8,
                l2 = vx + 14,
                r1 = vx + 24,
                r2 = vx + 30,
                t = vy + 8,
                b = vy + 14,
                m1 = vx + 14,
                mm = vx + 19,
                m2 = vx + 24,
                my = vy + 21,
                mt = vy + 17
            ));
        }

        AgentStatus::Idle => {
            // Serene sleeping eyes - - and soft zZ
            s.push_str(&format!(
                r##"<path d="M{l1} {ey} Q{lm} {eb} {l2} {ey}" fill="none" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>
                   <path d="M{r1} {ey} Q{rm} {eb} {r2} {ey}" fill="none" stroke="{stroke}" stroke-width="2.2" stroke-linecap="round"/>
                   <line x1="{m1}" y1="{my}" x2="{m2}" y2="{my}" stroke="{accent}" stroke-width="1.8" stroke-linecap="round"/>
                   <text x="69" y="14" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{accent}">z</text>
                   <text x="76" y="7" font-family="JetBrains Mono" font-weight="700" font-size="13" fill="{stroke}">Z</text>
                   <ellipse cx="42" cy="68" rx="22" ry="3" fill="{accent}" opacity="0.28"/>"##,
                l1 = vx + 8,
                lm = vx as f32 + 11.5,
                l2 = vx + 15,
                r1 = vx + 23,
                rm = vx as f32 + 26.5,
                r2 = vx + 30,
                ey = vy + 12,
                eb = vy + 15,
                m1 = vx + 17,
                m2 = vx + 21,
                my = vy + 20
            ));
        }
    }

    let _ = (cx, cy);
    s.push_str("</g>");
}

// ---------------------------------------------------------------------------
// Dynamic AI Quota Deck (y = 162..288, height = 126px)
// Automatically adapts to 0 / 1 / 2 / 3 active providers!
// ---------------------------------------------------------------------------

fn draw_dynamic_quota_deck(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    let active = &ctx.active_quotas;
    match active.len() {
        0 => draw_zen_focus_clock(s, ctx, p, cw),
        1 => draw_single_quota_showcase(s, &active[0], ctx, p, cw),
        2 => draw_dual_quota_cards(s, &active[0], &active[1], ctx, p, cw),
        _ => draw_triple_quota_grid(s, &active[..3], ctx, p, cw),
    }
}

/// 0 active quota providers: Calm Editorial Focus Clock + Latest Completion Recap
fn draw_zen_focus_clock(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    let (x, y, w, h) = (18, 162, cw - 36, 124);
    let div_x = x + (w * 52) / 100;
    let right_tx = div_x + 18;
    s.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
        r = p.radius,
        fill = p.surface,
        line = p.line
    ));

    let time_str = format_hhmm(ctx.now_ts);
    let date_str = format_date_cn(ctx.now_ts);

    s.push_str(&format!(
        r##"<text x="{lx}" y="232" font-family="JetBrains Mono" font-weight="700" font-size="48" letter-spacing="-1" fill="{ink}">{time_str}</text>
           <text x="{lx}" y="256" font-family="Noto Sans CJK SC" font-weight="500" font-size="12.5" fill="{soft}">{date_str}</text>"##,
        lx = x + 18,
        ink = p.ink,
        soft = p.ink_soft
    ));

    // Vertical divider
    s.push_str(&format!(
        r##"<line x1="{div_x}" y1="180" x2="{div_x}" y2="268" stroke="{}" stroke-width="1"/>"##,
        p.line
    ));

    // Right panel: Focus mode + last completed task
    s.push_str(&format!(
        r##"<text x="{right_tx}" y="194" font-family="JetBrains Mono" font-weight="700" font-size="9.5" letter-spacing="1" fill="{accent}">FOCUS MODE</text>"##,
        accent = p.accent
    ));

    if let Some(last_done) = ctx.tasks.iter().find(|t| t.status == AgentStatus::Done) {
        s.push_str(&format!(
            r##"<text x="{right_tx}" y="218" font-family="Noto Sans CJK SC" font-weight="700" font-size="13" fill="{ink}">上次完成 · {}</text>
               <text x="{right_tx}" y="240" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{soft}">{}</text>
               <text x="{right_tx}" y="262" font-family="JetBrains Mono" font-weight="500" font-size="10.5" fill="{muted}">{} · 耗时 {}</text>"##,
            last_done.finish_time_hhmm(),
            esc(&truncate_cjk(&last_done.title, if cw >= 500 { 14 } else { 11 })),
            esc(&last_done.agent),
            last_done.elapsed_display(ctx.now_ts),
            ink = p.ink,
            soft = p.ink_soft,
            muted = p.ink_muted
        ));
    } else {
        s.push_str(&format!(
            r##"<text x="{right_tx}" y="220" font-family="Noto Sans CJK SC" font-weight="700" font-size="13.5" fill="{ink}">专注时刻</text>
               <text x="{right_tx}" y="242" font-family="Noto Sans CJK SC" font-weight="400" font-size="11" fill="{soft}">已自动隐藏未登录的</text>
               <text x="{right_tx}" y="259" font-family="Noto Sans CJK SC" font-weight="400" font-size="11" fill="{soft}">AI 额度模块，保持极简</text>"##,
            ink = p.ink,
            soft = p.ink_soft
        ));
    }
}

/// 1 active provider: Full-detail architectural showcase card
fn draw_single_quota_showcase(s: &mut String, q: &ProviderQuota, ctx: &RenderContext, p: &Palette, cw: i32) {
    let (x, y, w, h) = (18, 162, cw - 36, 124);
    let lx = x + 16;
    let rx = x + w - 16;
    s.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
        r = p.radius,
        fill = p.surface,
        line = p.line
    ));

    let primary = q.primary.as_ref().or(q.secondary.as_ref());
    let pct = primary.map(|w| w.remaining_rounded()).unwrap_or(0);
    let win_label = primary.map(|w| w.label.as_str()).unwrap_or("额度");

    // Top row: Platform name + plan pill + big remaining %
    s.push_str(&format!(
        r##"<text x="{lx}" y="191" font-family="Noto Sans CJK SC" font-weight="700" font-size="17" fill="{ink}">{}</text>"##,
        esc(&q.name),
        ink = p.ink
    ));

    if let Some(plan) = &q.plan {
        let px = lx + 4 + display_width(&q.name) * 9 + 6;
        s.push_str(&format!(
            r##"<rect x="{px}" y="177" width="46" height="17" rx="4" fill="{alt}"/>
               <text x="{tx}" y="189" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="9.5" fill="{soft}">{}</text>"##,
            esc(&truncate_ascii(plan, 6)),
            tx = px + 23,
            alt = p.surface_alt,
            soft = p.ink_soft
        ));
    }

    s.push_str(&format!(
        r##"<text x="{rx}" y="196" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="28" fill="{ink}">{pct}%</text>"##,
        ink = p.ink
    ));

    // Primary precision progress bar
    draw_progress_bar(s, lx, 208, rx - lx, 13, pct, ctx.theme, p);

    // Primary reset countdown + label
    let reset_text = primary
        .and_then(|w| w.reset_countdown(ctx.now_ts))
        .unwrap_or_else(|| "实时剩余".into());
    s.push_str(&format!(
        r##"<text x="{lx}" y="238" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="10.5" fill="{soft}">{win_label} 窗口剩余</text>
           <text x="{rx}" y="238" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="10.5" fill="{muted}">{}</text>"##,
        esc(&reset_text),
        soft = p.ink_soft,
        muted = p.ink_muted
    ));

    // Secondary window (e.g. 7d weekly quota)
    if let Some(sec) = &q.secondary {
        let sec_pct = sec.remaining_rounded();
        let sec_reset = sec
            .reset_countdown(ctx.now_ts)
            .unwrap_or_default();
        s.push_str(&format!(
            r##"<line x1="{lx}" y1="249" x2="{rx}" y2="249" stroke="{line}" stroke-width="0.9"/>
               <text x="{lx}" y="269" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="11" fill="{soft}">{} {sec_pct}%</text>"##,
            esc(&sec.label),
            line = p.line,
            soft = p.ink_soft
        ));
        draw_progress_bar(s, lx + 86, 260, (rx - lx - 184).max(120), 8, sec_pct, ctx.theme, p);
        s.push_str(&format!(
            r##"<text x="{rx}" y="269" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="10" fill="{muted}">{}</text>"##,
            esc(&sec_reset),
            muted = p.ink_muted
        ));
    }
}

/// 2 active providers: Balanced Twin Architectural Cards side-by-side
fn draw_dual_quota_cards(
    s: &mut String,
    q1: &ProviderQuota,
    q2: &ProviderQuota,
    ctx: &RenderContext,
    p: &Palette,
    cw: i32,
) {
    let gap = 12;
    let total_w = cw - 36;
    let card_w = (total_w - gap) / 2;
    for (idx, q) in [q1, q2].iter().enumerate() {
        let x = 18 + idx as i32 * (card_w + gap);
        let (y, w, h) = (162, card_w, 124);

        s.push_str(&format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
            r = p.radius,
            fill = p.surface,
            line = p.line
        ));

        let primary = q.primary.as_ref().or(q.secondary.as_ref());
        let pct = primary.map(|win| win.remaining_rounded()).unwrap_or(0);
        let p_label = primary.map(|win| win.label.as_str()).unwrap_or("5h");

        // Header: Platform name + window tag
        s.push_str(&format!(
            r##"<text x="{tx}" y="185" font-family="Noto Sans CJK SC" font-weight="700" font-size="13.5" fill="{ink}">{}</text>
               <text x="{rx}" y="185" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{muted}">{}</text>"##,
            esc(&truncate_cjk(&q.name, if cw >= 500 { 13 } else { 10 })),
            esc(p_label),
            tx = x + 14,
            rx = x + w - 14,
            ink = p.ink,
            muted = p.ink_muted
        ));

        // Big tabular %
        s.push_str(&format!(
            r##"<text x="{tx}" y="220" font-family="JetBrains Mono" font-weight="700" font-size="27" fill="{ink}">{pct}%</text>"##,
            tx = x + 14,
            ink = p.ink
        ));

        // Reset countdown beside percentage
        if let Some(cd) = primary.and_then(|win| win.reset_countdown(ctx.now_ts)) {
            s.push_str(&format!(
                r##"<text x="{rx}" y="218" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                esc(&cd),
                rx = x + w - 14,
                muted = p.ink_muted
            ));
        }

        // Primary progress bar
        draw_progress_bar(s, x + 14, 230, w - 28, 9, pct, ctx.theme, p);

        // Secondary weekly bar + label
        if let Some(sec) = &q.secondary {
            let spct = sec.remaining_rounded();
            s.push_str(&format!(
                r##"<text x="{tx}" y="258" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="9.5" fill="{soft}">{}</text>
                   <text x="{rx}" y="258" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="9.5" fill="{soft}">{spct}%</text>"##,
                esc(&sec.label),
                tx = x + 14,
                rx = x + w - 14,
                soft = p.ink_soft
            ));
            draw_progress_bar(s, x + 14, 265, w - 28, 5, spct, ctx.theme, p);
        } else if let Some(note) = &q.extra_note {
            s.push_str(&format!(
                r##"<text x="{tx}" y="264" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="10" fill="{muted}">{}</text>"##,
                esc(&truncate_cjk(note, if cw >= 500 { 22 } else { 16 })),
                tx = x + 14,
                muted = p.ink_muted
            ));
        }
    }
}

/// 3 active providers: Precision 3-Row Compact Instrument Grid
fn draw_triple_quota_grid(
    s: &mut String,
    quotas: &[ProviderQuota],
    ctx: &RenderContext,
    p: &Palette,
    cw: i32,
) {
    let (x, y, w, h) = (18, 162, cw - 36, 126);
    let lx = x + 14;
    let rx = x + w - 14;
    let bar_x = if cw >= 500 { 164 } else { 132 };
    let bar_w = rx - bar_x - 66;
    s.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
        r = p.radius,
        fill = p.surface,
        line = p.line
    ));

    for (idx, q) in quotas.iter().take(3).enumerate() {
        let ry = y + idx as i32 * 42;
        if idx > 0 {
            s.push_str(&format!(
                r##"<line x1="{lx}" y1="{ry}" x2="{rx}" y2="{ry}" stroke="{line}" stroke-width="0.9"/>"##,
                line = p.line
            ));
        }

        let primary = q.primary.as_ref().or(q.secondary.as_ref());
        let pct = primary.map(|win| win.remaining_rounded()).unwrap_or(0);
        let reset = primary
            .and_then(|win| win.reset_countdown(ctx.now_ts))
            .unwrap_or_default();

        // Column 1: Name & optional 7d mini tag
        s.push_str(&format!(
            r##"<text x="{lx}" y="{t1}" font-family="Noto Sans CJK SC" font-weight="700" font-size="12.5" fill="{ink}">{}</text>"##,
            esc(&truncate_cjk(&q.name, if cw >= 500 { 13 } else { 11 })),
            t1 = ry + 19,
            ink = p.ink
        ));
        let sub_tag = if let Some(sec) = &q.secondary {
            format!("{} {}%", sec.label, sec.remaining_rounded())
        } else {
            q.plan.clone().unwrap_or_else(|| q.short_name.clone())
        };
        s.push_str(&format!(
            r##"<text x="{lx}" y="{t2}" font-family="JetBrains Mono" font-weight="500" font-size="9.5" fill="{muted}">{}</text>"##,
            esc(&sub_tag),
            t2 = ry + 34,
            muted = p.ink_muted
        ));

        // Column 2: Segmented precision bar
        draw_progress_bar(s, bar_x, ry + 12, bar_w, 10, pct, ctx.theme, p);
        if !reset.is_empty() {
            s.push_str(&format!(
                r##"<text x="{bar_x}" y="{t2}" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                esc(&reset),
                t2 = ry + 34,
                muted = p.ink_muted
            ));
        }

        // Column 3: Bold remaining percentage right-aligned
        s.push_str(&format!(
            r##"<text x="{rx}" y="{tp}" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="20" fill="{ink}">{pct}%</text>"##,
            tp = ry + 28,
            ink = p.ink
        ));
    }
}

/// High-contrast progress bar adapted to the chosen aesthetic theme with restrained color accents.
fn draw_progress_bar(
    s: &mut String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    percent: u8,
    theme: EInkTheme,
    p: &Palette,
) {
    let pct = percent.min(100) as f32 / 100.0;
    let bar_fill = if percent <= 18 {
        p.accent_alert
    } else if matches!(theme, EInkTheme::BraunHardware | EInkTheme::PaperZen) {
        p.accent
    } else {
        p.ink
    };
    match theme {
        EInkTheme::BraunHardware => {
            // Discrete Dieter Rams hardware meter (warm signal orange for active segments!)
            let segs = if w >= 220 { 26 } else if w >= 140 { 18 } else { 12 };
            let gap = 2;
            let seg_w = ((w - gap * (segs - 1)) as f32 / segs as f32).max(2.0);
            let filled = (pct * segs as f32).round() as i32;
            for i in 0..segs {
                let sx = x as f32 + i as f32 * (seg_w + gap as f32);
                let fill = if i < filled {
                    if i == filled - 1 { p.accent } else { p.ink }
                } else {
                    p.track
                };
                s.push_str(&format!(
                    r##"<rect x="{sx:.1}" y="{y}" width="{seg_w:.1}" height="{h}" rx="1" fill="{fill}"/>"##
                ));
            }
        }
        EInkTheme::EditorialSwiss => {
            let rx = (h / 2).min(4);
            let fill_w = ((w as f32) * pct).round() as i32;
            s.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{track}"/>"##,
                track = p.track
            ));
            if fill_w > 0 {
                s.push_str(&format!(
                    r##"<rect x="{x}" y="{y}" width="{fw}" height="{h}" rx="{rx}" fill="{bar_fill}"/>"##,
                    fw = fill_w.max(3)
                ));
            }
            for q in [25, 50, 75] {
                let tx = x + (w * q) / 100;
                let tick_color = if q <= percent as i32 { "#FFFFFF" } else { "#C5C0B6" };
                s.push_str(&format!(
                    r##"<line x1="{tx}" y1="{y1}" x2="{tx}" y2="{y2}" stroke="{tick_color}" stroke-width="1" opacity="0.65"/>"##,
                    y1 = y + 2,
                    y2 = y + h - 2
                ));
            }
        }
        EInkTheme::LabPanel => {
            let pitch = 5;
            let ticks = (w / pitch).max(4);
            let lit = (pct * ticks as f32).round() as i32;
            for i in 0..ticks {
                let tx = x + i * pitch;
                if i < lit {
                    s.push_str(&format!(
                        r##"<rect x="{tx}" y="{y}" width="3" height="{h}" fill="{bar_fill}"/>"##
                    ));
                } else {
                    s.push_str(&format!(
                        r##"<rect x="{tx}" y="{sy}" width="3" height="2" fill="{m}"/>"##,
                        sy = y + h - 2,
                        m = p.ink_muted
                    ));
                }
            }
        }
        EInkTheme::DotMatrix => {
            let pitch = (h + 2).clamp(6, 9);
            let bw = pitch - 2;
            let blocks = (w / pitch).max(4);
            let lit = (pct * blocks as f32).round() as i32;
            for i in 0..blocks {
                let bx = x + i * pitch;
                if i < lit {
                    s.push_str(&format!(
                        r##"<rect x="{bx}" y="{y}" width="{bw}" height="{h}" fill="{bar_fill}"/>"##
                    ));
                } else {
                    s.push_str(&format!(
                        r##"<rect x="{bxi}" y="{yi}" width="{bwi}" height="{hi}" fill="none" stroke="{ink}" stroke-width="1"/>"##,
                        bxi = bx as f32 + 0.5,
                        yi = y as f32 + 0.5,
                        bwi = bw - 1,
                        hi = h - 1,
                        ink = p.ink
                    ));
                }
            }
        }
        EInkTheme::Broadsheet => {
            let inner_w = ((w - 3) as f32 * pct).round() as i32;
            s.push_str(&format!(
                r##"<rect x="{xo}" y="{yo}" width="{wo}" height="{ho}" fill="none" stroke="{ink}" stroke-width="0.9"/>"##,
                xo = x as f32 + 0.5,
                yo = y as f32 + 0.5,
                wo = w - 1,
                ho = h - 1,
                ink = p.ink
            ));
            if inner_w > 0 {
                s.push_str(&format!(
                    r##"<rect x="{xi}" y="{yi}" width="{inner_w}" height="{hi}" fill="{bar_fill}"/>"##,
                    xi = x as f32 + 1.5,
                    yi = y as f32 + 1.5,
                    hi = (h - 3).max(1)
                ));
            }
        }
        EInkTheme::PaperZen
        | EInkTheme::InkKanban
        | EInkTheme::InkLanes
        | EInkTheme::InkRoster
        | EInkTheme::InkTiles
        | EInkTheme::ConsoleLanes
        | EInkTheme::ConsoleRoster
        | EInkTheme::CleanLanes
        | EInkTheme::CleanRoster
        | EInkTheme::Maison
        | EInkTheme::Noir
        | EInkTheme::Cover
        | EInkTheme::Studio
        | EInkTheme::GalleryLabel
        | EInkTheme::LockScreen
        | EInkTheme::LiveActivity
        | EInkTheme::EditorialLock
        | EInkTheme::Note
        | EInkTheme::FocusCard
        | EInkTheme::Lulu
        | EInkTheme::Doujie
        | EInkTheme::MochiCat
        | EInkTheme::Capybara
        | EInkTheme::Tamagotchi
        | EInkTheme::Rhythm
        | EInkTheme::Grid
        | EInkTheme::PoetryPage
        | EInkTheme::Almanac
        | EInkTheme::Terminal
        | EInkTheme::Receipt
        | EInkTheme::FlapBoard
        | EInkTheme::Metro
        | EInkTheme::Weather
        | EInkTheme::Glance
        | EInkTheme::MultiSession
        | EInkTheme::DailyRecap
        | EInkTheme::Workbook
        | EInkTheme::Couplet => {
            let rx = h / 2;
            let fill_w = ((w as f32) * pct).round() as i32;
            s.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{track}"/>"##,
                track = p.track
            ));
            if fill_w > 0 {
                s.push_str(&format!(
                    r##"<rect x="{x}" y="{y}" width="{fw}" height="{h}" rx="{rx}" fill="{bar_fill}"/>"##,
                    fw = fill_w.max(h)
                ));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Page 2: Agent Task Timeline (Recent 5 tasks with exact timestamps)
// ---------------------------------------------------------------------------

fn draw_timeline_page(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    let tf = p.title_font;
    let margin = 18;
    let right_x = cw - margin;
    let full_w = cw - margin * 2;
    let cx = cw / 2;
    s.push_str(&format!(
        r##"<text x="{margin}" y="57" font-family="{tf}" font-weight="700" font-size="15" fill="{ink}">Agent 任务时间线</text>
           <text x="{right_x}" y="57" text-anchor="end" font-family="JetBrains Mono" font-weight="500" font-size="10" fill="{muted}">RECENT ACTIVITY</text>"##,
        ink = p.ink,
        muted = p.ink_muted
    ));

    if ctx.tasks.is_empty() {
        s.push_str(&format!(
            r##"<rect x="{margin}" y="74" width="{full_w}" height="206" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>
               <text x="{cx}" y="168" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="16" fill="{ink}">暂无任务记录</text>
               <text x="{cx}" y="194" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="{muted}">当 Codex / Antigravity / Claude 开始工作时将自动记录</text>"##,
            r = p.radius,
            fill = p.surface,
            line = p.line,
            ink = p.ink,
            muted = p.ink_muted
        ));
        return;
    }

    // Continuous vertical timeline spine
    let count = ctx.tasks.len().min(5);
    let spine_end = 86 + (count.saturating_sub(1) as i32) * 44;
    if count > 1 {
        s.push_str(&format!(
            r##"<line x1="30" y1="88" x2="30" y2="{spine_end}" stroke="{line}" stroke-width="1.5"/>"##,
            line = p.line
        ));
    }

    let row_w = right_x - 46;
    let title_chars = if cw >= 500 { 24 } else { 18 };
    for (idx, task) in ctx.tasks.iter().take(5).enumerate() {
        let ry = 70 + idx as i32 * 44;
        let node_y = ry + 18;
        let is_active = matches!(task.status, AgentStatus::Working | AgentStatus::Waiting);

        // Timeline node glyph with restrained semantic color
        if is_active {
            let dot_col = if task.status == AgentStatus::Waiting { p.accent_alert } else { p.accent };
            s.push_str(&format!(
                r##"<circle cx="30" cy="{node_y}" r="6" fill="{dot_col}"/>
                   <circle cx="30" cy="{node_y}" r="2.2" fill="#FFFFFF"/>"##
            ));
        } else if task.status == AgentStatus::Done {
            s.push_str(&format!(
                r##"<circle cx="30" cy="{node_y}" r="5.5" fill="#FFFFFF" stroke="{ok}" stroke-width="1.8"/>
                   <path d="M27.5 {node_y} L29.5 {y2} L33 {y1}" fill="none" stroke="{ok}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
                ok = p.accent_ok,
                y1 = node_y - 2,
                y2 = node_y + 2
            ));
        } else {
            s.push_str(&format!(
                r##"<circle cx="30" cy="{node_y}" r="5.5" fill="{alt}" stroke="{soft}" stroke-width="1.4"/>"##,
                alt = p.surface_alt,
                soft = p.ink_soft
            ));
        }

        // Row card
        let row_fill = if idx == 0 && is_active { "#191918" } else { p.surface };
        let fg = if idx == 0 && is_active { "#FAF9F5" } else { p.ink };
        let fg_sub = if idx == 0 && is_active { "#CFCBC2" } else { p.ink_muted };

        s.push_str(&format!(
            r##"<rect x="46" y="{ry}" width="{row_w}" height="36" rx="{r}" fill="{row_fill}" stroke="{line}" stroke-width="0.9"/>"##,
            r = p.radius.min(8),
            line = if idx == 0 && is_active { "#191918" } else { p.line }
        ));

        s.push_str(&format!(
            r##"<text x="58" y="{t1}" font-family="Noto Sans CJK SC" font-weight="700" font-size="12.5" fill="{fg}">{}</text>
               <text x="58" y="{t2}" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{fg_sub}">{} · {} · {}</text>"##,
            esc(&truncate_cjk(&task.title, title_chars)),
            esc(&task.agent),
            task.status.zh_label(),
            task.elapsed_display(ctx.now_ts),
            t1 = ry + 16,
            t2 = ry + 30
        ));

        // Right-aligned exact time
        let time_label = if task.status == AgentStatus::Done {
            format!("完成 {}", task.finish_time_hhmm())
        } else {
            task.finish_time_hhmm()
        };
        s.push_str(&format!(
            r##"<text x="{tx}" y="{tm}" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="11" fill="{fg}">{}</text>"##,
            esc(&time_label),
            tx = right_x - 10,
            tm = ry + 22
        ));
    }
}

// ---------------------------------------------------------------------------
// Page 3: Quota Detail Breakdown (5h + 7d exact reset clocks)
// ---------------------------------------------------------------------------

fn draw_quota_detail_page(s: &mut String, ctx: &RenderContext, p: &Palette, cw: i32) {
    let tf = p.title_font;
    let margin = 18;
    let right_x = cw - margin;
    let full_w = cw - margin * 2;
    let cx = cw / 2;
    s.push_str(&format!(
        r##"<text x="{margin}" y="57" font-family="{tf}" font-weight="700" font-size="15" fill="{ink}">AI 额度与重置详情</text>
           <text x="{right_x}" y="57" text-anchor="end" font-family="JetBrains Mono" font-weight="500" font-size="10" fill="{muted}">QUOTA TELEMETRY</text>"##,
        ink = p.ink,
        muted = p.ink_muted
    ));

    if ctx.active_quotas.is_empty() {
        s.push_str(&format!(
            r##"<rect x="{margin}" y="74" width="{full_w}" height="206" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>
               <text x="{cx}" y="162" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="16" fill="{ink}">当前暂无活跃额度账号</text>
               <text x="{cx}" y="188" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="{muted}">未安装或未登录的平台已自动隐藏</text>
               <text x="{cx}" y="210" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{muted}">在 Mac 端伴侣应用中可查看探测详情</text>"##,
            r = p.radius,
            fill = p.surface,
            line = p.line,
            ink = p.ink,
            muted = p.ink_muted
        ));
        return;
    }

    let n = ctx.active_quotas.len().min(3);
    let card_h = match n {
        1 => 190,
        2 => 100,
        _ => 67,
    };
    let gap = 8;
    let inner_lx = margin + 12;
    let inner_rx = right_x - 12;

    for (idx, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let cy = 70 + idx as i32 * (card_h + gap);
        s.push_str(&format!(
            r##"<rect x="{margin}" y="{cy}" width="{full_w}" height="{card_h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
            r = p.radius.min(10),
            fill = p.surface,
            line = p.line
        ));

        let plan_tag = q
            .plan
            .as_deref()
            .map(|pl| format!(" · {pl}"))
            .unwrap_or_default();
        s.push_str(&format!(
            r##"<text x="{inner_lx}" y="{t}" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="13.5" fill="{ink}">{}{}</text>"##,
            esc(&q.name),
            esc(&plan_tag),
            t = cy + 21,
            ink = p.ink
        ));

        if n == 3 {
            let bar_x = inner_lx + 114;
            let bar_w = (inner_rx - bar_x - 84).max(110);
            if let Some(w1) = &q.primary {
                let pct1 = w1.remaining_rounded();
                let rst = w1.reset_clock().unwrap_or_else(|| w1.reset_countdown(ctx.now_ts).unwrap_or_default());
                s.push_str(&format!(
                    r##"<text x="{inner_lx}" y="{y1}" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{soft}">{} {pct1}%</text>"##,
                    esc(&truncate_ascii(&w1.label, 10)),
                    y1 = cy + 41,
                    soft = p.ink_soft
                ));
                draw_progress_bar(s, bar_x, cy + 33, bar_w, 8, pct1, ctx.theme, p);
                s.push_str(&format!(
                    r##"<text x="{inner_rx}" y="{y1}" text-anchor="end" font-family="JetBrains Mono" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                    esc(&rst),
                    y1 = cy + 41,
                    muted = p.ink_muted
                ));
            }
            if let Some(w2) = &q.secondary {
                let pct2 = w2.remaining_rounded();
                let rst = w2.reset_clock().unwrap_or_else(|| w2.reset_countdown(ctx.now_ts).unwrap_or_default());
                s.push_str(&format!(
                    r##"<text x="{inner_lx}" y="{y2}" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{soft}">{} {pct2}%</text>"##,
                    esc(&truncate_ascii(&w2.label, 10)),
                    y2 = cy + 58,
                    soft = p.ink_soft
                ));
                draw_progress_bar(s, bar_x, cy + 50, bar_w, 8, pct2, ctx.theme, p);
                s.push_str(&format!(
                    r##"<text x="{inner_rx}" y="{y2}" text-anchor="end" font-family="JetBrains Mono" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                    esc(&rst),
                    y2 = cy + 58,
                    muted = p.ink_muted
                ));
            }
        } else {
            let row_gap = if n == 1 { 56 } else { 32 };
            let base_y = if n == 1 { cy + 58 } else { cy + 47 };
            for (wi, win_opt) in [&q.primary, &q.secondary].iter().enumerate() {
                let Some(win) = win_opt else { continue };
                let wy = base_y + wi as i32 * row_gap;
                let pct = win.remaining_rounded();
                let clock = win
                    .reset_clock()
                    .map(|c| format!("重置 {}", c))
                    .or_else(|| win.reset_countdown(ctx.now_ts))
                    .unwrap_or_default();

                s.push_str(&format!(
                    r##"<text x="{inner_lx}" y="{wy}" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="12" fill="{ink}">{} · {pct}%</text>
                       <text x="{inner_rx}" y="{wy}" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="10.5" fill="{muted}">{}</text>"##,
                    esc(&win.label),
                    esc(&clock),
                    ink = p.ink,
                    muted = p.ink_muted
                ));
                draw_progress_bar(s, inner_lx, wy + 7, inner_rx - inner_lx, if n == 1 { 14 } else { 9 }, pct, ctx.theme, p);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Page 4: Museum-Grade Gift Unboxing Postcard (400x300)
// ---------------------------------------------------------------------------

fn build_gift_card_svg(cfg: &GiftCardConfig) -> String {
    let mut s = String::with_capacity(8_000);
    s.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">"##);
    s.push_str(r##"<rect x="0" y="0" width="400" height="300" fill="#FAF8F3"/>"##);

    // Optional uploaded photo in a clean gallery matte on the left side
    let has_photo = cfg
        .photo_base64
        .as_deref()
        .is_some_and(|b| !b.trim().is_empty());

    match cfg.frame {
        GiftCardFrame::MinimalStamp => {
            // Double stationery border + vintage vermilion postage stamp motif
            s.push_str(
                r##"<rect x="12" y="12" width="376" height="276" rx="4" fill="#FFFDF9" stroke="#1E1C1A" stroke-width="1.8"/>
                   <rect x="18" y="18" width="364" height="264" rx="2" fill="none" stroke="#D2C9BA" stroke-width="0.9"/>
                   <g transform="translate(324, 28)">
                     <rect x="0" y="0" width="46" height="54" rx="2" fill="#FFFFFF" stroke="#C0392B" stroke-width="1.2" stroke-dasharray="3 2"/>
                     <circle cx="23" cy="23" r="11" fill="none" stroke="#C0392B" stroke-width="1.2"/>
                     <text x="23" y="26.5" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="8" fill="#C0392B">LX04</text>
                     <text x="23" y="46" text-anchor="middle" font-family="JetBrains Mono" font-weight="500" font-size="6.5" fill="#8C6A5E">GIFT</text>
                   </g>"##,
            );
        }
        GiftCardFrame::BotanicalInk => {
            // Refined ink-wash frame with delicate sage-green botanical corner stems
            s.push_str(
                r##"<rect x="14" y="14" width="372" height="272" rx="14" fill="#FFFDF8" stroke="#4E7054" stroke-width="1.4"/>
                   <g stroke="#4E7054" stroke-width="1.4" fill="none" stroke-linecap="round">
                     <path d="M24 270 Q44 235 84 225"/>
                     <ellipse cx="48" cy="242" rx="10" ry="4.5" transform="rotate(-35 48 242)" fill="#DCE8DC"/>
                     <ellipse cx="66" cy="233" rx="9" ry="4" transform="rotate(-15 66 233)" fill="#DCE8DC"/>
                     <path d="M376 30 Q356 65 316 75"/>
                     <ellipse cx="352" cy="58" rx="10" ry="4.5" transform="rotate(-35 352 58)" fill="#DCE8DC"/>
                     <ellipse cx="334" cy="67" rx="9" ry="4" transform="rotate(-15 334 67)" fill="#DCE8DC"/>
                   </g>"##,
            );
        }
        // Newer frames are fully composed in `gifts::build`; never reached.
        GiftCardFrame::Exhibition
        | GiftCardFrame::RedEnvelope
        | GiftCardFrame::Christmas
        | GiftCardFrame::MaisonCard
        | GiftCardFrame::NoirCard
        | GiftCardFrame::BoardingPass
        | GiftCardFrame::WaxSeal
        | GiftCardFrame::PosterBold
        | GiftCardFrame::NightSky
        | GiftCardFrame::RibbonBox
        | GiftCardFrame::VerticalLetter => {}
        GiftCardFrame::TechBlueprint => {
            // Swiss Dieter Rams hardware spec postcard with Braun signal orange accent
            s.push_str(
                r##"<rect x="0" y="0" width="400" height="300" fill="#F3F1EB"/>
                   <rect x="14" y="14" width="372" height="272" fill="#FFFFFF" stroke="#1A1A18" stroke-width="1.6"/>
                   <rect x="14" y="14" width="372" height="4" fill="#E85D04"/>
                   <line x1="14" y1="46" x2="386" y2="46" stroke="#1A1A18" stroke-width="1.2"/>
                   <text x="26" y="34" font-family="JetBrains Mono" font-weight="700" font-size="10.5" fill="#1A1A18">XIAOAI LX04 // GIFT EDITION</text>
                   <text x="374" y="34" text-anchor="end" font-family="JetBrains Mono" font-weight="500" font-size="9.5" fill="#78746D">800×480 · IPS</text>"##,
            );
        }
    }

    if has_photo {
        let raw_b64 = cfg.photo_base64.as_deref().unwrap_or("");
        let data_uri = if raw_b64.starts_with("data:") {
            raw_b64.to_string()
        } else {
            format!("data:image/png;base64,{raw_b64}")
        };
        // Polaroid-style photo frame on left
        s.push_str(&format!(
            r##"<rect x="28" y="64" width="134" height="168" rx="4" fill="#FFFFFF" stroke="#1E1E1E" stroke-width="1.3"/>
               <image x="35" y="71" width="120" height="134" preserveAspectRatio="xMidYMid slice" href="{uri}"/>
               <text x="95" y="222" text-anchor="middle" font-family="JetBrains Mono" font-size="8.5" fill="#666666">MEMORY · NOTE4</text>"##,
            uri = esc(&data_uri)
        ));
    }

    let text_x = if has_photo { 180 } else { 36 };
    let title_y = if cfg.frame == GiftCardFrame::TechBlueprint {
        92
    } else {
        86
    };

    // Greeting Title
    s.push_str(&format!(
        r##"<text x="{text_x}" y="{title_y}" font-family="Noto Sans CJK SC" font-weight="700" font-size="22" fill="#0B0B0B">{}</text>
           <line x1="{text_x}" y1="{ly}" x2="{lx2}" y2="{ly}" stroke="#141414" stroke-width="2"/>"##,
        esc(&truncate_cjk(&cfg.title, if has_photo { 10 } else { 15 })),
        ly = title_y + 14,
        lx2 = text_x + 42
    ));

    // Multi-line heartfelt message
    let lines = kit::wrap(&cfg.message, 14.5, if has_photo { 192.0 } else { 324.0 }, 5);
    for (i, line) in lines.iter().enumerate() {
        let ly = title_y + 44 + i as i32 * 24;
        s.push_str(&format!(
            r##"<text x="{text_x}" y="{ly}" font-family="LXGW WenKai, Noto Sans CJK SC" font-weight="400" font-size="14.5" fill="#2A2A2A">{}</text>"##,
            esc(line)
        ));
    }

    // Signature footer
    s.push_str(&format!(
        r##"<text x="366" y="264" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="11.5" fill="#141414">{}</text>"##,
        esc(&truncate_cjk(&cfg.signature, 28))
    ));

    s.push_str("</svg>");
    s
}

// ---------------------------------------------------------------------------
// Text Utilities
// ---------------------------------------------------------------------------

fn esc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn display_width(s: &str) -> i32 {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

fn truncate_ascii(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}

fn truncate_cjk(s: &str, max_cjk_units: usize) -> String {
    let max_units = max_cjk_units * 2;
    let mut used = 0usize;
    let mut out = String::new();
    for ch in s.chars() {
        let w = if ch.is_ascii() { 1 } else { 2 };
        if used + w > max_units {
            out.push('…');
            break;
        }
        out.push(ch);
        used += w;
    }
    out
}

pub fn png_to_base64(png: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(png)
}

/// Optional post-processing filter for LX04 LCD display color preference.
pub fn apply_display_color_mode(png: &[u8], mode: DisplayColorMode) -> Result<Vec<u8>> {
    match mode {
        DisplayColorMode::VividColor => Ok(png.to_vec()),
        DisplayColorMode::WarmPaper => {
            let mut rgb = image::load_from_memory(png)
                .context("解码 PNG 失败")?
                .to_rgb8();
            for p in rgb.pixels_mut() {
                p[0] = (p[0] as f32 * 1.0).min(255.0) as u8;
                p[1] = (p[1] as f32 * 0.96).min(255.0) as u8;
                p[2] = (p[2] as f32 * 0.87).min(255.0) as u8;
            }
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(rgb)
                .write_to(&mut out, image::ImageFormat::Png)
                .context("编码暖纸 PNG 失败")?;
            Ok(out.into_inner())
        }
        DisplayColorMode::EInkMono => {
            let gray = image::load_from_memory(png)
                .context("解码 PNG 失败")?
                .to_luma8();
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageLuma8(gray)
                .write_to(&mut out, image::ImageFormat::Png)
                .context("编码灰阶 PNG 失败")?;
            Ok(out.into_inner())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DeviceState, QuotaWindow};

    #[test]
    fn renders_valid_800x480_png_for_all_pages_and_themes() {
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        let now = 1_795_876_200;

        for theme in EInkTheme::ALL {
            for page in [
                PageKind::Overview,
                PageKind::Timeline,
                PageKind::QuotaDetail,
                PageKind::GiftCard,
            ] {
                let ctx = RenderContext {
                    page,
                    theme,
                    anim_frame: 2,
                    now_ts: now,
                    device: DeviceState {
                        status: DeviceLinkStatus::Connected,
                        transport: Some("wifi".into()),
                        ..Default::default()
                    },
                    tasks: vec![AgentTask {
                        id: "t1".into(),
                        agent: "Codex".into(),
                        workspace: "ai_display".into(),
                        title: "重构 800x480 彩屏渲染与动效".into(),
                        detail: "cargo test".into(),
                        status: AgentStatus::Working,
                        started_at: now - 180,
                        updated_at: now,
                        finished_at: None,
                        acknowledged: false,
                        pid: None,
                        source: "hook".into(),
                        ..Default::default()
                    }],
                    active_quotas: vec![ProviderQuota {
                        id: "codex".into(),
                        name: "Codex".into(),
                        short_name: "CDX".into(),
                        active: true,
                        installed: true,
                        logged_in: true,
                        plan: Some("PLUS".into()),
                        primary: Some(QuotaWindow {
                            label: "5h".into(),
                            remaining_percent: 82.0,
                            resets_at: Some(now + 7800),
                        }),
                        secondary: Some(QuotaWindow {
                            label: "7d".into(),
                            remaining_percent: 64.0,
                            resets_at: Some(now + 86400 * 4),
                        }),
                        extra_note: None,
                        updated_at: now,
                        status_reason: "test".into(),
                    }],
                    gift_card: GiftCardConfig::default(),
                    demo_mode: false,
                };

                if page == PageKind::GiftCard && theme == EInkTheme::Lulu {
                    for frame in GiftCardFrame::ALL {
                        let mut c = ctx.clone();
                        c.gift_card.frame = frame;
                        let png = renderer.render_png(&c).unwrap();
                        let img = image::load_from_memory(&png).unwrap();
                        assert_eq!((img.width(), img.height()), (800, 480));
                    }
                } else {
                    let png = renderer.render_png(&ctx).unwrap();
                    let img = image::load_from_memory(&png).unwrap();
                    assert_eq!((img.width(), img.height()), (800, 480));
                }
            }
        }
    }
}
