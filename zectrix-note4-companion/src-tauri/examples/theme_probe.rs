//! Renders one theme's overview with a busy, parallel-agent demo state to a PNG.
//!   cargo run --example theme_probe -- <theme_key> <out.png> [scenario: busy|calm|one]
use zectrix_note4_companion_lib::models::*;
use zectrix_note4_companion_lib::renderer::EInkRenderer;

fn task(id: &str, agent: &str, ws: &str, title: &str, detail: &str, status: AgentStatus, start: i64, end: Option<i64>, ack: bool) -> AgentTask {
    AgentTask { id: id.into(), agent: agent.into(), workspace: ws.into(), title: title.into(),
        detail: detail.into(), status, started_at: start, updated_at: end.unwrap_or(start + 60), finished_at: end,
        acknowledged: ack, pid: None, source: "demo".into(), ..Default::default() }
}

pub fn demo_tasks(now: i64, scenario: &str) -> Vec<AgentTask> {
    use AgentStatus::*;
    let mut v = vec![
        task("a", "Codex", "ai_display", "重做 LX04 并行任务看板", "正在改 renderer/parallel.rs", Working, now - 1260, None, false),
        task("b", "Claude Code", "cindy", "修复插件市场分页", "需要允许执行 npm install", Waiting, now - 2280, None, false),
        task("c", "Codex", "billing-api", "补齐退款接口测试", "运行 cargo test", Working, now - 540, None, false),
        task("d", "Antigravity", "landing", "首页首屏改版", "已生成 3 个方案", Done, now - 3900, Some(now - 240), false),
        task("e", "Cindy", "周报", "整理本周会议纪要", "飞书文档读取失败 403", Error, now - 1500, Some(now - 600), false),
        task("f", "Codex", "ai_display", "压缩 APK 体积", "", Done, now - 9000, Some(now - 6000), true),
    ];
    // The three lines from the watchers (v2.5).
    for t in v.iter_mut() {
        match t.id.as_str() {
            "a" => {
                t.title = "请你帮我把 LX04 的并行任务看板重做一下，参考灵动岛".into();
                t.headline = "看板的数据已经接好，现在在调右侧列表的间距。".into();
                t.action = "修改 parallel.rs".into();
                t.steps = Some(TaskSteps { done: 3, total: 5, current: "调右侧列表".into() });
            }
            "b" => t.headline = "等你批准：$ npm install".into(),
            "d" => t.headline = "首页首屏做了 3 个方案，放在 design/hero 里。".into(),
            "e" => t.headline = "飞书文档读取失败 403：机器人没有这篇文档的权限。".into(),
            _ => {}
        }
    }
    match scenario {
        "calm" => { v.retain(|t| t.status == Done); }
        "one" => { v.truncate(1); }
        "many" => {
            v.push(task("g", "Claude Code", "docs", "翻译 API 文档", "第 4/9 节", Working, now - 300, None, false));
            v.push(task("h", "Cindy", "邮件", "回复客户报价", "", Working, now - 120, None, false));
        }
        _ => {}
    }
    v
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let theme = EInkTheme::ALL.iter().copied().find(|t| t.key() == args[1]).expect("theme key");
    let scenario = args.get(3).map(|s| s.as_str()).unwrap_or("busy");
    let page = match args.get(4).map(|s| s.as_str()) { Some("timeline") => PageKind::Timeline, Some("quota") => PageKind::QuotaDetail, _ => PageKind::Overview };
    if let Ok(b) = std::env::var("BUDDY") {
        zectrix_note4_companion_lib::renderer::mascot::set_buddy(&b);
    }
    let now = chrono::Utc::now().timestamp();
    let q = |id: &str, name: &str, pct: f32, sec: Option<f32>| ProviderQuota { id: id.into(), name: name.into(), short_name: name[..2].into(), active: true, installed: true, logged_in: true, plan: None,
        primary: Some(QuotaWindow { label: "5h".into(), remaining_percent: pct, resets_at: Some(now + 5400) }),
        secondary: sec.map(|s| QuotaWindow { label: "7d".into(), remaining_percent: s, resets_at: Some(now + 300000) }), extra_note: None, updated_at: now, status_reason: "".into() };
    let ctx = RenderContext { page, theme, anim_frame: 0, now_ts: now, device: DeviceState::default(),
        tasks: demo_tasks(now, scenario), active_quotas: vec![q("codex", "Codex", 62.0, Some(71.0)), q("claude_code", "Claude Code", 12.0, Some(64.0)), q("antigravity", "Antigravity", 100.0, None)],
        gift_card: GiftCardConfig::default(), demo_mode: false };
    if let Ok(b) = std::env::var("BUDDY") {
        zectrix_note4_companion_lib::renderer::mascot::set_buddy(&b);
    }
    let r = EInkRenderer::default_with_bundled_fonts(None);
    // BENCH=n: time n renders (what the Mac pays each time it redraws the picture).
    if let Some(n) = std::env::var("BENCH").ok().and_then(|v| v.parse::<u32>().ok()) {
        let _ = r.render_png(&ctx)?; // warm-up (fonts, image decode caches)
        let t = std::time::Instant::now();
        for _ in 0..n {
            let _ = r.render_png(&ctx)?;
        }
        println!("{}: {:.1} ms / render", args[1], t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }
    std::fs::write(&args[2], r.render_png(&ctx)?)?;
    Ok(())
}
