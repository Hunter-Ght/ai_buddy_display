use anyhow::{Context, Result};
use base64::Engine as _;
use resvg::tiny_skia::Pixmap;
use resvg::usvg::{fontdb, Options, Tree};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::models::{
    format_date_cn, format_hhmm, AgentStatus, AgentTask, DeviceLinkStatus, EInkTheme,
    GiftCardConfig, GiftCardFrame, PageKind, ProviderQuota, RenderContext,
};

mod apple;
mod mascot;
mod tamagotchi;
mod artsy;
pub mod gallery;
mod gifts;
mod kit;
mod maison;
mod modern;
mod themes;

pub const CANVAS_W: u32 = 400;
pub const CANVAS_H: u32 = 300;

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
        self.rasterize_svg(&svg)
    }

    pub fn rasterize_svg(&self, svg: &str) -> Result<Vec<u8>> {
        let mut opt = Options::default();
        opt.fontdb = self.fontdb.clone();
        opt.font_family = "Noto Sans CJK SC".into();

        let tree = Tree::from_str(svg, &opt).context("SVG 解析失败")?;
        let mut pixmap = Pixmap::new(CANVAS_W, CANVAS_H).context("创建 400x300 画布失败")?;
        pixmap.fill(resvg::tiny_skia::Color::WHITE);
        resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pixmap.as_mut());
        pixmap.encode_png().context("PNG 编码失败")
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
    radius: u32,
    /// Family used for headlines (hero titles, page titles).
    title_font: &'static str,
}

fn theme_palette(theme: EInkTheme) -> Palette {
    match theme {
        // Literary themes draw every page themselves; this palette only backs fallbacks.
        EInkTheme::Maison
        | EInkTheme::Noir
        | EInkTheme::Cover
        | EInkTheme::Studio
        | EInkTheme::GalleryLabel
        | EInkTheme::LockScreen
        | EInkTheme::LiveActivity
        | EInkTheme::EditorialLock
        | EInkTheme::Note
        | EInkTheme::Lulu
        | EInkTheme::Doujie
        | EInkTheme::MochiCat
        | EInkTheme::Capybara
        | EInkTheme::Tamagotchi
        | EInkTheme::Rhythm
        | EInkTheme::Grid
        | EInkTheme::PoetryPage
        | EInkTheme::Almanac => Palette {
            bg: "#FFFFFF",
            surface: "#FFFFFF",
            surface_alt: "#EFEFEF",
            ink: "#161616",
            ink_soft: "#444444",
            ink_muted: "#7A7A7A",
            line: "#D2D2D2",
            track: "#E2E2E2",
            radius: 0,
            title_font: "Noto Serif SC, Noto Sans CJK SC",
        },
        EInkTheme::EditorialSwiss => Palette {
            bg: "#FFFFFF",
            surface: "#F2F2F2",
            surface_alt: "#E8E8E8",
            ink: "#0B0B0B",
            ink_soft: "#3A3A3A",
            ink_muted: "#6E6E6E",
            line: "#D4D4D4",
            track: "#DCDCDC",
            radius: 10,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::BraunHardware => Palette {
            bg: "#F7F7F7",
            surface: "#FFFFFF",
            surface_alt: "#EAEAEA",
            ink: "#0A0A0A",
            ink_soft: "#333333",
            ink_muted: "#666666",
            line: "#BDBDBD",
            track: "#D8D8D8",
            radius: 4,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::PaperZen => Palette {
            bg: "#FAFAFA",
            surface: "#F1F1F1",
            surface_alt: "#E7E7E7",
            ink: "#161616",
            ink_soft: "#444444",
            ink_muted: "#747474",
            line: "#D8D8D8",
            track: "#DFDFDF",
            radius: 14,
            // Brush-like Kai headlines suit the stationery mood better than a grotesk.
            title_font: "LXGW WenKai, Noto Sans CJK SC",
        },
        EInkTheme::LabPanel => Palette {
            bg: "#FFFFFF",
            surface: "#F3F3F3",
            surface_alt: "#E4E4E4",
            ink: "#0A0A0A",
            ink_soft: "#333333",
            ink_muted: "#6F6F6F",
            line: "#CFCFCF",
            track: "#DDDDDD",
            radius: 2,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::DotMatrix => Palette {
            bg: "#FFFFFF",
            surface: "#FFFFFF",
            surface_alt: "#E2E2E2",
            ink: "#000000",
            ink_soft: "#1E1E1E",
            ink_muted: "#4A4A4A",
            line: "#111111",
            track: "#D0D0D0",
            radius: 0,
            title_font: "Noto Sans CJK SC",
        },
        EInkTheme::Broadsheet => Palette {
            bg: "#FFFFFF",
            surface: "#FFFFFF",
            surface_alt: "#ECECEC",
            ink: "#111111",
            ink_soft: "#383838",
            ink_muted: "#686868",
            line: "#B8B8B8",
            track: "#E2E2E2",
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

    // Literary / luxury themes own every page (overview, journal, allowance).
    if let Some(svg) = mascot::render(ctx)
        .or_else(|| tamagotchi::render(ctx))
        .or_else(|| apple::render(ctx))
        .or_else(|| modern::render(ctx))
        .or_else(|| maison::render(ctx))
        .or_else(|| artsy::render(ctx))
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
    let mut s = String::with_capacity(12_000);
    s.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">"##
    ));
    s.push_str(&format!(
        r##"<rect x="0" y="0" width="400" height="300" fill="{}"/>"##,
        p.bg
    ));

    // Theme-specific subtle architectural backdrop details
    match ctx.theme {
        EInkTheme::BraunHardware => {
            // Precision corner registration marks
            s.push_str(
                r##"<g stroke="#B8B8B8" stroke-width="1" fill="none">
                    <path d="M6 12 V6 H12 M388 6 H394 V12 M6 288 V294 H12 M388 294 H394 V288"/>
                   </g>"##,
            );
        }
        EInkTheme::PaperZen => {
            // Delicate stationery inner hairline border
            s.push_str(
                r##"<rect x="6" y="6" width="388" height="288" rx="12" fill="none" stroke="#E2E2E2" stroke-width="1"/>"##,
            );
        }
        _ => {}
    }

    draw_top_bar(&mut s, ctx, &p);

    match ctx.page {
        PageKind::Overview => draw_overview_page(&mut s, ctx, &p),
        PageKind::Timeline => draw_timeline_page(&mut s, ctx, &p),
        PageKind::QuotaDetail => draw_quota_detail_page(&mut s, ctx, &p),
        PageKind::Gallery | PageKind::GiftCard => {}
    }

    s.push_str("</svg>");
    s
}

// ---------------------------------------------------------------------------
// Top Telemetry Bar (y = 0..34)
// ---------------------------------------------------------------------------

fn draw_top_bar(s: &mut String, ctx: &RenderContext, p: &Palette) {
    let connected = ctx.device.status == DeviceLinkStatus::Connected;

    // Left: connection glyph + page label + page index
    if connected {
        s.push_str(&format!(
            r##"<circle cx="20" cy="19" r="3.6" fill="{}"/>"##,
            p.ink
        ));
    } else {
        s.push_str(&format!(
            r##"<circle cx="20" cy="19" r="3.2" fill="none" stroke="{}" stroke-width="1.5"/>"##,
            p.ink_muted
        ));
    }

    let page_title = ctx.page.label();
    s.push_str(&format!(
        r##"<text x="29" y="23" font-family="Noto Sans CJK SC" font-weight="700" font-size="11.5" fill="{}">{}</text>"##,
        p.ink,
        esc(page_title)
    ));

    // Page indicator pill (e.g. 1/3)
    let pill_x = 34 + display_width(page_title) * 6 + 6;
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
            p.ink_soft,
            dx + 16,
            p.ink_soft
        ));
    }

    // Right side: Battery (if known) + Timestamp
    let time_str = format!("{} 更新", format_hhmm(ctx.now_ts));
    s.push_str(&format!(
        r##"<text x="384" y="22.5" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="10.5" fill="{}">{}</text>"##,
        p.ink_muted,
        esc(&time_str)
    ));

    if let Some(batt) = ctx.device.battery_percent {
        let bx = 286;
        let fill_w = ((batt.min(100) as f32 / 100.0) * 14.0).round() as u32;
        s.push_str(&format!(
            r##"<rect x="{bx}" y="13.5" width="18" height="10" rx="2" fill="none" stroke="{ink}" stroke-width="1.2"/>
               <rect x="{tip}" y="16" width="2" height="5" rx="0.8" fill="{ink}"/>
               <rect x="{fx}" y="15.5" width="{fill_w}" height="6" rx="1" fill="{ink}"/>
               <text x="{tx}" y="22.5" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{ink_soft}">{batt}%</text>"##,
            bx = bx,
            tip = bx + 19,
            fx = bx + 2,
            fill_w = fill_w.max(1),
            tx = bx - 4,
            ink = p.ink,
            ink_soft = p.ink_soft,
            batt = batt
        ));
    }

    // Clean architectural header rule
    let rule_stroke = if ctx.theme == EInkTheme::BraunHardware {
        "1.4"
    } else {
        "1"
    };
    s.push_str(&format!(
        r##"<line x1="16" y1="33" x2="384" y2="33" stroke="{}" stroke-width="{}"/>"##,
        p.line, rule_stroke
    ));
}

