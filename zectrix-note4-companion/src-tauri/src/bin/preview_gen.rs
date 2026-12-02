use std::fs;
use std::path::PathBuf;

use zectrix_note4_companion_lib::models::{
    AgentStatus, AgentTask, DeviceLinkStatus, DeviceState, EInkTheme, GalleryFit, GalleryFrame,
    GalleryTone, GiftCardConfig, GiftCardFrame, PageKind, ProviderQuota, QuotaWindow,
    RenderContext,
};
use zectrix_note4_companion_lib::renderer::gallery::render_gallery_png;
use zectrix_note4_companion_lib::renderer::EInkRenderer;

fn sample_quotas(now: i64) -> Vec<ProviderQuota> {
    vec![
        ProviderQuota {
            id: "codex".into(),
            name: "Codex".into(),
            short_name: "CDX".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some("PLUS".into()),
            primary: Some(QuotaWindow {
                label: "5h".into(),
                remaining_percent: 84.0,
                resets_at: Some(now + 2 * 3600 + 15 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "7d".into(),
                remaining_percent: 71.0,
                resets_at: Some(now + 4 * 86400 + 6 * 3600),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "preview".into(),
        },
        ProviderQuota {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            short_name: "AGY".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some("PRO".into()),
            primary: Some(QuotaWindow {
                label: "Gemini".into(),
                remaining_percent: 62.0,
                resets_at: Some(now + 4 * 3600 + 40 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "Claude/GPT".into(),
                remaining_percent: 45.0,
                resets_at: Some(now + 4 * 3600 + 40 * 60),
            }),
            extra_note: Some("Credits 420".into()),
            updated_at: now,
            status_reason: "preview".into(),
        },
        ProviderQuota {
            id: "claude_code".into(),
            name: "Claude Code".into(),
            short_name: "CLD".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some("MAX".into()),
            primary: Some(QuotaWindow {
                label: "5h".into(),
                remaining_percent: 38.0,
                resets_at: Some(now + 55 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "7d".into(),
                remaining_percent: 79.0,
                resets_at: Some(now + 3 * 86400),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "preview".into(),
        },
    ]
}

fn sample_photo_png_bytes() -> Vec<u8> {
    let (w, h) = (480u32, 360u32);
    let img = image::GrayImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let sun = ((fx - 0.66).powi(2) * 1.4 + (fy - 0.30).powi(2)).sqrt();
        let far_ridge = 0.50 + 0.07 * (fx * 5.2 + 0.4).sin() + 0.03 * (fx * 13.0).cos();
        let mid_ridge = 0.64 + 0.06 * (fx * 6.8 + 1.8).sin() + 0.025 * (fx * 17.0).sin();
        let near_ridge = 0.78 + 0.04 * (fx * 4.5 + 3.1).cos();
        let v = if fy > near_ridge {
            34.0 + 36.0 * (fy - near_ridge) / 0.25
        } else if fy > mid_ridge {
            88.0 + 55.0 * (fy - mid_ridge) / 0.20
        } else if fy > far_ridge {
            155.0 + 42.0 * (fy - far_ridge) / 0.22
        } else if sun < 0.095 {
            252.0
        } else {
            let sky = 195.0 + 46.0 * (fy / 0.55).min(1.0);
            let glow = (1.0 - (sun / 0.35).min(1.0)).powi(2) * 32.0;
            sky + glow
        };
        image::Luma([v.clamp(0.0, 255.0) as u8])
    });
    let mut png = Vec::new();
    image::DynamicImage::ImageLuma8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encode sample photo");
    png
}

/// Synthetic "photo" (soft sun over hills) so photo layouts can be checked offline.
fn sample_photo_base64() -> String {
    use base64::Engine as _;
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(sample_photo_png_bytes())
    )
}

/// Synthetic architecture diagram PNG (like a pasted Mermaid/Excalidraw screenshot) for gallery QA.
fn sample_diagram_png_bytes(renderer: &EInkRenderer) -> anyhow::Result<Vec<u8>> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">
      <rect x="0" y="0" width="400" height="300" fill="#F8F8F8"/>
      <text x="200" y="34" text-anchor="middle" font-family="Noto Sans CJK SC" font-size="14" font-weight="700" fill="#222222">NOTE4 AI 伴侣 · 架构示意</text>
      <text x="200" y="50" text-anchor="middle" font-family="JetBrains Mono" font-size="9" fill="#666666">LOCAL HOOKS → RUST E-INK PIPELINE → LAN PUSH</text>

      <!-- Left column: Agents -->
      <rect x="20" y="76" width="96" height="38" rx="6" fill="#FFFFFF" stroke="#333333" stroke-width="1.5"/>
      <text x="68" y="99" text-anchor="middle" font-family="JetBrains Mono" font-size="11" font-weight="600" fill="#1A1A1A">Codex</text>

      <rect x="20" y="132" width="96" height="38" rx="6" fill="#FFFFFF" stroke="#333333" stroke-width="1.5"/>
      <text x="68" y="155" text-anchor="middle" font-family="JetBrains Mono" font-size="10.5" font-weight="600" fill="#1A1A1A">Antigravity</text>

      <rect x="20" y="188" width="96" height="38" rx="6" fill="#FFFFFF" stroke="#333333" stroke-width="1.5"/>
      <text x="68" y="211" text-anchor="middle" font-family="JetBrains Mono" font-size="10.5" font-weight="600" fill="#1A1A1A">Claude Code</text>

      <!-- Center: Companion -->
      <rect x="150" y="96" width="106" height="110" rx="8" fill="#1E1E1E" stroke="#111111" stroke-width="1.5"/>
      <text x="203" y="132" text-anchor="middle" font-family="Noto Sans CJK SC" font-size="12" font-weight="700" fill="#FFFFFF">NOTE4 伴侣</text>
      <text x="203" y="152" text-anchor="middle" font-family="JetBrains Mono" font-size="9" fill="#CCCCCC">Rust + resvg</text>
      <text x="203" y="168" text-anchor="middle" font-family="JetBrains Mono" font-size="9" fill="#CCCCCC">400×300 Gray16</text>
      <text x="203" y="186" text-anchor="middle" font-family="JetBrains Mono" font-size="8.5" fill="#AAAAAA">127.0.0.1:47890</text>

      <!-- Right: Hardware -->
      <rect x="290" y="106" width="90" height="90" rx="10" fill="#FFFFFF" stroke="#111111" stroke-width="2"/>
      <rect x="298" y="114" width="74" height="54" rx="3" fill="#ECECEC" stroke="#555555" stroke-width="1"/>
      <text x="335" y="145" text-anchor="middle" font-family="JetBrains Mono" font-size="10" font-weight="700" fill="#111111">4.2" E-Ink</text>
      <circle cx="335" cy="182" r="7" fill="none" stroke="#222222" stroke-width="1.5"/>

      <!-- Arrows -->
      <g stroke="#333333" stroke-width="1.4" fill="none">
        <path d="M116 95 H133 V130 H148"/>
        <path d="M116 151 H148"/>
        <path d="M116 207 H133 V172 H148"/>
        <path d="M256 151 H288"/>
      </g>
      <text x="272" y="143" text-anchor="middle" font-family="JetBrains Mono" font-size="8.5" fill="#444444">LAN</text>

      <!-- Footer badge -->
      <rect x="70" y="248" width="260" height="28" rx="14" fill="#FFFFFF" stroke="#888888" stroke-width="1" stroke-dasharray="3 2"/>
      <text x="200" y="266" text-anchor="middle" font-family="Noto Sans CJK SC" font-size="10" fill="#333333">⌘V 截图 / 架构图自动文档锐化 · 零裁切直推小屏</text>
    </svg>"##;
    renderer.rasterize_svg(svg)
}

fn generate_gallery_samples(renderer: &EInkRenderer, out_dir: &std::path::Path) -> anyhow::Result<()> {
    let diagram_png = sample_diagram_png_bytes(renderer)?;
    let photo_png = sample_photo_png_bytes();

    let gallery_cases = [
        (
            "gallery_01_diagram_doc.png",
            &diagram_png[..],
            GalleryFit::Contain,
            GalleryTone::Document,
            GalleryFrame::Borderless,
            "",
        ),
        (
            "gallery_02_photo_mat.png",
            &photo_png[..],
            GalleryFit::Cover,
            GalleryTone::Photo,
            GalleryFrame::GalleryMat,
            "MORNING MIST — 2026",
        ),
        (
            "gallery_03_photo_polaroid.png",
            &photo_png[..],
            GalleryFit::Cover,
            GalleryTone::Photo,
            GalleryFrame::Polaroid,
            "写完代码，抬头看看远山",
        ),
    ];

    for (name, bytes, fit, tone, frame, caption) in gallery_cases {
        let png = render_gallery_png(renderer, bytes, fit, tone, frame, caption)?;
        let path = out_dir.join(name);
        fs::write(&path, &png)?;
        println!("Generated {} ({} bytes)", path.display(), png.len());
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let gallery_only = args.iter().any(|a| a == "--gallery-only");
    let out_dir = PathBuf::from(
        args.iter()
            .find(|a| !a.starts_with("--"))
            .cloned()
            .unwrap_or_else(|| "../preview_gallery".into()),
    );
    fs::create_dir_all(&out_dir)?;

    let renderer = EInkRenderer::default_with_bundled_fonts(None);
    if gallery_only {
        generate_gallery_samples(&renderer, &out_dir)?;
        return Ok(());
    }
    let now = chrono::Utc::now().timestamp();
    let quotas = sample_quotas(now);
    let dev = DeviceState {
        status: DeviceLinkStatus::Connected,
        battery_percent: Some(88),
        charging: Some(false),
        wifi_rssi_dbm: Some(-56),
        ..Default::default()
    };

    let working_task = AgentTask {
        id: "t-work".into(),
        agent: "Codex".into(),
        workspace: "zectrix-companion".into(),
        title: "优化 E-Ink 渲染与动画节流".into(),
        detail: "cargo test --release".into(),
        status: AgentStatus::Working,
        started_at: now - 210,
        updated_at: now,
        finished_at: None,
        acknowledged: false,
        pid: None,
        source: "hook".into(),
    };

    let done_task = AgentTask {
        id: "t-done".into(),
        agent: "Antigravity".into(),
        workspace: "ai_display".into(),
        title: "完成 macOS 菜单栏与 DMG 打包脚本".into(),
        detail: "构建全部通过".into(),
        status: AgentStatus::Done,
        started_at: now - 480,
        updated_at: now - 30,
        finished_at: Some(now - 30),
        acknowledged: false,
        pid: None,
        source: "hook".into(),
    };

    let waiting_task = AgentTask {
        id: "t-wait".into(),
        agent: "Claude Code".into(),
        workspace: "payments-api".into(),
        title: "等待确认执行数据库迁移脚本".into(),
        detail: "PermissionRequest".into(),
        status: AgentStatus::Waiting,
        started_at: now - 120,
        updated_at: now,
        finished_at: None,
        acknowledged: false,
        pid: None,
        source: "hook".into(),
    };

    let timeline_tasks = vec![
        working_task.clone(),
        done_task.clone(),
        AgentTask {
            id: "t-3".into(),
            agent: "Claude Code".into(),
            workspace: "design-tokens".into(),
            title: "生成 Swiss Grid 排版系统".into(),
            detail: String::new(),
            status: AgentStatus::Done,
            started_at: now - 2400,
            updated_at: now - 1900,
            finished_at: Some(now - 1900),
            acknowledged: true,
            pid: None,
            source: "hook".into(),
        },
        AgentTask {
            id: "t-4".into(),
            agent: "Codex".into(),
            workspace: "note4-sdk".into(),
            title: "修复 UDP 32343 监听重连边界".into(),
            detail: "超时中断".into(),
            status: AgentStatus::Error,
            started_at: now - 5400,
            updated_at: now - 5100,
            finished_at: Some(now - 5100),
            acknowledged: true,
            pid: None,
            source: "hook".into(),
        },
    ];

    let scenarios: Vec<(&str, RenderContext)> = vec![
        (
            "01_swiss_working_2quotas.png",
            RenderContext {
                page: PageKind::Overview,
                theme: EInkTheme::EditorialSwiss,
                anim_frame: 1,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![working_task.clone()],
                active_quotas: quotas[..2].to_vec(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "02_swiss_done_3quotas.png",
            RenderContext {
                page: PageKind::Overview,
                theme: EInkTheme::EditorialSwiss,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![done_task.clone()],
                active_quotas: quotas.clone(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "03_braun_working_1quota.png",
            RenderContext {
                page: PageKind::Overview,
                theme: EInkTheme::BraunHardware,
                anim_frame: 3,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![working_task.clone()],
                active_quotas: quotas[..1].to_vec(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "04_zen_idle_0quotas_clock.png",
            RenderContext {
                page: PageKind::Overview,
                theme: EInkTheme::PaperZen,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![AgentTask {
                    acknowledged: true,
                    ..done_task.clone()
                }],
                active_quotas: vec![],
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "05_swiss_waiting_approval.png",
            RenderContext {
                page: PageKind::Overview,
                theme: EInkTheme::EditorialSwiss,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![waiting_task],
                active_quotas: quotas[..2].to_vec(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "06_timeline_page.png",
            RenderContext {
                page: PageKind::Timeline,
                theme: EInkTheme::EditorialSwiss,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: timeline_tasks.clone(),
                active_quotas: quotas.clone(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "07_quota_detail_page.png",
            RenderContext {
                page: PageKind::QuotaDetail,
                theme: EInkTheme::BraunHardware,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![done_task.clone()],
                active_quotas: quotas.clone(),
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "08_gift_card_stamp.png",
            RenderContext {
                page: PageKind::GiftCard,
                theme: EInkTheme::EditorialSwiss,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![],
                active_quotas: vec![],
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            },
        ),
        (
            "09_gift_card_botanical.png",
            RenderContext {
                page: PageKind::GiftCard,
                theme: EInkTheme::PaperZen,
                anim_frame: 0,
                now_ts: now,
                device: dev.clone(),
                tasks: vec![],
                active_quotas: vec![],
                gift_card: GiftCardConfig {
                    title: "新年桌搭新伙伴".into(),
                    message: "代码跑得飞快，\n灵感永不枯竭。\n每次抬头看它，都是刚刚好的节奏。".into(),
                    signature: "送给最好的拍档 · 2026".into(),
                    frame: GiftCardFrame::BotanicalInk,
                    photo_base64: None,
                    ..Default::default()
                },
                demo_mode: false,
            },
        ),
    ];

    let mut scenarios: Vec<(String, RenderContext)> = scenarios
        .into_iter()
        .map(|(n, c)| (n.to_string(), c))
        .collect();

    // ---- Newer themes: every overview state + shared pages -------------------
    let multi = vec![
        working_task.clone(),
        AgentTask {
            id: "t-m2".into(),
            agent: "Claude Code".into(),
            workspace: "web-studio".into(),
            title: "构建响应式仪表盘组件".into(),
            status: AgentStatus::Working,
            started_at: now - 95,
            ..working_task.clone()
        },
    ];
    let idle_task = AgentTask {
        acknowledged: true,
        ..done_task.clone()
    };
    for theme in [
        EInkTheme::Maison,
        EInkTheme::Noir,
        EInkTheme::Cover,
        EInkTheme::Studio,
        EInkTheme::GalleryLabel,
        EInkTheme::LockScreen,
        EInkTheme::LiveActivity,
        EInkTheme::EditorialLock,
        EInkTheme::Note,
        EInkTheme::Lulu,
        EInkTheme::Doujie,
        EInkTheme::MochiCat,
        EInkTheme::Capybara,
        EInkTheme::Tamagotchi,
        EInkTheme::Rhythm,
        EInkTheme::Grid,
        EInkTheme::PoetryPage,
        EInkTheme::Almanac,
        EInkTheme::LabPanel,
        EInkTheme::DotMatrix,
        EInkTheme::Broadsheet,
        EInkTheme::Terminal,
        EInkTheme::Receipt,
        EInkTheme::FlapBoard,
        EInkTheme::Metro,
        EInkTheme::Weather,
        EInkTheme::Glance,
        EInkTheme::MultiSession,
        EInkTheme::DailyRecap,
        EInkTheme::Workbook,
        EInkTheme::Couplet,
    ] {
        let key = theme.key();
        let states: Vec<(&str, PageKind, Vec<AgentTask>, Vec<ProviderQuota>)> = vec![
            ("a_working_2q", PageKind::Overview, vec![working_task.clone()], quotas[..2].to_vec()),
            ("b_done_3q", PageKind::Overview, vec![done_task.clone(), timeline_tasks[2].clone()], quotas.clone()),
            ("c_waiting_1q", PageKind::Overview, vec![AgentTask { id: "w".into(), agent: "Claude Code".into(), workspace: "payments-api".into(), title: "等待确认执行数据库迁移脚本".into(), detail: String::new(), status: AgentStatus::Waiting, started_at: now - 120, updated_at: now, finished_at: None, acknowledged: false, pid: None, source: "hook".into() }], quotas[..1].to_vec()),
            ("d_idle_0q", PageKind::Overview, vec![idle_task.clone()], vec![]),
            ("e_multi_3q", PageKind::Overview, multi.clone(), quotas.clone()),
            ("f_error_2q", PageKind::Overview, vec![timeline_tasks[3].clone()], quotas[1..].to_vec()),
            ("g_empty_0q", PageKind::Overview, vec![], vec![]),
            ("h_timeline", PageKind::Timeline, timeline_tasks.clone(), quotas.clone()),
            ("i_detail", PageKind::QuotaDetail, vec![], quotas.clone()),
        ];
        for (name, page, tasks, q) in states {
            scenarios.push((
                format!("theme_{key}_{name}.png"),
                RenderContext {
                    page,
                    theme,
                    anim_frame: 1,
                    now_ts: now,
                    device: dev.clone(),
                    tasks,
                    active_quotas: q,
                    gift_card: GiftCardConfig::default(),
                    demo_mode: false,
                },
            ));
        }
    }

    // ---- Gift cards: every frame, with and without a photo ------------------
    let photo = sample_photo_base64();
    let copy = [
        ("致 挚友", "愿这块安静的小屏，像一面只属于你的展墙：\n挂上灵感，也替你守望每一件作品完成的时刻。", "你的朋友"),
        ("生日快乐", "又长大一岁啦。愿你的代码没有 bug，愿你的 Agent 永远秒回，愿你每次抬头，都有好消息。", "—— 阿哲"),
    ];
    for frame in GiftCardFrame::ALL {
        for (variant, (title, message, sig)) in copy.iter().enumerate() {
            for with_photo in [false, true] {
                if with_photo && variant == 1 {
                    continue;
                }
                scenarios.push((
                    format!(
                        "gift_{}_{}{}.png",
                        frame.key(),
                        variant + 1,
                        if with_photo { "_photo" } else { "" }
                    ),
                    RenderContext {
                        page: PageKind::GiftCard,
                        theme: EInkTheme::EditorialSwiss,
                        anim_frame: 0,
                        now_ts: now,
                        device: dev.clone(),
                        tasks: vec![],
                        active_quotas: vec![],
                        gift_card: GiftCardConfig {
                            title: title.to_string(),
                            message: message.to_string(),
                            signature: sig.to_string(),
                            frame,
                            photo_base64: with_photo.then(|| photo.clone()),
                            ..Default::default()
                        },
                        demo_mode: false,
                    },
                ));
            }
        }
    }

    for (filename, ctx) in scenarios {
        let png = renderer.render_png(&ctx)?;
        let path = out_dir.join(filename);
        fs::write(&path, &png)?;
        println!("Generated {} ({} bytes)", path.display(), png.len());
    }

    generate_gallery_samples(&renderer, &out_dir)?;

    Ok(())
}
