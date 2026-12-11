//! Made-up tasks for demos and screenshots: nothing real on them.

use crate::models::{AgentStatus, AgentTask, ProviderQuota, QuotaWindow, TaskSteps};

/// A busy afternoon: one request waiting, two tasks running, one just done, one failed.
pub fn showcase_tasks(now: i64) -> Vec<AgentTask> {
    #[allow(clippy::too_many_arguments)]
    fn task(
        now: i64,
        id: &str,
        agent: &str,
        ws: &str,
        title: &str,
        headline: &str,
        action: &str,
        status: AgentStatus,
        started_ago: i64,
        finished_ago: Option<i64>,
        steps: Option<(u32, u32, &str)>,
    ) -> AgentTask {
        AgentTask {
            id: id.into(),
            agent: agent.into(),
            workspace: ws.into(),
            title: title.into(),
            detail: headline.into(),
            headline: headline.into(),
            action: action.into(),
            steps: steps.map(|(done, total, cur)| TaskSteps { done, total, current: cur.into(), ..Default::default() }),
            status,
            outcome: String::new(),
            started_at: now - started_ago,
            updated_at: now - finished_ago.unwrap_or(0),
            finished_at: finished_ago.map(|a| now - a),
            acknowledged: false,
            pid: None,
            source: "demo".into(),
        }
    }
    vec![
        task(now, "demo-s1", "Claude Code", "photo-diary", "发布相册小程序",
            "要运行 npm publish 发布 1.2.0 吗？", "$ npm publish",
            AgentStatus::Waiting, 26 * 60, None, Some((4, 5, "发布到 npm"))),
        task(now, "demo-s2", "Codex", "weather-kit", "离线缓存",
            "缓存层已经换成 SQLite，正在补回归测试。", "$ cargo test",
            AgentStatus::Working, 18 * 60, None, Some((3, 5, "补齐离线缓存测试"))),
        task(now, "demo-s3", "Antigravity", "web-studio", "仪表盘改版",
            "折线图换成了渐变填充，正在调暗色模式。", "修改 Dashboard.tsx",
            AgentStatus::Working, 9 * 60, None, Some((2, 4, "暗色模式配色"))),
        task(now, "demo-s4", "Cindy", "travel-notes", "行程页地图",
            "行程页的地图标注已经全部补齐。", "",
            AgentStatus::Done, 40 * 60, Some(6 * 60), None),
        task(now, "demo-s5", "Codex", "core-api", "支付风控测试",
            "测试超时：风控规则第 3 条用例没有返回。", "$ pytest tests/risk",
            AgentStatus::Error, 12 * 60, Some(2 * 60), None),
    ]
}

/// Codex, Antigravity and Claude Code with comfortable, realistic headroom.
pub fn showcase_quotas(now: i64) -> Vec<ProviderQuota> {
    vec![        ProviderQuota {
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
            status_reason: "演示数据".into(),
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
            status_reason: "演示数据".into(),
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
            status_reason: "演示数据".into(),
        },
    ]
}