// ---------------------------------------------------------------------------
// Page 1: Overview (Agent Hero + Dynamic 0..3 Quota Deck)
// ---------------------------------------------------------------------------

fn draw_overview_page(s: &mut String, ctx: &RenderContext, p: &Palette) {
    draw_agent_hero_card(s, ctx, p);
    draw_dynamic_quota_deck(s, ctx, p);
}

fn select_primary_and_active_tasks(tasks: &[AgentTask]) -> (Vec<&AgentTask>, Option<&AgentTask>) {
    let active: Vec<&AgentTask> = tasks
        .iter()
        .filter(|t| matches!(t.status, AgentStatus::Working | AgentStatus::Waiting))
        .collect();

    // Priority: Waiting -> Working -> Unacknowledged Done -> Latest Error -> Latest Done
    let hero = tasks
        .iter()
        .find(|t| t.status == AgentStatus::Waiting)
        .or_else(|| tasks.iter().find(|t| t.status == AgentStatus::Working))
        .or_else(|| tasks.iter().find(|t| t.status == AgentStatus::Done && !t.acknowledged))
        .or_else(|| tasks.iter().find(|t| t.status == AgentStatus::Error))
        .or_else(|| tasks.first());

    (active, hero)
}

fn draw_agent_hero_card(s: &mut String, ctx: &RenderContext, p: &Palette) {
    let tf = p.title_font;
    let (active_tasks, hero_opt) = select_primary_and_active_tasks(&ctx.tasks);
    let hero_status = hero_opt.map(|t| t.status).unwrap_or(AgentStatus::Idle);

    // Card frame: x=16, y=42, w=368, h=110
    let (x, y, w, h) = (16, 42, 368, 110);
    let inverted = hero_status == AgentStatus::Working;

    let card_fill = if inverted {
        "#121212"
    } else if hero_status == AgentStatus::Done && hero_opt.is_some_and(|t| !t.acknowledged) {
        "#FFFFFF"
    } else {
        p.surface
    };

    let (border_color, border_width) = match hero_status {
        AgentStatus::Working => ("#121212", "1.5"),
        AgentStatus::Done if hero_opt.is_some_and(|t| !t.acknowledged) => ("#0A0A0A", "2.4"),
        AgentStatus::Waiting => ("#111111", "2.0"),
        AgentStatus::Error => ("#111111", "1.8"),
        _ => (p.line, "1.1"),
    };

    s.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{card_fill}" stroke="{border_color}" stroke-width="{border_width}"/>"##,
        r = p.radius
    ));

    // Left accent strip on Braun theme when non-inverted
    if ctx.theme == EInkTheme::BraunHardware && !inverted {
        s.push_str(&format!(
            r##"<rect x="{x}" y="{y}" width="5" height="{h}" rx="2" fill="{}"/>"##,
            p.ink
        ));
    }

    let fg = if inverted { "#FFFFFF" } else { p.ink };
    let fg_sub = if inverted { "#D6D6D6" } else { p.ink_soft };
    let fg_muted = if inverted { "#AAAAAA" } else { p.ink_muted };

    // Multi-agent parallel Working view (2+ active tasks)
    if active_tasks.len() > 1 {
        // Status pill
        s.push_str(&format!(
            r##"<rect x="28" y="53" width="108" height="19" rx="5" fill="{pill_bg}"/>
               <text x="82" y="66" text-anchor="middle" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="10" fill="{pill_fg}">● {n} AGENTS 运行中</text>"##,
            pill_bg = if inverted { "#FFFFFF" } else { "#111111" },
            pill_fg = if inverted { "#111111" } else { "#FFFFFF" },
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
                truncate_cjk(&task.workspace, 14),
                task.elapsed_display(ctx.now_ts)
            );
            s.push_str(&format!(
                r##"<text x="28" y="{row_y}" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="12.5" fill="{fg}">{}</text>"##,
                esc(&line)
            ));
        }
    } else if let Some(task) = hero_opt {
        // Single focused hero task
        match task.status {
            AgentStatus::Working => {
                let elapsed = task.elapsed_display(ctx.now_ts);
                s.push_str(&format!(
                    r##"<rect x="28" y="53" width="76" height="19" rx="5" fill="#FFFFFF"/>
                       <text x="66" y="66" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="#111111">WORKING</text>
                       <text x="112" y="66" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="11" fill="{fg_sub}">{} · 已运行 {}</text>"##,
                    esc(&task.agent),
                    esc(&elapsed)
                ));
                let headline = truncate_cjk(&task.title, 12);
                s.push_str(&format!(
                    r##"<text x="28" y="99" font-family="{tf}" font-weight="700" font-size="18.5" fill="{fg}">{}</text>"##,
                    esc(&headline)
                ));
                let sub = if !task.detail.is_empty() {
                    format!("{} · {}", task.workspace, truncate_cjk(&task.detail, 18))
                } else {
                    format!("项目目录：{}", truncate_cjk(&task.workspace, 20))
                };
                s.push_str(&format!(
                    r##"<text x="28" y="122" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="400" font-size="11.5" fill="{fg_muted}">{}</text>"##,
                    esc(&sub)
                ));
                // Subtle kinetic activity progress bar at bottom of dark hero card
                let seg_active = ctx.anim_frame % 6;
                for i in 0..6 {
                    let sx = 28 + i * 24;
                    let fill = if i == seg_active { "#FFFFFF" } else { "#444444" };
                    s.push_str(&format!(
                        r##"<rect x="{sx}" y="135" width="18" height="3.5" rx="1.7" fill="{fill}"/>"##
                    ));
                }
            }

            AgentStatus::Done => {
                let hhmm = task.finish_time_hhmm();
                let is_fresh = !task.acknowledged;
                // Bold completion stamp!
                let stamp_bg = if is_fresh { "#0A0A0A" } else { p.surface_alt };
                let stamp_fg = if is_fresh { "#FFFFFF" } else { p.ink };
                s.push_str(&format!(
                    r##"<rect x="28" y="53" width="118" height="21" rx="5" fill="{stamp_bg}"/>
                       <text x="87" y="67.5" text-anchor="middle" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="11" fill="{stamp_fg}">✓ 完成于 {hhmm}</text>
                       <text x="154" y="67.5" font-family="JetBrains Mono" font-weight="700" font-size="11" fill="{fg_sub}">{}</text>"##,
                    esc(&task.agent)
                ));
                let headline = truncate_cjk(&task.title, 12);
                s.push_str(&format!(
                    r##"<text x="28" y="102" font-family="{tf}" font-weight="700" font-size="18.5" fill="{fg}">{}</text>"##,
                    esc(&headline)
                ));
                let cta = if is_fresh {
                    "任务已就绪 · 可回电脑分配下一项任务"
                } else {
                    "已阅 · 最近完成的 Coding Agent 任务"
                };
                s.push_str(&format!(
                    r##"<text x="28" y="126" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{fg_muted}">{cta}</text>"##
                ));
                // Subtle hint for front confirm button
                if is_fresh {
                    s.push_str(&format!(
                        r##"<text x="28" y="142" font-family="Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{fg_muted}">按正面确认键标记已读并刷新额度</text>"##
                    ));
                }
            }

            AgentStatus::Waiting => {
                let hhmm = task.finish_time_hhmm();
                s.push_str(&format!(
                    r##"<rect x="28" y="53" width="102" height="21" rx="5" fill="{ink}"/>
                       <text x="79" y="67.5" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="11" fill="#FFFFFF">! 等待确认</text>
                       <text x="138" y="67.5" font-family="JetBrains Mono" font-weight="500" font-size="11" fill="{fg_sub}">{} · {hhmm}</text>"##,
                    esc(&task.agent),
                    ink = p.ink
                ));
                s.push_str(&format!(
                    r##"<text x="28" y="102" font-family="{tf}" font-weight="700" font-size="18.5" fill="{fg}">{}</text>"##,
                    esc(&truncate_cjk(&task.title, 13))
                ));
                s.push_str(&format!(
                    r##"<text x="28" y="128" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="{fg_sub}">请回到 {} 窗口审批或回复</text>"##,
                    esc(&task.agent)
                ));
            }

            AgentStatus::Error => {
                let hhmm = task.finish_time_hhmm();
                s.push_str(&format!(
                    r##"<rect x="28" y="53" width="114" height="20" rx="5" fill="{ink}"/>
                       <text x="85" y="67" text-anchor="middle" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="10.5" fill="#FFFFFF">× 异常中断 {hhmm}</text>
                       <text x="150" y="67" font-family="JetBrains Mono" font-weight="700" font-size="11" fill="{fg_sub}">{}</text>"##,
                    esc(&task.agent),
                    ink = p.ink
                ));
                s.push_str(&format!(
                    r##"<text x="28" y="102" font-family="{tf}" font-weight="700" font-size="18.5" fill="{fg}">{}</text>"##,
                    esc(&truncate_cjk(&task.title, 13))
                ));
                let detail = if task.detail.is_empty() {
                    "任务执行中止，请检查终端日志"
                } else {
                    &task.detail
                };
                s.push_str(&format!(
                    r##"<text x="28" y="128" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{fg_muted}">{}</text>"##,
                    esc(&truncate_cjk(detail, 26))
                ));
            }

            AgentStatus::Idle => {
                draw_idle_hero_copy(s, fg, fg_muted, p);
            }
        }
    } else {
        draw_idle_hero_copy(s, fg, fg_muted, p);
    }

    // Right side: Animated Vector Desk Companion ("Mochi-Bot")
    draw_desk_companion(s, 290, 52, hero_status, ctx.anim_frame, inverted, ctx.theme);
}

