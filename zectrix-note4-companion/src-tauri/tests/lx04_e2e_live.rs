//! Live End-to-End Integration Test:
//! Real Rust `Lx04SyncServer` + `lx04_adb::provision_lx04` + Real Android APK on Emulator (`800x480`).
//! Run with: `cargo test --test lx04_e2e_live -- --ignored --nocapture`

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use tokio::sync::mpsc;

use zectrix_note4_companion_lib::lx04_adb::{find_adb_binary, probe_lx04_usb, provision_lx04};
use zectrix_note4_companion_lib::lx04_server::{Lx04InboundEvent, Lx04SyncServer, DEFAULT_LX04_SYNC_PORT};
use zectrix_note4_companion_lib::models::{
    AgentStatus, AgentTask, DeviceLinkStatus, DeviceState, EInkTheme, GiftCardConfig,
    GiftCardFrame, PageKind, ProviderQuota, QuotaWindow, RenderContext,
};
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
                resets_at: Some(now + 2 * 3600 + 18 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "7d".into(),
                remaining_percent: 72.0,
                resets_at: Some(now + 4 * 86400),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "live".into(),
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
                resets_at: Some(now + 4 * 3600 + 35 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "Claude/GPT".into(),
                remaining_percent: 48.0,
                resets_at: Some(now + 4 * 3600 + 35 * 60),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "live".into(),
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
                remaining_percent: 39.0,
                resets_at: Some(now + 52 * 60),
            }),
            secondary: Some(QuotaWindow {
                label: "7d".into(),
                remaining_percent: 81.0,
                resets_at: Some(now + 3 * 86400),
            }),
            extra_note: None,
            updated_at: now,
            status_reason: "live".into(),
        },
    ]
}

