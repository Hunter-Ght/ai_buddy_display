//! Follows WorkBuddy (Tencent's desktop agent) read-only, like the Antigravity watcher.
//!
//! What WorkBuddy keeps under `~/.workbuddy/`:
//! - `workbuddy.db`, table `sessions`: title, `status`, `updated_at` / `last_activity_at` (ms).
//!   Observed lifecycle (2026-12, WorkBuddy 5.11): `working` while a turn runs, `pending` while an
//!   approval dialog waits for the user, `active` once the turn has ended (chat still open),
//!   `completed` for closed sessions. `Pending` / `Completed` (capitalised) are older sessions.
//! - `projects/<dir>/<session>.jsonl`: the transcript, Responses-API style items: `message`
//!   (role + `input_text` / `output_text`), `function_call` (name, JSON `arguments`, `callId`),
//!   `function_call_result` (`callId`, output), `acp-terminal-state` (`stopReason`) at turn end.
//! - `tasks/<session>/<n>.json`: its own checklist (`subject`, `activeForm`, `status`).
//! - `session_usage.credit_json`: credits spent per request; the keys are time-ordered request
//!   ids whose first 12 hex digits are the request time in ms.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chrono::{Datelike, Local, TimeZone, Utc};
use serde_json::Value;

use crate::agent_text::{self, ACTION_MAX, HEADLINE_MAX, TITLE_MAX};
use crate::antigravity_watcher::query;
use crate::events_server::IncomingAgentEvent;
use crate::models::{AgentStatus, TaskSteps};

/// A `working` session this quiet is treated as finished (WorkBuddy was quit mid-turn).
const WORKING_STALE_SECS: i64 = 30 * 60;
const TRANSCRIPT_READ_MAX: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    id: String,
    cwd: String,
    title: String,
    status: String,
    updated_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Turn {
    said: Option<String>,
    prompt: Option<String>,
    action: Option<String>,
    /// The tool call still waiting for a result (the one an approval dialog is about).
    open_call: Option<String>,
    stop_reason: Option<String>,
    rejected: bool,
}

fn rows(db: &Path, since_ms: i64) -> Vec<Row> {
    let sql = format!(
        "SELECT id, cwd, COALESCE(NULLIF(custom_title,''), title, '') AS t, status, \
         COALESCE(updated_at, 0) AS u FROM sessions \
         WHERE COALESCE(deleted_at, -1) <= 0 AND COALESCE(is_background_automation, 0) = 0 \
         AND updated_at > {since_ms} ORDER BY updated_at DESC LIMIT 6"
    );
    query(db, &sql)
        .unwrap_or_default()
        .into_iter()
        .map(|r| Row {
            id: r["id"].as_str().unwrap_or("").to_string(),
            cwd: r["cwd"].as_str().unwrap_or("").to_string(),
            title: r["t"].as_str().unwrap_or("").to_string(),
            status: r["status"].as_str().unwrap_or("").to_string(),
            updated_ms: r["u"].as_i64().unwrap_or(0),
        })
        .filter(|r| !r.id.is_empty())
        .collect()
}

/// `projects/*/<id>.jsonl`; the folder name is derived from the cwd, so just look for the file.
fn transcript_path(root: &Path, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.jsonl");
    fs::read_dir(root.join("projects"))
        .ok()?
        .flatten()
        .map(|e| e.path().join(&name))
        .find(|p| p.is_file())
}

fn read_tail(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let start = size.saturating_sub(TRANSCRIPT_READ_MAX);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut raw = Vec::new();
    f.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    Some(if start > 0 {
        text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default()
    } else {
        text
    })
}

/// What the user actually typed: WorkBuddy wraps it in `<user_query>` after its context blocks.
fn user_text(content: &Value) -> Option<String> {
    let text: String = content
        .as_array()?
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let q = match (text.rfind("<user_query>"), text.rfind("</user_query>")) {
        (Some(a), Some(b)) if b > a => text[a + "<user_query>".len()..b].to_string(),
        _ if text.trim_start().starts_with('<') => return None, // context only
        _ => text,
    };
    let t = agent_text::clean_text(&q, HEADLINE_MAX);
    (!t.is_empty()).then_some(t)
}