fn draw_idle_hero_copy(s: &mut String, fg: &str, fg_muted: &str, p: &Palette) {
    let tf = p.title_font;
    s.push_str(&format!(
        r##"<rect x="28" y="54" width="76" height="19" rx="5" fill="{}"/>
           <text x="66" y="67" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{}">STANDBY</text>"##,
        p.surface_alt, p.ink_soft
    ));
    s.push_str(&format!(
        r##"<text x="28" y="102" font-family="{tf}" font-weight="700" font-size="20" fill="{fg}">安静待命中</text>
           <text x="28" y="126" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{fg_muted}">启动 Codex / Antigravity / Claude 即自动点亮</text>"##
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
) {
    let phase = frame % 6;
    let stroke = if inverted { "#FFFFFF" } else { "#141414" };
    let fill_body = if inverted { "#1E1E1E" } else { "#FFFFFF" };
    let accent = if inverted { "#CCCCCC" } else { "#777777" };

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
        let halo_fill = if inverted { "#222222" } else { "#E6E6E6" };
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

fn draw_dynamic_quota_deck(s: &mut String, ctx: &RenderContext, p: &Palette) {
    let active = &ctx.active_quotas;
    match active.len() {
        0 => draw_zen_focus_clock(s, ctx, p),
        1 => draw_single_quota_showcase(s, &active[0], ctx, p),
        2 => draw_dual_quota_cards(s, &active[0], &active[1], ctx, p),
        _ => draw_triple_quota_grid(s, &active[..3], ctx, p),
    }
}

/// 0 active quota providers: Calm Editorial Focus Clock + Latest Completion Recap
fn draw_zen_focus_clock(s: &mut String, ctx: &RenderContext, p: &Palette) {
    let (x, y, w, h) = (16, 162, 368, 124);
    s.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
        r = p.radius,
        fill = p.surface,
        line = p.line
    ));

    let time_str = format_hhmm(ctx.now_ts);
    let date_str = format_date_cn(ctx.now_ts);

    s.push_str(&format!(
        r##"<text x="34" y="232" font-family="JetBrains Mono" font-weight="700" font-size="48" letter-spacing="-1" fill="{ink}">{time_str}</text>
           <text x="34" y="256" font-family="Noto Sans CJK SC" font-weight="500" font-size="12.5" fill="{soft}">{date_str}</text>"##,
        ink = p.ink,
        soft = p.ink_soft
    ));

    // Vertical divider
    s.push_str(&format!(
        r##"<line x1="204" y1="180" x2="204" y2="268" stroke="{}" stroke-width="1"/>"##,
        p.line
    ));

    // Right panel: Focus mode + last completed task
    s.push_str(&format!(
        r##"<text x="220" y="194" font-family="JetBrains Mono" font-weight="700" font-size="9.5" letter-spacing="1" fill="{muted}">FOCUS MODE</text>"##,
        muted = p.ink_muted
    ));

    if let Some(last_done) = ctx.tasks.iter().find(|t| t.status == AgentStatus::Done) {
        s.push_str(&format!(
            r##"<text x="220" y="218" font-family="Noto Sans CJK SC" font-weight="700" font-size="13" fill="{ink}">上次完成 · {}</text>
               <text x="220" y="240" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{soft}">{}</text>
               <text x="220" y="262" font-family="JetBrains Mono" font-weight="500" font-size="10.5" fill="{muted}">{} · 耗时 {}</text>"##,
            last_done.finish_time_hhmm(),
            esc(&truncate_cjk(&last_done.title, 11)),
            esc(&last_done.agent),
            last_done.elapsed_display(ctx.now_ts),
            ink = p.ink,
            soft = p.ink_soft,
            muted = p.ink_muted
        ));
    } else {
        s.push_str(&format!(
            r##"<text x="220" y="220" font-family="Noto Sans CJK SC" font-weight="700" font-size="13.5" fill="{ink}">专注时刻</text>
               <text x="220" y="242" font-family="Noto Sans CJK SC" font-weight="400" font-size="11" fill="{soft}">已自动隐藏未登录的</text>
               <text x="220" y="259" font-family="Noto Sans CJK SC" font-weight="400" font-size="11" fill="{soft}">AI 额度模块，保持极简</text>"##,
            ink = p.ink,
            soft = p.ink_soft
        ));
    }
}

/// 1 active provider: Full-detail architectural showcase card
fn draw_single_quota_showcase(s: &mut String, q: &ProviderQuota, ctx: &RenderContext, p: &Palette) {
    let (x, y, w, h) = (16, 162, 368, 124);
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
        r##"<text x="30" y="191" font-family="Noto Sans CJK SC" font-weight="700" font-size="17" fill="{ink}">{}</text>"##,
        esc(&q.name),
        ink = p.ink
    ));

    if let Some(plan) = &q.plan {
        let px = 34 + display_width(&q.name) * 9 + 6;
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
        r##"<text x="368" y="196" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="28" fill="{ink}">{pct}%</text>"##,
        ink = p.ink
    ));

    // Primary precision progress bar
    draw_progress_bar(s, 30, 208, 338, 13, pct, ctx.theme, p);

    // Primary reset countdown + label
    let reset_text = primary
        .and_then(|w| w.reset_countdown(ctx.now_ts))
        .unwrap_or_else(|| "实时剩余".into());
    s.push_str(&format!(
        r##"<text x="30" y="238" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="10.5" fill="{soft}">{win_label} 窗口剩余</text>
           <text x="368" y="238" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="10.5" fill="{muted}">{}</text>"##,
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
            r##"<line x1="30" y1="249" x2="368" y2="249" stroke="{line}" stroke-width="0.9"/>
               <text x="30" y="269" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="11" fill="{soft}">{} {sec_pct}%</text>"##,
            esc(&sec.label),
            line = p.line,
            soft = p.ink_soft
        ));
        draw_progress_bar(s, 112, 260, 152, 8, sec_pct, ctx.theme, p);
        s.push_str(&format!(
            r##"<text x="368" y="269" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="10" fill="{muted}">{}</text>"##,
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
) {
    for (idx, q) in [q1, q2].iter().enumerate() {
        let x = 16 + idx as i32 * 190;
        let (y, w, h) = (162, 178, 124);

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
            esc(&truncate_cjk(&q.name, 10)),
            esc(p_label),
            tx = x + 13,
            rx = x + w - 13,
            ink = p.ink,
            muted = p.ink_muted
        ));

        // Big tabular %
        s.push_str(&format!(
            r##"<text x="{tx}" y="220" font-family="JetBrains Mono" font-weight="700" font-size="27" fill="{ink}">{pct}%</text>"##,
            tx = x + 13,
            ink = p.ink
        ));

        // Reset countdown beside percentage
        if let Some(cd) = primary.and_then(|win| win.reset_countdown(ctx.now_ts)) {
            s.push_str(&format!(
                r##"<text x="{rx}" y="218" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                esc(&cd),
                rx = x + w - 13,
                muted = p.ink_muted
            ));
        }

        // Primary progress bar
        draw_progress_bar(s, x + 13, 230, w - 26, 9, pct, ctx.theme, p);

        // Secondary weekly bar + label (stacked cleanly to prevent overlap on any label length)
        if let Some(sec) = &q.secondary {
            let spct = sec.remaining_rounded();
            s.push_str(&format!(
                r##"<text x="{tx}" y="258" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="500" font-size="9.5" fill="{soft}">{}</text>
                   <text x="{rx}" y="258" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="9.5" fill="{soft}">{spct}%</text>"##,
                esc(&sec.label),
                tx = x + 13,
                rx = x + w - 13,
                soft = p.ink_soft
            ));
            draw_progress_bar(s, x + 13, 265, w - 26, 5, spct, ctx.theme, p);
        } else if let Some(note) = &q.extra_note {
            s.push_str(&format!(
                r##"<text x="{tx}" y="264" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="10" fill="{muted}">{}</text>"##,
                esc(&truncate_cjk(note, 16)),
                tx = x + 13,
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
) {
    let (x, y, w, h) = (16, 162, 368, 126);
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
                r##"<line x1="28" y1="{ry}" x2="372" y2="{ry}" stroke="{line}" stroke-width="0.9"/>"##,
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
            r##"<text x="28" y="{t1}" font-family="Noto Sans CJK SC" font-weight="700" font-size="12.5" fill="{ink}">{}</text>"##,
            esc(&truncate_cjk(&q.name, 11)),
            t1 = ry + 19,
            ink = p.ink
        ));
        let sub_tag = if let Some(sec) = &q.secondary {
            format!("{} {}%", sec.label, sec.remaining_rounded())
        } else {
            q.plan.clone().unwrap_or_else(|| q.short_name.clone())
        };
        s.push_str(&format!(
            r##"<text x="28" y="{t2}" font-family="JetBrains Mono" font-weight="500" font-size="9.5" fill="{muted}">{}</text>"##,
            esc(&sub_tag),
            t2 = ry + 34,
            muted = p.ink_muted
        ));

        // Column 2: Segmented precision bar (x=130..274)
        draw_progress_bar(s, 132, ry + 12, 138, 10, pct, ctx.theme, p);
        if !reset.is_empty() {
            s.push_str(&format!(
                r##"<text x="132" y="{t2}" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                esc(&reset),
                t2 = ry + 34,
                muted = p.ink_muted
            ));
        }

        // Column 3: Bold remaining percentage right-aligned
        s.push_str(&format!(
            r##"<text x="370" y="{tp}" text-anchor="end" font-family="JetBrains Mono" font-weight="700" font-size="20" fill="{ink}">{pct}%</text>"##,
            tp = ry + 28,
            ink = p.ink
        ));
    }
}

