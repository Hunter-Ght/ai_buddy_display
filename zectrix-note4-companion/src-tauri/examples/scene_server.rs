//! Dev harness: serves the LX04 sync API on a spare port with a demo scene that cycles through
//! agent states, so the speaker app can be tested without the full Mac app.
//!   cargo run --example scene_server -- <port> <theme_key> [cycle_secs]
use std::net::SocketAddr;
use std::sync::Arc;
use zectrix_note4_companion_lib::lx04_server::{build_router, Lx04SyncServer};
use zectrix_note4_companion_lib::models::*;
use zectrix_note4_companion_lib::renderer::EInkRenderer;

fn task(id: &str, agent: &str, title: &str, status: AgentStatus, start: i64, end: Option<i64>) -> AgentTask {
    AgentTask { id: id.into(), agent: agent.into(), workspace: "ai_display".into(), title: title.into(),
        detail: "".into(), status, started_at: start, updated_at: end.unwrap_or(start), finished_at: end,
        acknowledged: false, pid: None, source: "demo".into(), ..Default::default() }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(47991);
    let theme_key = args.get(2).cloned().unwrap_or_else(|| "lulu".into());
    let cycle: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(12);
    let theme = EInkTheme::ALL.iter().copied().find(|t| t.key() == theme_key).unwrap_or(EInkTheme::Lulu);

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let srv = Lx04SyncServer::new("dev-harness".into(), "Dev Mac".into(), tx);
    let router = build_router(srv.clone());
    let host = std::env::var("HARNESS_HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await.unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
    });
    let kick = Arc::new(tokio::sync::Notify::new());
    let kick_rx = kick.clone();
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            println!("inbound: {ev:?}");
            let s = format!("{ev:?}");
            if let Some(i) = s.find("buddy:") {
                let key: String = s[i + 6..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                zectrix_note4_companion_lib::renderer::mascot::set_buddy(&key);
                kick.notify_one();
            }
        }
    });
    println!("serving on {port}, theme {}", theme.key());

    let renderer = Arc::new(EInkRenderer::default_with_bundled_fonts(None));
    let states = [AgentStatus::Working, AgentStatus::Done, AgentStatus::Waiting, AgentStatus::Error, AgentStatus::Idle];
    let mut i: usize = std::env::var("HARNESS_START").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    loop {
        let now = chrono::Utc::now().timestamp();
        let st = states[i % states.len()];
        let mut tasks = vec![
            task("t1", "Codex", "优化 LX04 跟手滑动与角色动画", st, now - 1500, (st != AgentStatus::Working && st != AgentStatus::Waiting).then_some(now - 30)),
            task("t2", "Claude Code", "修复 Cindy 报错卡住", AgentStatus::Done, now - 7200, Some(now - 5400)),
            task("t3", "Antigravity", "读取 agy 额度 buckets", AgentStatus::Done, now - 12000, Some(now - 10100)),
        ];
        if st == AgentStatus::Idle { tasks.retain(|t| t.status != AgentStatus::Idle); }
        // Focus card: walk through every scene of the card instead.
        let mut low = 12.0;
        if theme == EInkTheme::FocusCard {
            let f = |id: &str, agent: &str, ws: &str, title: &str, detail: &str, st: AgentStatus, age: i64, ack: bool| {
                let mut t = task(id, agent, title, st, now - age, matches!(st, AgentStatus::Done | AgentStatus::Error).then_some(now - 20));
                t.workspace = ws.into();
                t.detail = detail.into();
                t.updated_at = if t.finished_at.is_some() { now - 20 } else { now - 90 };
                t.acknowledged = ack;
                t
            };
            let step = i % 7;
            // Realistic shape: the title is the first prompt (long), the headline what it said last.
            let three = |mut t: AgentTask, say: &str, act: &str, steps: Option<(u32, u32, &str)>| {
                t.headline = say.into();
                t.action = act.into();
                t.steps = steps.map(|(done, total, cur)| TaskSteps { done, total, current: cur.into() });
                t
            };
            tasks = vec![
                three(f("scene", "Cindy", "ai_display", "请你帮我研究一下 scene 渲染为什么这么慢，顺便重构一下", "", AgentStatus::Working, 1260, false),
                    "找到原因了：每帧都在重新解析 SVG，我改成只解析一次。", "$ cargo test --lib scene", Some((2, 5, "缓存解析结果"))),
                three(f("api", "Codex", "api", "补单元测试", "", AgentStatus::Working, 420, false),
                    "已补 12 个测试，还差登录模块。", "修改 login_test.rs", None),
                three(f("report", "Cindy", "", "整理周报", "", AgentStatus::Done, 3600, true), "周报已整理好，放在 docs/weekly.md。", "", None),
            ];
            match step {
                1 => tasks.insert(0, three(f("blog", "Codex", "blog", "帮我把博客的登录流程改一下", "", AgentStatus::Waiting, 300, false),
                    "登录跳转要改成新路由吗？旧链接会失效。", "", Some((1, 3, "改登录跳转")))),
                2 => {
                    tasks.insert(0, three(f("blog", "Codex", "blog", "帮我把博客的登录流程改一下", "", AgentStatus::Waiting, 300, false),
                        "登录跳转要改成新路由吗？旧链接会失效。", "", None));
                    tasks.insert(0, three(f("ask", "Claude Code", "cindy", "cindy", "", AgentStatus::Waiting, 200, false),
                        "等你批准：$ npm install", "$ npm install", None));
                }
                3 => tasks.insert(0, three(f("e2e", "Antigravity", "", "跑一遍 e2e 测试，看看结账流程", "", AgentStatus::Error, 900, false),
                    "checkout.spec 超时：等待支付按钮 30 秒没出现。", "", None)),
                4 => low = 6.0,
                5 => tasks[2] = three(f("report2", "Cindy", "", "整理这周的工作周报，按项目分组", "", AgentStatus::Done, 360, false),
                    "周报整理好啦，一共 14 项，放在 docs/weekly.md。", "", Some((4, 4, ""))),
                6 => tasks.truncate(0),
                _ => {}
            }
        }
        let quotas = vec![
            ProviderQuota { id: "codex".into(), name: "Codex".into(), short_name: "CDX".into(), active: true, installed: true, logged_in: true, plan: Some("PLUS".into()),
                primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: 84.0 - (i % 5) as f32 * 9.0, resets_at: Some(now + 7400) }),
                secondary: Some(QuotaWindow { label: "7d".into(), remaining_percent: 71.0, resets_at: Some(now + 300000) }), extra_note: None, updated_at: now, status_reason: "".into() },
            ProviderQuota { id: "antigravity".into(), name: "Antigravity".into(), short_name: "AGY".into(), active: true, installed: true, logged_in: true, plan: None,
                primary: Some(QuotaWindow { label: "Gemini".into(), remaining_percent: 100.0, resets_at: Some(now + 600000) }), secondary: None, extra_note: None, updated_at: now, status_reason: "".into() },
            ProviderQuota { id: "claude_code".into(), name: "Claude Code".into(), short_name: "CC".into(), active: true, installed: true, logged_in: true, plan: Some("MAX".into()),
                primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: low, resets_at: Some(now + 2100) }),
                secondary: Some(QuotaWindow { label: "7d".into(), remaining_percent: 64.0, resets_at: Some(now + 200000) }), extra_note: None, updated_at: now, status_reason: "".into() },
        ];
        let ctx = RenderContext { page: PageKind::Overview, theme, anim_frame: 0, now_ts: now, device: DeviceState::default(),
            tasks, active_quotas: quotas, gift_card: GiftCardConfig::default(), demo_mode: true };
        let r = renderer.clone();
        let out = tokio::task::spawn_blocking(move || {
            zectrix_note4_companion_lib::scene::build(&ctx, &r, DisplayColorMode::VividColor, None, None, serde_json::json!({"sound": true, "volume": 60, "dnd": null, "night": std::env::var("HARNESS_NIGHT").ok().map(|_| serde_json::json!([0, 24])), "scheme": std::env::var("HARNESS_SCHEME").unwrap_or_else(|_| "auto".into())}))
        }).await.unwrap().unwrap();
        let hero = out.layers[0].1.clone();
        srv.publish_frame(hero, "overview", theme.key()).await;
        let changed = srv.publish_scene(out.json, out.layers, out.fingerprint).await;
        println!("state {:?} published (changed={changed})", st);
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(cycle)) => { i += 1; }
            _ = kick_rx.notified() => {}
        }
    }
}