fn assistant_text(content: &Value) -> Option<String> {
    let text: String = content
        .as_array()?
        .iter()
        .filter(|c| c["type"].as_str() == Some("output_text"))
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let t = agent_text::clean_text(&text, HEADLINE_MAX);
    (!t.is_empty()).then_some(t)
}

/// The current turn (everything after the last real user message).
fn read_turn(text: &str) -> Turn {
    let mut turn = Turn::default();
    let mut open: HashMap<String, String> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        match v["type"].as_str().unwrap_or("") {
            "message" => match v["role"].as_str() {
                Some("user") => {
                    if let Some(p) = user_text(&v["content"]) {
                        turn = Turn { prompt: Some(p), ..Default::default() };
                        open.clear();
                        order.clear();
                    }
                }
                Some("assistant") => {
                    if let Some(s) = assistant_text(&v["content"]) {
                        turn.said = Some(s);
                    }
                }
                _ => {}
            },
            "function_call" => {
                let name = v["name"].as_str().unwrap_or("");
                let args = v["arguments"]
                    .as_str()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .unwrap_or(Value::Null);
                let action = agent_text::tool_action(name, &args);
                if !action.is_empty() {
                    turn.action = Some(action.clone());
                }
                if let Some(id) = v["callId"].as_str() {
                    open.insert(id.to_string(), action);
                    order.push(id.to_string());
                }
                turn.stop_reason = None;
            }
            "function_call_result" => {
                if let Some(id) = v["callId"].as_str() {
                    open.remove(id);
                }
                let out = v["output"]["text"].as_str().unwrap_or("");
                if out.contains("Permission request rejected by user") {
                    turn.rejected = true;
                }
            }
            "acp-terminal-state" => {
                turn.stop_reason = v["stopReason"].as_str().map(str::to_string);
                open.clear();
            }
            _ => {}
        }
    }
    turn.open_call = order.iter().rev().find_map(|id| open.get(id).cloned());
    turn
}

/// `tasks/<id>/*.json`: its own checklist.
fn read_steps(root: &Path, id: &str) -> Option<TaskSteps> {
    let dir = root.join("tasks").join(id);
    let mut items: Vec<(u64, Value)> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let n: u64 = p.file_stem()?.to_str()?.parse().ok()?;
            let v: Value = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
            Some((n, v))
        })
        .collect();
    items.sort_by_key(|(n, _)| *n);
    let items: Vec<&Value> = items
        .iter()
        .map(|(_, v)| v)
        .filter(|v| !matches!(v["status"].as_str(), Some("deleted") | Some("cancelled")))
        .collect();
    let total = items.len() as u32;
    if total < 2 {
        return None;
    }
    let done = items.iter().filter(|v| v["status"].as_str() == Some("completed")).count() as u32;
    let current = items
        .iter()
        .find(|v| v["status"].as_str() == Some("in_progress"))
        .or_else(|| items.iter().find(|v| v["status"].as_str() != Some("completed")))
        .and_then(|v| v["activeForm"].as_str().or_else(|| v["subject"].as_str()))
        .map(|s| agent_text::clean_text(s, ACTION_MAX))
        .unwrap_or_default();
    let doing = items.iter().any(|v| v["status"].as_str() == Some("in_progress"));
    Some(TaskSteps { done, total, current, doing })
}

fn decide(status: &str, turn: &Turn, quiet_secs: i64) -> AgentStatus {
    match status {
        "pending" => AgentStatus::Waiting,
        "working" if quiet_secs < WORKING_STALE_SECS => AgentStatus::Working,
        "working" => AgentStatus::Done,
        "active" | "completed" => match turn.stop_reason.as_deref() {
            Some(r) if r.contains("error") || r.contains("fail") => AgentStatus::Error,
            _ => AgentStatus::Done,
        },
        _ => AgentStatus::Done,
    }
}