/// High-contrast progress bar adapted to the chosen aesthetic theme.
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
    match theme {
        EInkTheme::BraunHardware => {
            // Discrete 16-segment Dieter Rams hardware meter
            let segs = if w >= 200 { 24 } else if w >= 120 { 16 } else { 10 };
            let gap = 2;
            let seg_w = ((w - gap * (segs - 1)) as f32 / segs as f32).max(2.0);
            let filled = (pct * segs as f32).round() as i32;
            for i in 0..segs {
                let sx = x as f32 + i as f32 * (seg_w + gap as f32);
                let fill = if i < filled { p.ink } else { p.track };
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
                    r##"<rect x="{x}" y="{y}" width="{fw}" height="{h}" rx="{rx}" fill="{ink}"/>"##,
                    fw = fill_w.max(3),
                    ink = p.ink
                ));
            }
            // Swiss quarter tick marks inside bar for visual precision
            for q in [25, 50, 75] {
                let tx = x + (w * q) / 100;
                let tick_color = if q <= percent as i32 { "#FFFFFF" } else { "#BDBDBD" };
                s.push_str(&format!(
                    r##"<line x1="{tx}" y1="{y1}" x2="{tx}" y2="{y2}" stroke="{tick_color}" stroke-width="1" opacity="0.65"/>"##,
                    y1 = y + 2,
                    y2 = y + h - 2
                ));
            }
        }
        EInkTheme::LabPanel => {
            // Mixer-style tick meter: lit ticks full height, unlit ticks as short stubs.
            let pitch = 5;
            let ticks = (w / pitch).max(4);
            let lit = (pct * ticks as f32).round() as i32;
            for i in 0..ticks {
                let tx = x + i * pitch;
                if i < lit {
                    s.push_str(&format!(
                        r##"<rect x="{tx}" y="{y}" width="3" height="{h}" fill="{ink}"/>"##,
                        ink = p.ink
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
            // Chunky pixel blocks: filled = ink, empty = hollow outline (1-bit friendly).
            let pitch = (h + 2).clamp(6, 9);
            let bw = pitch - 2;
            let blocks = (w / pitch).max(4);
            let lit = (pct * blocks as f32).round() as i32;
            for i in 0..blocks {
                let bx = x + i * pitch;
                if i < lit {
                    s.push_str(&format!(
                        r##"<rect x="{bx}" y="{y}" width="{bw}" height="{h}" fill="{ink}"/>"##,
                        ink = p.ink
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
            // Hairline outline with an inset solid fill, like a printed bar chart.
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
                    r##"<rect x="{xi}" y="{yi}" width="{inner_w}" height="{hi}" fill="{ink}"/>"##,
                    xi = x as f32 + 1.5,
                    yi = y as f32 + 1.5,
                    hi = (h - 3).max(1),
                    ink = p.ink
                ));
            }
        }
        EInkTheme::PaperZen
        | EInkTheme::Maison
        | EInkTheme::Noir
        | EInkTheme::Cover
        | EInkTheme::Studio
        | EInkTheme::GalleryLabel
        | EInkTheme::LockScreen
        | EInkTheme::LiveActivity
        | EInkTheme::EditorialLock
        | EInkTheme::Note
        | EInkTheme::Lulu
        | EInkTheme::Doujie
        | EInkTheme::MochiCat
        | EInkTheme::Capybara
        | EInkTheme::Tamagotchi
        | EInkTheme::Rhythm
        | EInkTheme::Grid
        | EInkTheme::PoetryPage
        | EInkTheme::Almanac => {
            let rx = h / 2;
            let fill_w = ((w as f32) * pct).round() as i32;
            s.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{track}"/>"##,
                track = p.track
            ));
            if fill_w > 0 {
                s.push_str(&format!(
                    r##"<rect x="{x}" y="{y}" width="{fw}" height="{h}" rx="{rx}" fill="{ink}"/>"##,
                    fw = fill_w.max(h),
                    ink = p.ink
                ));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Page 2: Agent Task Timeline (Recent 5 tasks with exact timestamps)
// ---------------------------------------------------------------------------

fn draw_timeline_page(s: &mut String, ctx: &RenderContext, p: &Palette) {
    let tf = p.title_font;
    s.push_str(&format!(
        r##"<text x="16" y="57" font-family="{tf}" font-weight="700" font-size="15" fill="{ink}">Agent 任务时间线</text>
           <text x="384" y="57" text-anchor="end" font-family="JetBrains Mono" font-weight="500" font-size="10" fill="{muted}">RECENT ACTIVITY</text>"##,
        ink = p.ink,
        muted = p.ink_muted
    ));

    if ctx.tasks.is_empty() {
        s.push_str(&format!(
            r##"<rect x="16" y="74" width="368" height="206" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>
               <text x="200" y="168" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="16" fill="{ink}">暂无任务记录</text>
               <text x="200" y="194" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="{muted}">当 Codex / Antigravity / Claude 开始工作时将自动记录</text>"##,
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

    for (idx, task) in ctx.tasks.iter().take(5).enumerate() {
        let ry = 70 + idx as i32 * 44;
        let node_y = ry + 18;
        let is_active = matches!(task.status, AgentStatus::Working | AgentStatus::Waiting);

        // Timeline node glyph
        if is_active {
            s.push_str(&format!(
                r##"<circle cx="30" cy="{node_y}" r="6" fill="{ink}"/>
                   <circle cx="30" cy="{node_y}" r="2.2" fill="#FFFFFF"/>"##,
                ink = p.ink
            ));
        } else if task.status == AgentStatus::Done {
            s.push_str(&format!(
                r##"<circle cx="30" cy="{node_y}" r="5.5" fill="#FFFFFF" stroke="{ink}" stroke-width="1.8"/>
                   <path d="M27.5 {node_y} L29.5 {y2} L33 {y1}" fill="none" stroke="{ink}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
                ink = p.ink,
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
        let row_fill = if idx == 0 && is_active { "#141414" } else { p.surface };
        let fg = if idx == 0 && is_active { "#FFFFFF" } else { p.ink };
        let fg_sub = if idx == 0 && is_active { "#CCCCCC" } else { p.ink_muted };

        s.push_str(&format!(
            r##"<rect x="46" y="{ry}" width="338" height="36" rx="{r}" fill="{row_fill}" stroke="{line}" stroke-width="0.9"/>"##,
            r = p.radius.min(8),
            line = if idx == 0 && is_active { "#141414" } else { p.line }
        ));

        s.push_str(&format!(
            r##"<text x="58" y="{t1}" font-family="Noto Sans CJK SC" font-weight="700" font-size="12.5" fill="{fg}">{}</text>
               <text x="58" y="{t2}" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="9.5" fill="{fg_sub}">{} · {} · {}</text>"##,
            esc(&truncate_cjk(&task.title, 18)),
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
            r##"<text x="374" y="{tm}" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="11" fill="{fg}">{}</text>"##,
            esc(&time_label),
            tm = ry + 22
        ));
    }
}

// ---------------------------------------------------------------------------
// Page 3: Quota Detail Breakdown (5h + 7d exact reset clocks)
// ---------------------------------------------------------------------------

fn draw_quota_detail_page(s: &mut String, ctx: &RenderContext, p: &Palette) {
    let tf = p.title_font;
    s.push_str(&format!(
        r##"<text x="16" y="57" font-family="{tf}" font-weight="700" font-size="15" fill="{ink}">AI 额度与重置详情</text>
           <text x="384" y="57" text-anchor="end" font-family="JetBrains Mono" font-weight="500" font-size="10" fill="{muted}">QUOTA TELEMETRY</text>"##,
        ink = p.ink,
        muted = p.ink_muted
    ));

    if ctx.active_quotas.is_empty() {
        s.push_str(&format!(
            r##"<rect x="16" y="74" width="368" height="206" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>
               <text x="200" y="162" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="700" font-size="16" fill="{ink}">当前暂无活跃额度账号</text>
               <text x="200" y="188" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="{muted}">未安装或未登录的平台已自动隐藏</text>
               <text x="200" y="210" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="{muted}">在 Mac 端伴侣应用中可查看探测详情</text>"##,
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

    for (idx, q) in ctx.active_quotas.iter().take(3).enumerate() {
        let cy = 70 + idx as i32 * (card_h + gap);
        s.push_str(&format!(
            r##"<rect x="16" y="{cy}" width="368" height="{card_h}" rx="{r}" fill="{fill}" stroke="{line}" stroke-width="1"/>"##,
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
            r##"<text x="28" y="{t}" font-family="Noto Sans CJK SC, JetBrains Mono" font-weight="700" font-size="13.5" fill="{ink}">{}{}</text>"##,
            esc(&q.name),
            esc(&plan_tag),
            t = cy + 21,
            ink = p.ink
        ));

        if n == 3 {
            // Compact dual-window single card with generous label column (x=28..140)
            if let Some(w1) = &q.primary {
                let pct1 = w1.remaining_rounded();
                let rst = w1.reset_clock().unwrap_or_else(|| w1.reset_countdown(ctx.now_ts).unwrap_or_default());
                s.push_str(&format!(
                    r##"<text x="28" y="{y1}" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{soft}">{} {pct1}%</text>"##,
                    esc(&truncate_ascii(&w1.label, 10)),
                    y1 = cy + 41,
                    soft = p.ink_soft
                ));
                draw_progress_bar(s, 142, cy + 33, 134, 8, pct1, ctx.theme, p);
                s.push_str(&format!(
                    r##"<text x="372" y="{y1}" text-anchor="end" font-family="JetBrains Mono" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                    esc(&rst),
                    y1 = cy + 41,
                    muted = p.ink_muted
                ));
            }
            if let Some(w2) = &q.secondary {
                let pct2 = w2.remaining_rounded();
                let rst = w2.reset_clock().unwrap_or_else(|| w2.reset_countdown(ctx.now_ts).unwrap_or_default());
                s.push_str(&format!(
                    r##"<text x="28" y="{y2}" font-family="JetBrains Mono" font-weight="700" font-size="10" fill="{soft}">{} {pct2}%</text>"##,
                    esc(&truncate_ascii(&w2.label, 10)),
                    y2 = cy + 58,
                    soft = p.ink_soft
                ));
                draw_progress_bar(s, 142, cy + 50, 134, 8, pct2, ctx.theme, p);
                s.push_str(&format!(
                    r##"<text x="372" y="{y2}" text-anchor="end" font-family="JetBrains Mono" font-weight="400" font-size="9.5" fill="{muted}">{}</text>"##,
                    esc(&rst),
                    y2 = cy + 58,
                    muted = p.ink_muted
                ));
            }
        } else {
            // Spacious 1 or 2 provider breakdown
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
                    r##"<text x="28" y="{wy}" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="700" font-size="12" fill="{ink}">{} · {pct}%</text>
                       <text x="372" y="{wy}" text-anchor="end" font-family="JetBrains Mono, Noto Sans CJK SC" font-weight="400" font-size="10.5" fill="{muted}">{}</text>"##,
                    esc(&win.label),
                    esc(&clock),
                    ink = p.ink,
                    muted = p.ink_muted
                ));
                draw_progress_bar(s, 28, wy + 7, 344, if n == 1 { 14 } else { 9 }, pct, ctx.theme, p);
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
    s.push_str(r##"<rect x="0" y="0" width="400" height="300" fill="#FFFFFF"/>"##);

    // Optional uploaded photo in a clean gallery matte on the left side
    let has_photo = cfg
        .photo_base64
        .as_deref()
        .is_some_and(|b| !b.trim().is_empty());

    match cfg.frame {
        GiftCardFrame::MinimalStamp => {
            // Double stationery border + vintage postage stamp motif
            s.push_str(
                r##"<rect x="12" y="12" width="376" height="276" rx="4" fill="#FAFAFA" stroke="#141414" stroke-width="1.8"/>
                   <rect x="18" y="18" width="364" height="264" rx="2" fill="none" stroke="#BDBDBD" stroke-width="0.9"/>
                   <g transform="translate(324, 28)">
                     <rect x="0" y="0" width="46" height="54" rx="2" fill="#FFFFFF" stroke="#141414" stroke-width="1.2" stroke-dasharray="3 2"/>
                     <circle cx="23" cy="23" r="11" fill="none" stroke="#141414" stroke-width="1.2"/>
                     <text x="23" y="26.5" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="8.5" fill="#141414">N4</text>
                     <text x="23" y="46" text-anchor="middle" font-family="JetBrains Mono" font-weight="500" font-size="6.5" fill="#666666">E-INK</text>
                   </g>"##,
            );
        }
        GiftCardFrame::BotanicalInk => {
            // Refined ink-wash frame with delicate botanical corner stems
            s.push_str(
                r##"<rect x="14" y="14" width="372" height="272" rx="14" fill="#FFFFFF" stroke="#222222" stroke-width="1.4"/>
                   <g stroke="#2B2B2B" stroke-width="1.4" fill="none" stroke-linecap="round">
                     <path d="M24 270 Q44 235 84 225"/>
                     <ellipse cx="48" cy="242" rx="10" ry="4.5" transform="rotate(-35 48 242)" fill="#EAEAEA"/>
                     <ellipse cx="66" cy="233" rx="9" ry="4" transform="rotate(-15 66 233)" fill="#EAEAEA"/>
                     <path d="M376 30 Q356 65 316 75"/>
                     <ellipse cx="352" cy="58" rx="10" ry="4.5" transform="rotate(-35 352 58)" fill="#EAEAEA"/>
                     <ellipse cx="334" cy="67" rx="9" ry="4" transform="rotate(-15 334 67)" fill="#EAEAEA"/>
                   </g>"##,
            );
        }
        // Newer frames are fully composed in `gifts::build`; never reached.
        GiftCardFrame::Exhibition
        | GiftCardFrame::MaisonCard
        | GiftCardFrame::NoirCard
        | GiftCardFrame::BoardingPass
        | GiftCardFrame::WaxSeal
        | GiftCardFrame::PosterBold
        | GiftCardFrame::NightSky
        | GiftCardFrame::RibbonBox
        | GiftCardFrame::VerticalLetter => {}
        GiftCardFrame::TechBlueprint => {
            // Swiss Dieter Rams hardware spec postcard
            s.push_str(
                r##"<rect x="0" y="0" width="400" height="300" fill="#F4F4F4"/>
                   <rect x="14" y="14" width="372" height="272" fill="#FFFFFF" stroke="#111111" stroke-width="1.6"/>
                   <line x1="14" y1="46" x2="386" y2="46" stroke="#111111" stroke-width="1.2"/>
                   <text x="26" y="34" font-family="JetBrains Mono" font-weight="700" font-size="10.5" fill="#111111">ZECTRIX NOTE4 // GIFT EDITION</text>
                   <text x="374" y="34" text-anchor="end" font-family="JetBrains Mono" font-weight="500" font-size="9.5" fill="#666666">400×300 · E-INK</text>"##,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DeviceState, QuotaWindow};

    #[test]
    fn renders_valid_400x300_png_for_all_pages_and_themes() {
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
                        battery_percent: Some(86),
                        ..Default::default()
                    },
                    tasks: vec![AgentTask {
                        id: "t1".into(),
                        agent: "Codex".into(),
                        workspace: "ai_display".into(),
                        title: "重构渲染引擎与动画状态机".into(),
                        detail: "cargo test".into(),
                        status: AgentStatus::Working,
                        started_at: now - 180,
                        updated_at: now,
                        finished_at: None,
                        acknowledged: false,
                        pid: None,
                        source: "hook".into(),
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

                let frames: Vec<GiftCardFrame> = if page == PageKind::GiftCard {
                    GiftCardFrame::ALL.to_vec()
                } else {
                    vec![GiftCardFrame::default()]
                };
                for frame in frames {
                    let mut ctx = ctx.clone();
                    ctx.gift_card.frame = frame;
                    let png = renderer.render_png(&ctx).unwrap();
                    let img = image::load_from_memory(&png).unwrap();
                    assert_eq!((img.width(), img.height()), (400, 300));
                }
                let png = renderer.render_png(&ctx).unwrap();
                let img = image::load_from_memory(&png).unwrap();
                assert_eq!(img.width(), 400);
                assert_eq!(img.height(), 300);
            }
        }
    }
}
