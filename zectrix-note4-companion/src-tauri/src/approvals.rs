//! 在音箱上批准: Claude Code asks "may I run this?" through its `PermissionRequest` hook; when
//! you are away from the Mac, the speaker shows the request with big 允许 / 拒绝 buttons and the
//! hook waits for your answer.
//!
//! The terminal dialog waits while the hook runs, so the hook only waits when it is worth it:
//!
//! * you used the Mac's keyboard or mouse in the last [`AWAY_SECS`] → no wait at all, the
//!   terminal asks as usual;
//! * otherwise the request goes to the speaker; the moment you touch the Mac again, the hook
//!   lets go (no decision) and the terminal dialog appears as normal;
//! * no answer within [`MAX_WAIT_SECS`] → no decision, same as before.
//!
//! No decision always means "ask in the terminal"; this never approves anything by itself.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};

/// Mac untouched for this long counts as "away".
pub const AWAY_SECS: f64 = 30.0;
/// Below Claude Code's 600 s hook timeout.
pub const MAX_WAIT_SECS: u64 = 570;

static ENABLED: AtomicBool = AtomicBool::new(true);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
/// Fires whenever the pending list changes, so the speaker scene is rebuilt.
pub static CHANGED: Notify = Notify::const_new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
}

struct Pending {
    id: String,
    agent: String,
    title: String,
    summary: String,
    workspace: String,
    since: i64,
    reply: Option<oneshot::Sender<Decision>>,
}

/// What the hook script posts: Claude Code's hook input plus the agent name.
#[derive(Debug, Deserialize)]
pub struct ApprovalRequest {
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub tool_input: Option<Value>,
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Seconds since the last keyboard / mouse / trackpad input on this Mac.
#[cfg(target_os = "macos")]
pub fn mac_idle_secs() -> f64 {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    }
    // kCGEventSourceStateCombinedSessionState = 0, kCGAnyInputEventType = ~0.
    unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) }
}

#[cfg(not(target_os = "macos"))]
pub fn mac_idle_secs() -> f64 {
    f64::MAX
}

/// "想运行命令" + "cargo test --release": what the speaker shows.
pub fn describe(tool: &str, input: &Value) -> (String, String) {
    let s = |k: &str| input.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let file = |k: &str| {
        let p = s(k);
        std::path::Path::new(&p)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or(p)
    };
    match tool {
        "Bash" => ("想运行命令".into(), s("command")),
        "Edit" | "MultiEdit" => ("想修改文件".into(), file("file_path")),
        "Write" => ("想写入文件".into(), file("file_path")),
        "NotebookEdit" => ("想修改笔记本".into(), file("notebook_path")),
        "WebFetch" => ("想打开网页".into(), s("url")),
        "WebSearch" => ("想上网搜索".into(), s("query")),
        t if t.starts_with("mcp__") => {
            let name = t.rsplit("__").next().unwrap_or(t);
            ("想使用工具".into(), name.to_string())
        }
        t => (format!("想使用 {t}"), String::new()),
    }
}

fn workspace(cwd: &str) -> String {
    std::path::Path::new(cwd)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The oldest waiting request, for the scene JSON (null when none).
pub fn scene_value() -> Value {
    let list = PENDING.lock().unwrap();
    match list.first() {
        None => Value::Null,
        Some(p) => json!({
            "id": p.id,
            "agent": p.agent,
            "title": p.title,
            "summary": p.summary,
            "ws": p.workspace,
            "since": p.since,
            "more": list.len() - 1,
        }),
    }
}

/// The speaker answered (`approve:<id>:allow|deny`).
pub fn answer(id: &str, decision: Decision) -> bool {
    let mut list = PENDING.lock().unwrap();
    let Some(i) = list.iter().position(|p| p.id == id) else { return false };
    let mut p = list.remove(i);
    drop(list);
    if let Some(tx) = p.reply.take() {
        let _ = tx.send(decision);
    }
    CHANGED.notify_one();
    true
}

fn remove(id: &str) {
    let mut list = PENDING.lock().unwrap();
    let before = list.len();
    list.retain(|p| p.id != id);
    let changed = list.len() != before;
    drop(list);
    if changed {
        CHANGED.notify_one();
    }
}

/// Hook output for a decision.
pub fn hook_output(d: Decision) -> Value {
    match d {
        Decision::Allow => json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": { "behavior": "allow" }
            }
        }),
        Decision::Deny => json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": {
                    "behavior": "deny",
                    "message": "用户在小爱音箱上拒绝了这个操作。"
                }
            }
        }),
    }
}

/// Handles one request from the hook: returns the hook's stdout JSON (`{}` = no decision).
pub async fn wait_for_speaker(req: ApprovalRequest) -> Value {
    if !enabled() || mac_idle_secs() < AWAY_SECS {
        return json!({});
    }
    let tool = req.tool_name.unwrap_or_default();
    let input = req.tool_input.unwrap_or(Value::Null);
    let (title, summary) = describe(&tool, &input);
    let id = format!("ap{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
    let (tx, mut rx) = oneshot::channel();
    PENDING.lock().unwrap().push(Pending {
        id: id.clone(),
        agent: req.agent.unwrap_or_else(|| "Claude Code".into()),
        title,
        summary,
        workspace: workspace(req.cwd.as_deref().unwrap_or("")),
        since: chrono::Utc::now().timestamp(),
        reply: Some(tx),
    });
    CHANGED.notify_one();

    let start = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_millis(700));
    loop {
        tokio::select! {
            d = &mut rx => {
                return d.map(hook_output).unwrap_or_else(|_| json!({}));
            }
            _ = tick.tick() => {
                // Back at the Mac: let the terminal ask.
                let back = start.elapsed() > Duration::from_secs(2) && mac_idle_secs() < 1.5;
                if back || start.elapsed() > Duration::from_secs(MAX_WAIT_SECS) {
                    remove(&id);
                    return json!({});
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_common_tools() {
        let (t, s) = describe("Bash", &json!({"command": "cargo test"}));
        assert_eq!((t.as_str(), s.as_str()), ("想运行命令", "cargo test"));
        let (t, s) = describe("Edit", &json!({"file_path": "/a/b/main.rs"}));
        assert_eq!((t.as_str(), s.as_str()), ("想修改文件", "main.rs"));
        let (_, s) = describe("mcp__github__create_issue", &json!({}));
        assert_eq!(s, "create_issue");
    }

    #[tokio::test]
    async fn answer_reaches_the_waiting_hook() {
        set_enabled(true);
        // Simulate "away" by skipping the idle check: push directly.
        let (tx, rx) = oneshot::channel();
        PENDING.lock().unwrap().push(Pending {
            id: "t1".into(),
            agent: "Claude Code".into(),
            title: "想运行命令".into(),
            summary: "ls".into(),
            workspace: "w".into(),
            since: 0,
            reply: Some(tx),
        });
        assert_eq!(scene_value()["id"], "t1");
        assert!(answer("t1", Decision::Deny));
        assert_eq!(rx.await.unwrap(), Decision::Deny);
        assert!(scene_value().is_null());
        assert_eq!(hook_output(Decision::Allow)["hookSpecificOutput"]["decision"]["behavior"], "allow");
    }
}