/// Workspace label: WorkBuddy's scratch folders are timestamps, which say nothing.
fn workspace_of(cwd: &str) -> String {
    let base = Path::new(cwd).file_name().and_then(|s| s.to_str()).unwrap_or("");
    let stamp = !base.is_empty() && base.chars().all(|c| c.is_ascii_digit() || c == '-');
    if base.is_empty() || stamp {
        "WorkBuddy".into()
    } else {
        base.to_string()
    }
}

struct Seen {
    /// What was last sent (None: nothing yet).
    sig: Option<(String, i64, AgentStatus, String)>,
    /// Transcript file stamp (mtime, size) the cached turn was read at.
    stamp: (u64, u64),
    turn: Turn,
}

fn stamp(p: &Path) -> (u64, u64) {
    fs::metadata(p)
        .ok()
        .map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            (t, m.len())
        })
        .unwrap_or((0, 0))
}

pub struct WorkBuddyWatcher {
    root: PathBuf,
    seen: HashMap<String, Seen>,
    seeded: bool,
    window: i64,
    /// Database stamp at the last full read: unchanged → skip (a query is a sqlite3 process),
    /// but read fully at least every 30 s so a quiet "working" session can time out.
    last_read: Option<((u128, u64, u128, u64), std::time::Instant)>,
}

impl WorkBuddyWatcher {
    /// `root` is `~/.workbuddy`.
    pub fn new(root: PathBuf) -> Self {
        Self { root, seen: HashMap::new(), seeded: false, window: 86_400, last_read: None }
    }

    pub fn with_window(mut self, secs: i64) -> Self {
        self.window = secs;
        self
    }

    pub fn scan(&mut self) -> Vec<IncomingAgentEvent> {
        let db = self.root.join("workbuddy.db");
        if !db.is_file() {
            return Vec::new();
        }
        // WorkBuddy bumps the session row on every step, so an unchanged database means nothing
        // new to read.
        let db_stamp = crate::cindy_watcher::precise_stamp(&db);
        if let Some((m, at)) = &self.last_read {
            if *m == db_stamp && at.elapsed() < std::time::Duration::from_secs(30) {
                return Vec::new();
            }
        }
        self.last_read = Some((db_stamp, std::time::Instant::now()));
        let now = Utc::now().timestamp();
        let list = rows(&db, (now - self.window) * 1000);
        let keep: HashSet<&str> = list.iter().map(|r| r.id.as_str()).collect();
        self.seen.retain(|k, _| keep.contains(k.as_str()));

        let mut events = Vec::new();
        for r in &list {
            let path = transcript_path(&self.root, &r.id);
            let st = path.as_deref().map(stamp).unwrap_or((0, 0));
            let entry = self.seen.entry(r.id.clone()).or_insert(Seen { sig: None, stamp: (u64::MAX, 0), turn: Turn::default() });
            if entry.stamp != st {
                entry.turn = path.as_deref().and_then(read_tail).as_deref().map(read_turn).unwrap_or_default();
                entry.stamp = st;
            }
            let turn = entry.turn.clone();
            let quiet = now - r.updated_ms / 1000;
            let status = decide(&r.status, &turn, quiet);
            // Also re-sent when the transcript moved on (a new sentence or action).
            let said = format!("{:?}|{:?}|{:?}", turn.said, turn.action, turn.open_call);
            let sig = (r.status.clone(), r.updated_ms, status, said);
            let first = entry.sig.is_none();
            if entry.sig.as_ref() == Some(&sig) {
                continue;
            }
            entry.sig = Some(sig);
            // On the first scan, a session finished over an hour ago is history, not news.
            if first && !self.seeded && status == AgentStatus::Done && quiet > 3600 {
                continue;
            }
            if let Some(ev) = self.event_for(r, &turn, status, now) {
                events.push(ev);
            }
        }
        self.seeded = true;
        events
    }