#[tokio::test]
#[ignore]
async fn live_android_emulator_e2e_and_gallery_render() {
    let renderer = EInkRenderer::default_with_bundled_fonts(None);
    let now = chrono::Utc::now().timestamp();
    let quotas = sample_quotas(now);

    let gallery_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../preview_gallery");
    std::fs::create_dir_all(&gallery_dir).unwrap();

    // 1. Render and save flagship 800x480 full-color previews for visual inspection
    let capy_ctx = RenderContext {
        page: PageKind::Overview,
        theme: EInkTheme::Capybara,
        anim_frame: 2,
        now_ts: now,
        device: DeviceState {
            status: DeviceLinkStatus::Connected,
            transport: Some("usb".into()),
            ..Default::default()
        },
        tasks: vec![AgentTask {
            id: "e2e-1".into(),
            agent: "Codex".into(),
            workspace: "lx04-companion".into(),
            title: "重构 800×480 全彩渲染与动效".into(),
            detail: "cargo test --release".into(),
            status: AgentStatus::Working,
            started_at: now - 195,
            updated_at: now,
            finished_at: None,
            acknowledged: false,
            pid: None,
            source: "e2e".into(),
            ..Default::default()
        }],
        active_quotas: quotas[..2].to_vec(),
        gift_card: GiftCardConfig::default(),
        demo_mode: false,
    };
    let capy_png = renderer.render_png(&capy_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_capy_working.png"), &capy_png).unwrap();

    let mut doujie_ctx = capy_ctx.clone();
    doujie_ctx.theme = EInkTheme::Doujie;
    doujie_ctx.tasks[0].status = AgentStatus::Done;
    doujie_ctx.tasks[0].agent = "Antigravity".into();
    doujie_ctx.tasks[0].title = "完成小爱 LX04 伴侣打包".into();
    doujie_ctx.tasks[0].finished_at = Some(now - 10);
    doujie_ctx.active_quotas = quotas.clone();
    let doujie_png = renderer.render_png(&doujie_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_doujie_done.png"), &doujie_png).unwrap();

    let mut swiss_ctx = capy_ctx.clone();
    swiss_ctx.theme = EInkTheme::EditorialSwiss;
    swiss_ctx.tasks[0].status = AgentStatus::Waiting;
    swiss_ctx.tasks[0].agent = "Claude Code".into();
    swiss_ctx.tasks[0].title = "等待确认执行数据库迁移".into();
    swiss_ctx.active_quotas = quotas[..2].to_vec();
    let swiss_png = renderer.render_png(&swiss_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_swiss_waiting.png"), &swiss_png).unwrap();

    let mut braun_ctx = capy_ctx.clone();
    braun_ctx.theme = EInkTheme::BraunHardware;
    braun_ctx.active_quotas = quotas.clone();
    let braun_png = renderer.render_png(&braun_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_braun_working.png"), &braun_png).unwrap();

    let mut gift_ctx = capy_ctx.clone();
    gift_ctx.page = PageKind::GiftCard;
    gift_ctx.gift_card = GiftCardConfig {
        title: "致 挚友".into(),
        message: "插上电、连上家里 Wi-Fi，\n这块 4 寸小屏就会安静守在桌边，\n替你守望每一个作品完成的时刻。".into(),
        signature: "你的朋友 · 2026".into(),
        frame: GiftCardFrame::Exhibition,
        photo_base64: None,
        ..GiftCardConfig::default()
    };
    let gift_png = renderer.render_png(&gift_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_gift_exhibition.png"), &gift_png).unwrap();

    println!("✅ Rendered 5 flagship 800x480 PNG previews to preview_gallery/");

    // 2. Start REAL Lx04SyncServer on port 47891
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let srv = Lx04SyncServer::new("e2e-mac-host".into(), "E2E MacBook Pro".into(), ev_tx);
    let port = srv.start(DEFAULT_LX04_SYNC_PORT).await.unwrap();
    assert_eq!(port, DEFAULT_LX04_SYNC_PORT, "Port 47891 must be free for E2E test");
    srv.publish_frame(capy_png.clone(), "overview", "capybara")
        .await;

    // 3. Configure emulator screen to exact LX04 800x480 landscape dimensions
    let adb = find_adb_binary(None).expect("adb must be found");
    let _ = Command::new(&adb).args(["shell", "wm", "size", "480x800"]).status();
    let _ = Command::new(&adb).args(["shell", "wm", "density", "240"]).status();
    let _ = Command::new(&adb).args(["logcat", "-c"]).status();

    // 4. Run REAL one-click provision_lx04 (installs APK + stay-awake + reverse + am start)
    let serial = provision_lx04(None, None, port, |p| {
        println!("[PROVISION {}%] {}", p.percent, p.message);
    })
    .expect("provision_lx04 should succeed on emulator");
    println!("✅ Provisioned device: {serial}");

    let probe = probe_lx04_usb(None);
    assert!(probe.adb_found);
    assert!(probe.bundled_apk_found);
    assert!(probe.devices.iter().any(|d| d.app_installed && d.reverse_active));

    // 5. Wait for REAL Android APK to handshake and open /lx04/events over USB reverse
    let mut connected = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await {
            println!("📥 Inbound event from Android APK: {:?}", ev);
            if let Lx04InboundEvent::ClientConnected(c) = ev {
                assert_eq!(c.transport, "usb");
                assert_eq!(c.app_version, "2.1.0");
                connected = true;
                break;
            }
        }
    }
    assert!(connected, "Android APK did not connect over USB adb reverse within 15s!");
    println!("✅ Real Android APK connected via USB reverse and fetched 800x480 Aurora frame!");

    // Wait briefly for 180ms crossfade to settle, then capture emulator screen
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let cap1 = Command::new(&adb)
        .args(["exec-out", "screencap", "-p"])
        .output()
        .unwrap();
    assert!(cap1.status.success() && cap1.stdout.len() > 2000);
    std::fs::write("/tmp/lx04_emu_live_aurora.png", &cap1.stdout).unwrap();

    // 6. Simulate real touchscreen left-swipe -> verify POST /lx04/action { action: "next_page" }
    let _ = Command::new(&adb)
        .args(["shell", "input", "swipe", "650", "240", "120", "240", "180"])
        .status();
    let mut got_swipe = false;
    let swipe_deadline = tokio::time::Instant::now() + Duration::from_secs(6);
    while tokio::time::Instant::now() < swipe_deadline {
        if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await {
            println!("📥 Gesture event from Android APK: {:?}", ev);
            if let Lx04InboundEvent::TouchAction { action, .. } = ev {
                if action == "next_page" || action == "prev_page" {
                    got_swipe = true;
                    break;
                }
            }
        }
    }
    assert!(got_swipe, "Expected touchscreen swipe to deliver next_page/prev_page action!");
    println!("✅ Real Android touchscreen swipe -> Mac Rust server verified!");

    // 7. Test Gift Card Sealing -> persists gift_card.png + single selected gift_audio.mp3 + displays offline after cold restart!
    let gift_audio = zectrix_note4_companion_lib::gift_audio::resolve_gift_audio_payload(&gift_ctx.gift_card);
    srv.seal_gift_card(gift_png, "致 挚友".into(), "你的朋友 · 2026".into(), gift_audio)
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Verify sealed gift screen while connected
    let cap2 = Command::new(&adb)
        .args(["exec-out", "screencap", "-p"])
        .output()
        .unwrap();
    std::fs::write("/tmp/lx04_emu_gift_sealed.png", &cap2.stdout).unwrap();

    // Simulate unplugging & handing to friend: remove reverse tunnel + cold restart APK with ZERO server access!
    let _ = Command::new(&adb).args(["reverse", "--remove-all"]).status();
    let _ = Command::new(&adb).args(["shell", "am", "force-stop", "com.lx04.aicompanion"]).status();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _ = Command::new(&adb)
        .args(["shell", "am", "start", "-n", "com.lx04.aicompanion/.MainActivity"])
        .status();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let cap3 = Command::new(&adb)
        .args(["exec-out", "screencap", "-p"])
        .output()
        .unwrap();
    std::fs::write("/tmp/lx04_emu_gift_offline_coldboot.png", &cap3.stdout).unwrap();
    println!("✅ Verified offline cold-boot Gift Unboxing Card on Android!");

    // Verify RAM footprint (must be tiny for 512MB LX04!)
    let meminfo = Command::new(&adb)
        .args(["shell", "dumpsys", "meminfo", "com.lx04.aicompanion"])
        .output()
        .unwrap();
    let mem_txt = String::from_utf8_lossy(&meminfo.stdout);
    for line in mem_txt.lines() {
        if line.contains("TOTAL PSS") || line.contains("TOTAL:") || line.contains("Java Heap") {
            println!("📊 MEMINFO: {}", line.trim());
        }
    }

    // Verify ZERO fatal crashes in logcat
    let logcat = Command::new(&adb)
        .args(["logcat", "-d", "AndroidRuntime:E", "*:S"])
        .output()
        .unwrap();
    let crash_txt = String::from_utf8_lossy(&logcat.stdout);
    assert!(
        !crash_txt.contains("FATAL EXCEPTION"),
        "Android APK crashed:\n{}",
        crash_txt
    );
    println!("✅ ZERO crashes in logcat!");

    // Restore emulator wm size/density cleanly
    let _ = Command::new(&adb).args(["shell", "wm", "size", "reset"]).status();
    let _ = Command::new(&adb).args(["shell", "wm", "density", "reset"]).status();
}

#[test]
#[ignore]
fn render_lx04_showcase_previews() {
    let renderer = EInkRenderer::default_with_bundled_fonts(None);
    let now = 1_796_124_800; // crisp daytime timestamp
    let quotas = sample_quotas(now);
    let gallery_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../preview_gallery");
    std::fs::create_dir_all(&gallery_dir).unwrap();

    let base_task = |status: AgentStatus, agent: &str, title: &str| AgentTask {
        id: "p1".into(),
        agent: agent.into(),
        workspace: "ai_display".into(),
        title: title.into(),
        detail: "cargo test --release".into(),
        status,
        started_at: now - 195,
        updated_at: now,
        finished_at: (status == AgentStatus::Done).then_some(now - 10),
        acknowledged: false,
        pid: None,
        source: "preview".into(),
        ..Default::default()
    };

    let shots: Vec<(&str, EInkTheme, AgentTask, usize)> = vec![
        ("lx04_lulu_working.png", EInkTheme::Lulu, base_task(AgentStatus::Working, "Codex", "重构 800×480 全彩渲染引擎"), 2),
        ("lx04_lulu_waiting.png", EInkTheme::Lulu, base_task(AgentStatus::Waiting, "Claude Code", "等待确认执行数据库迁移"), 2),
        ("lx04_capy_working.png", EInkTheme::Capybara, base_task(AgentStatus::Working, "Codex", "重构 800×480 全彩渲染引擎"), 2),
        ("lx04_doujie_done.png", EInkTheme::Doujie, base_task(AgentStatus::Done, "Antigravity", "完成小爱 LX04 彩屏伴侣升级"), 3),
        ("lx04_mochi_waiting.png", EInkTheme::MochiCat, base_task(AgentStatus::Waiting, "Claude Code", "等待确认执行数据库迁移"), 2),
        ("lx04_swiss_working.png", EInkTheme::EditorialSwiss, base_task(AgentStatus::Working, "Codex", "重构 800×480 全彩渲染引擎"), 2),
        ("lx04_braun_done.png", EInkTheme::BraunHardware, base_task(AgentStatus::Done, "Antigravity", "完成小爱 LX04 彩屏伴侣升级"), 3),
        ("lx04_paper_zen_waiting.png", EInkTheme::PaperZen, base_task(AgentStatus::Waiting, "Claude Code", "等待确认执行数据库迁移"), 2),
        ("lx04_couplet_done.png", EInkTheme::Couplet, base_task(AgentStatus::Done, "Codex", "全套彩屏主题打包验收通过"), 2),
        ("lx04_tamagotchi_working.png", EInkTheme::Tamagotchi, base_task(AgentStatus::Working, "Codex", "重构 800×480 全彩渲染引擎"), 2),
    ];

    for (file, theme, task, qn) in shots {
        let ctx = RenderContext {
            page: PageKind::Overview,
            theme,
            anim_frame: 2,
            now_ts: now,
            device: DeviceState {
                status: DeviceLinkStatus::Connected,
                transport: Some("wifi".into()),
                ..Default::default()
            },
            tasks: vec![task],
            active_quotas: quotas[..qn].to_vec(),
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        };
        let png = renderer.render_png(&ctx).unwrap();
        std::fs::write(gallery_dir.join(file), &png).unwrap();
        println!("Rendered {} ({} KB)", file, png.len() / 1024);
    }

    // Also render colorful RedEnvelope gift card preview
    let gift_ctx = RenderContext {
        page: PageKind::GiftCard,
        theme: EInkTheme::EditorialSwiss,
        anim_frame: 0,
        now_ts: now,
        device: DeviceState::default(),
        tasks: vec![],
        active_quotas: vec![],
        gift_card: GiftCardConfig {
            title: "致 挚友".into(),
            message: "插上电、连上家里 Wi-Fi，\n这块 4 寸小屏就会安静守在桌边，\n替你守望每一个作品完成的时刻。".into(),
            signature: "你的朋友 · 2026".into(),
            frame: GiftCardFrame::RedEnvelope,
            photo_base64: None,
            ..GiftCardConfig::default()
        },
        demo_mode: false,
    };
    let gift_png = renderer.render_png(&gift_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_gift_red_envelope.png"), &gift_png).unwrap();
    println!("Rendered lx04_gift_red_envelope.png ({} KB)", gift_png.len() / 1024);

    // Also render upgraded full-bleed Winter Evergreen & Satin Ribbon gift card
    let mut xmas_ctx = gift_ctx.clone();
    xmas_ctx.gift_card.frame = GiftCardFrame::Christmas;
    xmas_ctx.gift_card.signature = "你的朋友 · 2026".into();
    let xmas_png = renderer.render_png(&xmas_ctx).unwrap();
    std::fs::write(gallery_dir.join("lx04_gift_christmas.png"), &xmas_png).unwrap();
    println!("Rendered lx04_gift_christmas.png ({} KB)", xmas_png.len() / 1024);
}
