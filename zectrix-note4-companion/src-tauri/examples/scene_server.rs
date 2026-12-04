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
        acknowledged: false, pid: None, source: "demo".into() }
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
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            println!("inbound: {ev:?}");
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
        let quotas = vec![
            ProviderQuota { id: "codex".into(), name: "Codex".into(), short_name: "CDX".into(), active: true, installed: true, logged_in: true, plan: Some("PLUS".into()),
                primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: 84.0 - (i % 5) as f32 * 9.0, resets_at: Some(now + 7400) }),
                secondary: Some(QuotaWindow { label: "7d".into(), remaining_percent: 71.0, resets_at: Some(now + 300000) }), extra_note: None, updated_at: now, status_reason: "".into() },
            ProviderQuota { id: "antigravity".into(), name: "Antigravity".into(), short_name: "AGY".into(), active: true, installed: true, logged_in: true, plan: None,
                primary: Some(QuotaWindow { label: "Gemini".into(), remaining_percent: 100.0, resets_at: Some(now + 600000) }), secondary: None, extra_note: None, updated_at: now, status_reason: "".into() },
            ProviderQuota { id: "claude_code".into(), name: "Claude Code".into(), short_name: "CC".into(), active: true, installed: true, logged_in: true, plan: Some("MAX".into()),
                primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: 12.0, resets_at: Some(now + 2100) }),
                secondary: Some(QuotaWindow { label: "7d".into(), remaining_percent: 64.0, resets_at: Some(now + 200000) }), extra_note: None, updated_at: now, status_reason: "".into() },
        ];
        let ctx = RenderContext { page: PageKind::Overview, theme, anim_frame: 0, now_ts: now, device: DeviceState::default(),
            tasks, active_quotas: quotas, gift_card: GiftCardConfig::default(), demo_mode: true };
        let r = renderer.clone();
        let out = tokio::task::spawn_blocking(move || {
            zectrix_note4_companion_lib::scene::build(&ctx, &r, DisplayColorMode::VividColor, None, None, serde_json::json!({"sound": true, "volume": 60, "dnd": null, "night": std::env::var("HARNESS_NIGHT").ok().map(|_| serde_json::json!([0, 24]))}))
        }).await.unwrap().unwrap();
        let hero = out.layers[0].1.clone();
        srv.publish_frame(hero, "overview", theme.key()).await;
        let changed = srv.publish_scene(out.json, out.layers, out.fingerprint).await;
        println!("state {:?} published (changed={changed})", st);
        i += 1;
        tokio::time::sleep(std::time::Duration::from_secs(cycle)).await;
    }
}