    fn event_for(&self, r: &Row, turn: &Turn, status: AgentStatus, now: i64) -> Option<IncomingAgentEvent> {
        let (event, headline, action) = match status {
            AgentStatus::Waiting => {
                let what = turn.open_call.clone().or_else(|| turn.action.clone());
                (
                    "waiting",
                    match &what {
                        Some(a) => format!("等你批准：{a}"),
                        None => turn.said.clone().unwrap_or_else(|| "WorkBuddy 在等你确认".into()),
                    },
                    what.unwrap_or_default(),
                )
            }
            AgentStatus::Working => (
                "working",
                turn.said.clone().or_else(|| turn.prompt.clone()).unwrap_or_else(|| "思考中…".into()),
                turn.action.clone().unwrap_or_else(|| "思考中…".into()),
            ),
            AgentStatus::Error => (
                "error",
                turn.said.clone().unwrap_or_else(|| "这一轮执行出错".into()),
                String::new(),
            ),
            _ => (
                "done",
                turn.said.clone().unwrap_or_else(|| "WorkBuddy 已回复".into()),
                String::new(),
            ),
        };
        let workspace = workspace_of(&r.cwd);
        let title = if r.title.trim().is_empty() {
            turn.prompt.clone().unwrap_or_else(|| workspace.clone())
        } else {
            agent_text::clean_text(&r.title, TITLE_MAX)
        };
        Some(IncomingAgentEvent {
            agent: "WorkBuddy".into(),
            event: event.into(),
            session_id: Some(format!("wb-{}", r.id)),
            workspace: Some(workspace),
            title: Some(title),
            detail: Some(headline.clone()),
            timestamp: Some(if status == AgentStatus::Working { now } else { r.updated_ms / 1000 }),
            headline: Some(headline),
            action: Some(action),
            steps: read_steps(&self.root, &r.id),
            ..Default::default()
        })
    }
}

// ---------------------------------------------------------------------------
// Credits
// ---------------------------------------------------------------------------

/// Credits WorkBuddy recorded locally, by when they were spent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreditUsage {
    pub today: f64,
    pub week: f64,
    pub month: f64,
    pub sessions: usize,
}

/// Request ids are time-ordered: the first 12 hex digits are the request time in ms.
fn request_time_ms(key: &str) -> Option<i64> {
    let hex = key.get(..12)?;
    let ms = i64::from_str_radix(hex, 16).ok()?;
    // Sanity: between 2020 and 2100.
    (1_577_836_800_000..4_102_444_800_000).contains(&ms).then_some(ms)
}

/// Sums `session_usage.credit_json` into today / last 7 days / this calendar month (local time).
pub fn credit_usage(root: &Path) -> Option<CreditUsage> {
    let db = root.join("workbuddy.db");
    if !db.is_file() {
        return None;
    }
    let rows = query(&db, "SELECT credit_json FROM session_usage WHERE credit_json IS NOT NULL")?;
    let now = Local::now();
    let day0 = Local
        .with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0)
        .single()?
        .timestamp_millis();
    let month0 = Local.with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0).single()?.timestamp_millis();
    let week0 = now.timestamp_millis() - 7 * 86_400_000;
    let mut u = CreditUsage::default();
    for r in rows {
        let Some(map) = r["credit_json"]
            .as_str()
            .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(s).ok())
        else {
            continue;
        };
        let mut any = false;
        for (k, v) in map {
            let (Some(ms), Some(c)) = (request_time_ms(&k), v.as_f64()) else { continue };
            if ms >= month0 {
                u.month += c;
                any = true;
            }
            if ms >= week0 {
                u.week += c;
            }
            if ms >= day0 {
                u.today += c;
            }
        }
        if any {
            u.sessions += 1;
        }
    }
    Some(u)
}

