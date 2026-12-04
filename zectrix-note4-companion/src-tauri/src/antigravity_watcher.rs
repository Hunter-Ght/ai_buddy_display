//! Zero-config, read-only watcher for Antigravity conversations.
//!
//! Antigravity keeps one SQLite database per conversation in
//! `~/.gemini/antigravity/conversations/<id>.db`. Each row of `steps` is one step of the agent
//! (user input, model reply, tool call…) stored as a protobuf blob. We only pull a handful of
//! fields out of it — the user's request, what the model said, the tool it ran (with the one-line
//! `toolSummary` Antigravity writes for every call) and its `update_steps` checklist — without a
//! schema, by walking the protobuf wire format along known field paths.

use chrono::Utc;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use crate::agent_text::{self, StepTracker};
use crate::events_server::IncomingAgentEvent;
use crate::models::{AgentStatus, TaskSteps};
use crate::quota::run_with_timeout;

// Step types and statuses seen in Antigravity's databases.
const STEP_USER_INPUT: i64 = 14;
const STEP_MODEL_REPLY: i64 = 15;
const STEP_TOOL_CALL: i64 = 132;
const STATUS_DONE: i64 = 3;
/// A command left running in the background.
const STATUS_BACKGROUND: i64 = 6;
const STATUS_FAILED: i64 = 7;

/// After the model's last reply, this much quiet means the turn is over.
const TURN_END_QUIET_SECS: i64 = 45;
/// Between steps (waiting on the model) for longer than this, the conversation is left alone.
const BETWEEN_STEPS_STALE_SECS: i64 = 10 * 60;
/// A step still marked in progress for longer than this is treated as abandoned.
const IN_PROGRESS_STALE_SECS: i64 = 30 * 60;

// ---------------------------------------------------------------------------
// Protobuf wire format
// ---------------------------------------------------------------------------

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut r: u64 = 0;
    let mut shift = 0;
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        if shift < 64 {
            r |= ((c & 0x7f) as u64) << shift;
        }
        if c < 0x80 {
            return Some(r);
        }
        shift += 7;
        if shift > 70 {
            return None;
        }
    }
}

enum Field<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

/// Top-level fields of one message, in order. Stops quietly at anything malformed.
fn fields(b: &[u8]) -> Vec<(u32, Field<'_>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(key) = varint(b, &mut i) else { break };
        let (num, wire) = ((key >> 3) as u32, key & 7);
        match wire {
            0 => match varint(b, &mut i) {
                Some(v) => out.push((num, Field::Int(v))),
                None => break,
            },
            1 => i += 8,
            5 => i += 4,
            2 => {
                let Some(len) = varint(b, &mut i) else { break };
                let end = i.saturating_add(len as usize);
                if end > b.len() {
                    break;
                }
                out.push((num, Field::Bytes(&b[i..end])));
                i = end;
            }
            _ => break,
        }
    }
    out
}

