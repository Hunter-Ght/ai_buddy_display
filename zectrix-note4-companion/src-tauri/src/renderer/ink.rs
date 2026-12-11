//! The shared job model every board-style layout reads: which of your parallel jobs (Cindy,
//! Antigravity, Claude Code, several Codex sessions…) needs you, which are still going, and which
//! are finished so you can go back and look. Jobs sort by that priority:
//! needs you (waiting) → failed → finished-but-unseen → running → already seen.

use chrono::{DateTime, Datelike, Local, Utc};

use crate::models::{AgentStatus, AgentTask, RenderContext};

// ---------------------------------------------------------------------------
// Job model: what each board shows, in priority order
// ---------------------------------------------------------------------------

/// What a finished turn that wasn't a real finish says instead of "完成" (see `finish`):
/// a quick answer, or a stop in the middle of its own checklist.
pub(super) fn quiet_end(t: &AgentTask) -> Option<String> {
    match t.outcome.as_str() {
        "reply" => Some("已回复".into()),
        "paused" => Some(match t.steps.as_ref() {
            Some(s) => format!("停在 {}/{}", s.done, s.total),
            None => "停在中途".into(),
        }),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Lane {
    NeedsYou,
    Failed,
    Fresh,
    Running,
    Seen,
}

pub(super) struct Job<'a> {
    pub(super) t: &'a AgentTask,
    pub(super) lane: Lane,
}

impl Job<'_> {
    /// "Codex · ai_display" — the workspace tells parallel sessions of one agent apart.
    pub(super) fn who(&self) -> String {
        let ws = self.t.workspace.trim();
        if ws.is_empty() || ws == "-" {
            self.t.agent.clone()
        } else {
            format!("{} · {}", self.t.agent, ws)
        }
    }

    pub(super) fn title(&self) -> &str {
        let t = self.t.title.trim();
        if t.is_empty() {
            "未命名任务"
        } else {
            t
        }
    }

    pub(super) fn detail(&self) -> &str {
        self.t.detail.trim()
    }
}

/// Counts are kept for tests and future boards; the layouts read `jobs` and `done_today`.
#[allow(dead_code)]
pub(super) struct Board<'a> {
    pub(super) jobs: Vec<Job<'a>>,
    pub(super) running: usize,
    pub(super) waiting: usize,
    pub(super) failed: usize,
    pub(super) fresh: usize,
    pub(super) done_today: usize,
}

pub(super) fn board(ctx: &RenderContext) -> Board<'_> {
    let now = ctx.now_ts;
    let day_start = local(now)
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(Local).single())
        .map(|d| d.timestamp())
        .unwrap_or(now - 86_400);
    let mut jobs: Vec<Job> = ctx
        .tasks
        .iter()
        .filter_map(|t| {
            let lane = match t.status {
                AgentStatus::Waiting => Lane::NeedsYou,
                AgentStatus::Working => Lane::Running,
                AgentStatus::Error if !t.acknowledged => Lane::Failed,
                AgentStatus::Done if !t.acknowledged => Lane::Fresh,
                AgentStatus::Done | AgentStatus::Error => {
                    // Already seen: keep today's for context, drop older ones.
                    if t.finished_at.unwrap_or(t.updated_at) < day_start {
                        return None;
                    }
                    Lane::Seen
                }
                AgentStatus::Idle => return None,
            };
            Some(Job { t, lane })
        })
        .collect();
    jobs.sort_by(|a, b| {
        a.lane.cmp(&b.lane).then_with(|| match a.lane {
            // Longest-running first; others most recent first.
            Lane::Running => a.t.started_at.cmp(&b.t.started_at),
            _ => b.t.updated_at.cmp(&a.t.updated_at),
        })
    });
    let count = |l: Lane| jobs.iter().filter(|j| j.lane == l).count();
    let done_today = ctx
        .tasks
        .iter()
        .filter(|t| t.status == AgentStatus::Done && t.finished_at.unwrap_or(t.updated_at) >= day_start)
        .count();
    Board {
        running: count(Lane::Running),
        waiting: count(Lane::NeedsYou),
        failed: count(Lane::Failed),
        fresh: count(Lane::Fresh),
        done_today,
        jobs,
    }
}

// ---------------------------------------------------------------------------
// Shared drawing
// ---------------------------------------------------------------------------

pub(super) fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

pub(super) fn hhmm(ts: i64) -> String {
    local(ts).format("%H:%M").to_string()
}

pub(super) fn weekday(ts: i64) -> &'static str {
    ["周一", "周二", "周三", "周四", "周五", "周六", "周日"][local(ts).weekday().num_days_from_monday() as usize]
}

// ---------------------------------------------------------------------------
// 1. 三栏看板
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 2. 泳道卷轴
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 3. 印章名册
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 4. 方格茶席
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DeviceState, EInkTheme, GiftCardConfig, PageKind};

    fn task(id: &str, status: AgentStatus, ack: bool, start: i64, now: i64) -> AgentTask {
        AgentTask {
            id: id.into(),
            agent: "Codex".into(),
            workspace: format!("ws-{id}"),
            title: format!("任务 {id}"),
            detail: String::new(),
            status,
            started_at: now - start,
            updated_at: now - 60,
            finished_at: matches!(status, AgentStatus::Done | AgentStatus::Error).then_some(now - 60),
            acknowledged: ack,
            pid: None,
            source: "test".into(),
            ..Default::default()
        }
    }

    fn ctx(theme: EInkTheme, tasks: Vec<AgentTask>, now: i64) -> RenderContext {
        RenderContext {
            page: PageKind::Overview,
            theme,
            anim_frame: 0,
            now_ts: now,
            device: DeviceState::default(),
            tasks,
            active_quotas: vec![],
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        }
    }

    #[test]
    fn jobs_needing_you_come_first_and_seen_work_last() {
        let now = 1_800_000_000 + 12 * 3600; // midday, so "today" holds everything
        let c = ctx(
            EInkTheme::Board,
            vec![
                task("run", AgentStatus::Working, false, 600, now),
                task("seen", AgentStatus::Done, true, 900, now),
                task("fresh", AgentStatus::Done, false, 900, now),
                task("err", AgentStatus::Error, false, 900, now),
                task("wait", AgentStatus::Waiting, false, 900, now),
                task("idle", AgentStatus::Idle, false, 900, now),
            ],
            now,
        );
        let b = board(&c);
        let order: Vec<&str> = b.jobs.iter().map(|j| j.t.id.as_str()).collect();
        assert_eq!(order, ["wait", "err", "fresh", "run", "seen"]);
        assert_eq!((b.waiting, b.failed, b.fresh, b.running), (1, 1, 1, 1));
    }
}