/// Start of next calendar month (local), when a monthly allowance would refill.
pub fn next_month_start() -> i64 {
    let now = Local::now();
    let (y, m) = if now.month() == 12 { (now.year() + 1, 1) } else { (now.year(), now.month() + 1) };
    Local
        .with_ymd_and_hms(y, m, 1, 0, 0, 0)
        .single()
        .map(|t| t.timestamp())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURN: &str = r#"{"type":"session-meta","sessionId":"s"}
{"type":"message","role":"user","content":[{"type":"input_text","text":"<system-reminder>ctx</system-reminder>\n<user_query>请你给我弹一个让我批准的弹窗</user_query>"}]}
{"type":"message","role":"assistant","content":[{"type":"output_text","text":"我来给你演示一下「请求批准」的弹窗效果。"}]}
{"type":"function_call","callId":"c1","name":"Bash","arguments":"{\"command\":\"whoami\",\"description\":\"查看当前用户\"}"}
{"type":"function_call_result","callId":"c1","name":"Bash","status":"completed","output":{"type":"text","text":"Stdout: alice"}}
{"type":"function_call","callId":"c2","name":"Bash","arguments":"{\"command\":\"mkdir -p ~/.aws && printf x > ~/.aws/demo.txt\"}"}
"#;

    #[test]
    fn open_call_is_what_the_approval_waits_for() {
        let t = read_turn(TURN);
        assert_eq!(t.prompt.as_deref(), Some("请你给我弹一个让我批准的弹窗"));
        assert!(t.said.as_deref().unwrap().starts_with("我来给你演示"));
        assert!(t.open_call.as_deref().unwrap().contains("mkdir"), "{:?}", t.open_call);
        assert_eq!(decide("pending", &t, 5), AgentStatus::Waiting);
        assert_eq!(decide("working", &t, 5), AgentStatus::Working);
        assert_eq!(decide("working", &t, WORKING_STALE_SECS + 1), AgentStatus::Done);
    }

    #[test]
    fn rejection_and_turn_end_close_the_turn() {
        let more = format!(
            "{TURN}{}\n{}\n{}\n",
            r#"{"type":"function_call_result","callId":"c2","name":"Bash","status":"completed","output":{"type":"text","text":"Exit Code: 13\nPermission request rejected by user"}}"#,
            r#"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"**弹窗触发了。** 请求被拒绝，命令没有执行。"}]}"#,
            r#"{"type":"acp-terminal-state","stopReason":"end_turn"}"#,
        );
        let t = read_turn(&more);
        assert!(t.rejected);
        assert_eq!(t.open_call, None);
        assert_eq!(t.said.as_deref(), Some("弹窗触发了。 请求被拒绝，命令没有执行。"));
        assert_eq!(decide("active", &t, 5), AgentStatus::Done);
    }

    #[test]
    fn steps_and_credits_and_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let tasks = root.join("tasks").join("s1");
        fs::create_dir_all(&tasks).unwrap();
        for (i, st) in [(1, "completed"), (2, "in_progress"), (3, "pending")] {
            fs::write(
                tasks.join(format!("{i}.json")),
                format!(r#"{{"subject":"步骤{i}","activeForm":"正在做步骤{i}","status":"{st}","id":"{i}"}}"#),
            )
            .unwrap();
        }
        let s = read_steps(root, "s1").unwrap();
        assert_eq!((s.done, s.total, s.current.as_str()), (1, 3, "正在做步骤2"));

        assert_eq!(request_time_ms("01a24196f8b87d4c98655e2c162cf177"), Some(1_796_396_742_840));
        assert_eq!(request_time_ms("zz"), None);

        assert_eq!(workspace_of("/Users/alice/WorkBuddy/2026-12-04-22-56-28"), "WorkBuddy");
        assert_eq!(workspace_of("/Users/alice/Downloads/g1-acq-main"), "g1-acq-main");
    }
}