/// The bytes at a field path, e.g. `[20, 1]` = field 1 inside field 20 (first match each level).
fn bytes_at<'a>(b: &'a [u8], path: &[u32]) -> Option<&'a [u8]> {
    let (first, rest) = path.split_first()?;
    for (num, f) in fields(b) {
        if num == *first {
            if let Field::Bytes(inner) = f {
                if rest.is_empty() {
                    return Some(inner);
                }
                if let Some(found) = bytes_at(inner, rest) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn string_at(b: &[u8], path: &[u32]) -> Option<String> {
    bytes_at(b, path)
        .and_then(|x| std::str::from_utf8(x).ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg_attr(not(test), allow(dead_code))]
fn int_at(b: &[u8], path: &[u32]) -> Option<u64> {
    let (last, parents) = path.split_last()?;
    let msg = if parents.is_empty() { b } else { bytes_at(b, parents)? };
    fields(msg).into_iter().find_map(|(n, f)| match f {
        Field::Int(v) if n == *last => Some(v),
        _ => None,
    })
}

fn unhex(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let val = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    };
    b.chunks_exact(2).map(|p| (val(p[0]) << 4) | val(p[1])).collect()
}

// ---------------------------------------------------------------------------
// Reading one conversation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct Snapshot {
    workspace: String,
    title: String,
    latest_idx: i64,
    latest_type: i64,
    latest_status: i64,
    latest_error: Option<String>,
    said: Option<String>,
    prompt: Option<String>,
    action: Option<String>,
    steps: Option<TaskSteps>,
}

fn file_mtime(p: &Path) -> u64 {
    fs::metadata(p)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sidecar(db: &Path, suffix: &str) -> PathBuf {
    let mut os = db.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// Last write to the conversation, counting its write-ahead log.
fn effective_mtime(db: &Path) -> u64 {
    file_mtime(db).max(file_mtime(&sidecar(db, "-wal")))
}

/// Read-only query. While Antigravity has the database open (a `-wal` file exists) a normal
/// read-only connection sees its latest writes; when it is closed, a read-only connection cannot
/// create the shared-memory file, so the database is opened as immutable instead.
pub(crate) fn query(db: &Path, sql: &str) -> Option<Vec<Value>> {
    let live = sidecar(db, "-wal").is_file();
    let path = db.to_string_lossy().replace('?', "%3f").replace('#', "%23");
    let uris = if live {
        [format!("file:{path}?mode=ro"), format!("file:{path}?immutable=1")]
    } else {
        [format!("file:{path}?immutable=1"), format!("file:{path}?mode=ro")]
    };
    for uri in uris {
        let mut cmd = Command::new("/usr/bin/sqlite3");
        cmd.arg("-cmd").arg(".timeout 400").arg("-json").arg(&uri).arg(sql);
        if let Some(out) = run_with_timeout(&mut cmd, Duration::from_secs(3)) {
            let text = String::from_utf8_lossy(&out);
            let t = text.trim();
            if t.is_empty() {
                return Some(Vec::new());
            }
            if let Ok(rows) = serde_json::from_str::<Vec<Value>>(t) {
                return Some(rows);
            }
        }
    }
    None
}

const LOOKBACK: usize = 40;

fn read_snapshot(db: &Path) -> Option<Snapshot> {
    let sql = format!(
        r#"
SELECT 'meta' AS k, 0 AS idx, 0 AS t, 0 AS st, hex(data) AS p FROM (SELECT data FROM trajectory_metadata_blob LIMIT 1)
UNION ALL
SELECT 'first', idx, step_type, status, hex(step_payload) FROM (SELECT * FROM steps WHERE step_type = {STEP_USER_INPUT} ORDER BY idx ASC LIMIT 1)
UNION ALL
SELECT 'plan', idx, step_type, status, hex(step_payload) FROM (SELECT * FROM steps WHERE step_type = {STEP_TOOL_CALL} AND instr(step_payload, CAST('update_steps' AS BLOB)) > 0 ORDER BY idx DESC LIMIT 1)
UNION ALL
SELECT 'step', idx, step_type, status, CASE WHEN length(step_payload) < 400000 THEN hex(step_payload) ELSE '' END FROM (SELECT * FROM steps ORDER BY idx DESC LIMIT {LOOKBACK});
"#
    );
    let rows = query(db, &sql)?;
    let mut snap = Snapshot::default();
    let mut got_latest = false;
    let mut turn_closed = false;
    for r in &rows {
        let kind = r["k"].as_str().unwrap_or("");
        let payload = unhex(r["p"].as_str().unwrap_or(""));
        let t = r["t"].as_i64().unwrap_or(0);
        let st = r["st"].as_i64().unwrap_or(0);
        match kind {
            "meta" => {
                let uri = string_at(&payload, &[1, 1]).or_else(|| string_at(&payload, &[7]));
                if let Some(uri) = uri {
                    let p = uri.trim_start_matches("file://");
                    snap.workspace = Path::new(p)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
            "first" => {
                if let Some(text) = string_at(&payload, &[19, 2]) {
                    snap.title = agent_text::clean_text(&text, agent_text::TITLE_MAX);
                }
            }
            "plan" => {
                if let Some(args) = string_at(&payload, &[5, 4, 3]) {
                    if let Ok(v) = serde_json::from_str::<Value>(&args) {
                        let mut tracker = StepTracker::default();
                        tracker.feed_tool("update_steps", &v);
                        snap.steps = tracker.steps();
                    }
                }
            }
            "step" => {
                if !got_latest {
                    got_latest = true;
                    snap.latest_idx = r["idx"].as_i64().unwrap_or(0);
                    snap.latest_type = t;
                    snap.latest_status = st;
                    if st == STATUS_FAILED {
                        snap.latest_error = string_at(&payload, &[31, 2])
                            .map(|e| agent_text::clean_text(&e, agent_text::HEADLINE_MAX));
                    }
                }
                if turn_closed {
                    continue;
                }
                match t {
                    STEP_USER_INPUT => {
                        if let Some(text) = string_at(&payload, &[19, 2]) {
                            let p = agent_text::clean_text(&text, agent_text::HEADLINE_MAX);
                            if !p.is_empty() {
                                snap.prompt = Some(p);
                            }
                        }
                        turn_closed = true;
                    }
                    STEP_MODEL_REPLY if snap.said.is_none() => {
                        if let Some(text) = string_at(&payload, &[20, 1]) {
                            let s = agent_text::clean_text(&text, agent_text::HEADLINE_MAX);
                            if !s.is_empty() {
                                snap.said = Some(s);
                            }
                        }
                    }
                    STEP_TOOL_CALL if snap.action.is_none() => {
                        if let Some(name) = string_at(&payload, &[5, 4, 2]) {
                            let args = string_at(&payload, &[5, 4, 3])
                                .and_then(|a| serde_json::from_str::<Value>(&a).ok())
                                .unwrap_or(Value::Null);
                            snap.action = Some(agent_text::tool_action(&name, &args));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // Subagent conversations (spawned by the main one) never have a user input step; the main
    // conversation already shows their work.
    let has_user_input = rows.iter().any(|r| r["k"].as_str() == Some("first"));
    if !got_latest || !has_user_input {
        return None;
    }
    Some(snap)
}

/// The conversation's state from its newest step and how long it has been quiet.
fn decide(s: &Snapshot, quiet_secs: i64) -> AgentStatus {
    let in_progress = !matches!(s.latest_status, STATUS_DONE | STATUS_BACKGROUND | STATUS_FAILED);
    if in_progress {
        return if quiet_secs < IN_PROGRESS_STALE_SECS {
            AgentStatus::Working
        } else {
            AgentStatus::Done
        };
    }
    if quiet_secs <= TURN_END_QUIET_SECS {
        return AgentStatus::Working;
    }
    if s.latest_type == STEP_MODEL_REPLY {
        return AgentStatus::Done;
    }
    if s.latest_status == STATUS_FAILED {
        return AgentStatus::Error;
    }
    if quiet_secs < BETWEEN_STEPS_STALE_SECS {
        AgentStatus::Working
    } else {
        AgentStatus::Done
    }
}

// ---------------------------------------------------------------------------
// Watcher
// ---------------------------------------------------------------------------

struct Cached {
    mtime: u64,
    snap: Snapshot,
    sent: Option<(i64, i64, AgentStatus)>,
}

pub struct AntigravityWatcher {
    conversations: PathBuf,
    cache: HashMap<PathBuf, Cached>,
    seeded: bool,
    window: i64,
}

impl AntigravityWatcher {
    /// `root` is `~/.gemini/antigravity`.
    pub fn new(root: PathBuf) -> Self {
        Self {
            conversations: root.join("conversations"),
            cache: HashMap::new(),
            seeded: false,
            window: 86_400,
        }
    }

    /// How old a conversation may be and still be read (default one day).
    pub fn with_window(mut self, secs: i64) -> Self {
        self.window = secs;
        self
    }

    pub fn scan(&mut self) -> Vec<IncomingAgentEvent> {
        let Ok(entries) = fs::read_dir(&self.conversations) else {
            return Vec::new();
        };
        let now = Utc::now().timestamp();
        let mut dbs: Vec<(u64, PathBuf)> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "db"))
            .map(|p| (effective_mtime(&p), p))
            .filter(|(m, _)| now.saturating_sub(*m as i64) < self.window)
            .collect();
        dbs.sort_by(|a, b| b.0.cmp(&a.0));
        dbs.truncate(6);
        self.cache.retain(|p, _| dbs.iter().any(|(_, x)| x == p));

        let mut events = Vec::new();
        for (mtime, db) in dbs {
            let fresh = self.cache.get(&db).map_or(true, |c| c.mtime != mtime);
            if fresh {
                let Some(snap) = read_snapshot(&db) else { continue };
                let sent = self.cache.get(&db).and_then(|c| c.sent);
                self.cache.insert(db.clone(), Cached { mtime, snap, sent });
            }
            let Some(entry) = self.cache.get_mut(&db) else { continue };
            let quiet = now.saturating_sub(mtime as i64);
            let status = decide(&entry.snap, quiet);
            let sig = (entry.snap.latest_idx, entry.snap.latest_status, status);
            if entry.sent == Some(sig) {
                continue;
            }
            let first = entry.sent.is_none();
            entry.sent = Some(sig);
            // On the first scan, a conversation finished long ago is history, not news.
            if first && !self.seeded && status != AgentStatus::Working && quiet > 3600.max(self.window - 86_400 + 3600) {
                continue;
            }

            let s = &entry.snap;
            let (event, headline, action) = match status {
                AgentStatus::Working => (
                    "working",
                    s.said.clone().or_else(|| s.prompt.clone()).unwrap_or_else(|| "思考中…".into()),
                    s.action.clone().unwrap_or_else(|| "思考中…".into()),
                ),
                AgentStatus::Error => (
                    "error",
                    s.latest_error.clone().unwrap_or_else(|| "本轮执行出错".into()),
                    String::new(),
                ),
                _ => (
                    "done",
                    s.said.clone().unwrap_or_else(|| "Antigravity 已回复".into()),
                    String::new(),
                ),
            };
            let id = db
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or("conversation")
                .to_string();
            let workspace = if s.workspace.is_empty() { "Antigravity".to_string() } else { s.workspace.clone() };
            events.push(IncomingAgentEvent {
                agent: "Antigravity".into(),
                event: event.into(),
                session_id: Some(format!("agy-{id}")),
                workspace: Some(workspace.clone()),
                title: Some(if s.title.is_empty() { workspace } else { s.title.clone() }),
                detail: Some(headline.clone()),
                timestamp: Some(if status == AgentStatus::Working { now } else { mtime as i64 }),
                headline: Some(headline),
                action: Some(action),
                steps: s.steps.clone(),
                ..Default::default()
            });
        }
        self.seeded = true;
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_varint(out: &mut Vec<u8>, mut v: usize) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }

    fn pb_bytes(num: u32, inner: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put_varint(&mut out, ((num << 3) | 2) as usize);
        put_varint(&mut out, inner.len());
        out.extend_from_slice(inner);
        out
    }

    #[test]
    fn reads_nested_fields() {
        let reply = pb_bytes(20, &pb_bytes(1, "测试全部通过".as_bytes()));
        let mut msg = vec![0x08, 15]; // field 1 = 15
        msg.extend(reply);
        assert_eq!(string_at(&msg, &[20, 1]).as_deref(), Some("测试全部通过"));
        assert_eq!(int_at(&msg, &[1]), Some(15));
        let tool = pb_bytes(5, &pb_bytes(4, &[pb_bytes(2, b"run_command"), pb_bytes(3, br#"{"toolSummary":"Run tests"}"#)].concat()));
        assert_eq!(string_at(&tool, &[5, 4, 2]).as_deref(), Some("run_command"));
    }

    #[test]
    fn turn_state_from_last_step() {
        let mut s = Snapshot { latest_type: STEP_MODEL_REPLY, latest_status: STATUS_DONE, ..Default::default() };
        assert_eq!(decide(&s, 5), AgentStatus::Working);
        assert_eq!(decide(&s, 120), AgentStatus::Done);
        s.latest_type = STEP_TOOL_CALL;
        assert_eq!(decide(&s, 120), AgentStatus::Working);
        s.latest_status = 1;
        assert_eq!(decide(&s, 600), AgentStatus::Working);
        s.latest_status = STATUS_FAILED;
        assert_eq!(decide(&s, 120), AgentStatus::Error);
    }
}
