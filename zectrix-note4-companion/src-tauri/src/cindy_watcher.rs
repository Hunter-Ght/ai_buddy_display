use chrono::Utc;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, UNIX_EPOCH};

use crate::events_server::IncomingAgentEvent;
use crate::agent_text;
use crate::models::{AgentStatus, TaskSteps};
use crate::quota::run_with_timeout;

/// Discover all candidate Cindy SQLite databases across BOTH standard open-source
/// `makecindy/cindy` (`Cindy`, `CindyCN`, `CindyDev`, `cindy.db`, `cindy-local.db`)
/// and customized/global builds (`CindyGlobal`, `cindy-<ownerId>.db`), sorted
/// freshest-first using `max(mtime(db), mtime(db-wal))`.
pub fn find_cindy_dbs(home: &Path) -> Vec<PathBuf> {
    let app_support = home.join("Library/Application Support");
    let mut dirs_to_scan = Vec::new();
    if let Ok(entries) = fs::read_dir(&app_support) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if lower.starts_with("cindy") || lower.contains(".cindy") {
                dirs_to_scan.push(path);
            }
        }
    }

    let mut candidates: Vec<(u64, PathBuf)> = Vec::new();
    for dir in dirs_to_scan {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let is_db_ext = lower.ends_with(".db") || lower.ends_with(".sqlite");
            if !is_db_ext {
                continue;
            }
            // Skip backups, lock files, Chromium/Electron internal stores, and non-Cindy dbs
            if lower.contains(".bak")
                || lower.contains("lock")
                || lower.contains("device-link")
                || lower.contains("cookies")
                || lower.contains("dips")
                || lower.contains("sharedstorage")
                || lower.contains("trust")
            {
                continue;
            }
            if !(lower == "cindy.db"
                || lower == "cindy.sqlite"
                || lower.starts_with("cindy-")
                || lower.starts_with("cindy_")
                || lower == "local.db")
            {
                continue;
            }

            let mtime = effective_sqlite_mtime(&path);
            candidates.push((mtime, path));
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().map(|(_, p)| p).collect()
}

pub fn find_cindy_db(home: &Path) -> Option<PathBuf> {
    find_cindy_dbs(home).into_iter().next()
}

/// In SQLite WAL mode, active writes update `<db>-wal` long before checkpointing the main `.db`.
fn effective_sqlite_mtime(db_path: &Path) -> u64 {
    let file_mtime = |p: &Path| -> u64 {
        fs::metadata(p)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    };
    let mut best = file_mtime(db_path);
    let mut wal_os = db_path.as_os_str().to_os_string();
    wal_os.push("-wal");
    let wal_path = PathBuf::from(wal_os);
    best = best.max(file_mtime(&wal_path));
    best
}

pub fn is_cindy_installed(home: &Path) -> bool {
    if !find_cindy_dbs(home).is_empty() {
        return true;
    }
    if Path::new("/Applications/Cindy.app").is_dir()
        || home.join("Applications/Cindy.app").is_dir()
    {
        return true;
    }
    let app_support = home.join("Library/Application Support");
    if let Ok(entries) = fs::read_dir(&app_support) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                let lower = name.to_ascii_lowercase();
                if entry.path().is_dir() && (lower.starts_with("cindy") || lower.contains(".cindy"))
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Execute a strictly read-only SQLite query via macOS `/usr/bin/sqlite3 -readonly -json`
/// with a tight timeout so we never lock or interfere with Cindy's WAL database.
/// (mtime ns, size) of the database and of its -wal file: changes with every write, even two
/// writes within the same second.
pub(crate) fn precise_stamp(db: &Path) -> (u128, u64, u128, u64) {
    let one = |p: &Path| -> (u128, u64) {
        std::fs::metadata(p)
            .ok()
            .map(|m| {
                let t = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                (t, m.len())
            })
            .unwrap_or((0, 0))
    };
    let mut wal = db.as_os_str().to_os_string();
    wal.push("-wal");
    let (a, b) = one(db);
    let (c, d) = one(Path::new(&wal));
    (a, b, c, d)
}

/// Longest an unchanged database goes without a full read.
const FULL_READ_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

pub fn query_sqlite_json(db_path: &Path, sql: &str) -> Option<Vec<Value>> {
    let mut cmd = Command::new("/usr/bin/sqlite3");
    cmd.arg("-readonly")
        .arg("-cmd")
        .arg(".timeout 400")
        .arg("-json")
        .arg(db_path)
        .arg(sql);
    let stdout = run_with_timeout(&mut cmd, Duration::from_secs(2))?;
    let text = String::from_utf8_lossy(&stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    serde_json::from_str::<Vec<Value>>(trimmed).ok()
}

/// Schema capability flags so we cleanly support BOTH the open-source `makecindy/cindy`
/// schema (including older or lighter builds) and customized builds with extra tables/columns.
#[derive(Clone, Debug, Default)]
pub struct CindySchemaCaps {
    pub has_sessions: bool,
    pub has_messages: bool,
    pub has_subagent_runs: bool,
    pub has_usage_snapshots: bool,
    pub has_daily_spend: bool,
    pub messages_has_rewind_at: bool,
    pub subagent_has_deleted_at: bool,
    pub daily_spend_has_cost_amount: bool,
    pub daily_spend_has_cost_currency: bool,
    /// `sessions.active_turn_started_at` / `last_turn_ended_at`: Cindy's own record of whether a
    /// turn is still open. Without them we fall back to guessing from the last message.
    pub sessions_has_turn_times: bool,
    pub sessions_has_hidden_at: bool,
    pub sessions_has_archived_at: bool,
    pub sessions_has_snoozed_until: bool,
}

pub fn probe_schema_caps(db_path: &Path) -> CindySchemaCaps {
    let mut caps = CindySchemaCaps::default();
    let Some(tables_rows) = query_sqlite_json(
        db_path,
        "SELECT name FROM sqlite_master WHERE type='table';",
    ) else {
        return caps;
    };
    let tables: HashSet<String> = tables_rows
        .into_iter()
        .filter_map(|r| r["name"].as_str().map(str::to_string))
        .collect();

    caps.has_sessions = tables.contains("sessions");
    caps.has_messages = tables.contains("messages");
    caps.has_subagent_runs = tables.contains("subagent_runs");
    caps.has_usage_snapshots = tables.contains("account_usage_snapshots");
    caps.has_daily_spend = tables.contains("daily_spend");

    let table_cols = |tbl: &str| -> HashSet<String> {
        query_sqlite_json(db_path, &format!("PRAGMA table_info({tbl});"))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| r["name"].as_str().map(str::to_string))
            .collect()
    };

    if caps.has_sessions {
        let cols = table_cols("sessions");
        caps.sessions_has_turn_times =
            cols.contains("active_turn_started_at") && cols.contains("last_turn_ended_at");
        caps.sessions_has_hidden_at = cols.contains("hidden_at");
        caps.sessions_has_archived_at = cols.contains("archived_at");
        caps.sessions_has_snoozed_until = cols.contains("snoozed_until");
    }
    if caps.has_messages {
        let cols = table_cols("messages");
        caps.messages_has_rewind_at = cols.contains("rewind_at");
    }
    if caps.has_subagent_runs {
        let cols = table_cols("subagent_runs");
        caps.subagent_has_deleted_at = cols.contains("deleted_at");
    }
    if caps.has_daily_spend {
        let cols = table_cols("daily_spend");
        caps.daily_spend_has_cost_amount = cols.contains("cost_amount");
        caps.daily_spend_has_cost_currency = cols.contains("cost_currency");
    }
    caps
}

#[derive(Clone, PartialEq, Eq)]
struct SeenSessionState {
    last_msg_id: String,
    status: AgentStatus,
    running_subagents: i64,
    running: i64,
}

/// Zero-config read-only watcher for Cindy desktop sessions. Like Cindy's own Dynamic Island it
/// cares most about *what is happening now*: the question it asked, the error, the latest thing it
/// said in this turn, and the tool it is running. The session title is only a small label.
pub struct CindySessionWatcher {
    home: PathBuf,
    seen: HashMap<String, SeenSessionState>,
    /// Probed schema per database, with the time it was probed. Re-probed after
    /// `SCHEMA_TTL`, so a database that Cindy creates/migrates after this app started
    /// (e.g. first launch) is picked up without restarting the companion.
    schema_cache: HashMap<PathBuf, (Instant, CindySchemaCaps)>,
    /// Database stamp (path, mtime incl. -wal) at the last full read, and when that was: an
    /// unchanged database is not queried again (each query is a sqlite3 process), except a full
    /// read every `FULL_READ_EVERY` so time-based states (quiet → done) still move on.
    last_read: Option<(PathBuf, (u128, u64, u128, u64), Instant)>,
    seeded: bool,
}

const SCHEMA_TTL: Duration = Duration::from_secs(300);
/// A database that is not usable yet (missing tables) is re-checked sooner.
const SCHEMA_TTL_INCOMPLETE: Duration = Duration::from_secs(30);
/// An open turn with no new message for this long is treated as abandoned (Cindy crashed).
const OPEN_TURN_STALE_SECS: i64 = 3 * 3600;
/// A question Cindy asked stays "waiting for you" this long even after its turn closed.
const QUESTION_STALE_SECS: i64 = 6 * 3600;

/// Messages kept when looking back through the current turn.
const TURN_LOOKBACK: usize = 60;

fn sql_str(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Whether an `error` row was dismissed by the user in Cindy.
fn error_dismissed(raw: &str) -> bool {
    serde_json::from_str::<Value>(raw.trim())
        .ok()
        .and_then(|v| v["dismissed"].as_bool())
        .unwrap_or(false)
}

/// Status from Cindy's own turn record (`running`: 1 open, 0 closed, -1 unknown schema).
pub fn decide_cindy_status(
    running: i64,
    last_role: &str,
    last_content: &str,
    running_subagents: i64,
    age_secs: i64,
) -> Option<AgentStatus> {
    if running < 0 {
        return map_cindy_state(last_role, last_content, "", running_subagents, age_secs)
            .map(|(st, _, _)| st);
    }
    let open = running == 1 && age_secs <= OPEN_TURN_STALE_SECS;
    if last_role == "ask_user" && (open || age_secs <= QUESTION_STALE_SECS) {
        return Some(AgentStatus::Waiting);
    }
    if open || running_subagents > 0 {
        return Some(AgentStatus::Working);
    }
    if last_role == "error" && !error_dismissed(last_content) {
        return Some(if age_secs > ERROR_STALE_SECS {
            AgentStatus::Idle
        } else {
            AgentStatus::Error
        });
    }
    // Sent a moment ago and the turn hasn't been recorded as started yet.
    if last_role == "user" && age_secs < 60 {
        return Some(AgentStatus::Working);
    }
    if last_role.is_empty() {
        return None;
    }
    Some(AgentStatus::Done)
}

/// What the latest turn says, newest message first.
#[derive(Default, Debug)]
pub struct CindyTurn {
    pub said: Option<String>,
    pub prompt: Option<String>,
    pub action: Option<String>,
    pub question: Option<String>,
    pub error: Option<String>,
    /// The last reply hands the work back (see `agent_text::asks_user`).
    pub asks: Option<String>,
    /// Background work started in the latest leg of the turn (since `leg_start_ms`).
    pub background: bool,
}

/// The end of a long message, cut on a line; a code block cut open at the top is closed off.
fn message_tail(tail: &str) -> String {
    let fences = tail.lines().filter(|l| l.trim_start().starts_with("```")).count();
    if fences % 2 == 1 {
        format!("```\n{tail}")
    } else {
        tail.to_string()
    }
}

pub fn read_turn(rows_newest_first: &[Value]) -> CindyTurn {
    read_turn_since(rows_newest_first, i64::MAX)
}

/// `leg_start_ms`: when the latest leg of the turn started (Cindy wakes a finished turn up again
/// when its background work is done, without a new prompt).
pub fn read_turn_since(rows_newest_first: &[Value], leg_start_ms: i64) -> CindyTurn {
    let mut t = CindyTurn::default();
    let mut tool_after = false;
    for r in rows_newest_first {
        let text = r["text"].as_str().unwrap_or("");
        if r["bg"].as_i64() == Some(1) && r["at"].as_i64().map_or(false, |at| at >= leg_start_ms) {
            t.background = true;
        }
        match r["role"].as_str().unwrap_or("") {
            "user" => {
                let p = agent_text::clean_text(text, agent_text::HEADLINE_MAX);
                if !p.is_empty() {
                    t.prompt = Some(p);
                    break;
                }
            }
            "assistant" if t.said.is_none() => {
                let s = agent_text::clean_text(text, agent_text::HEADLINE_MAX);
                if !s.is_empty() {
                    t.said = Some(s);
                    if !tool_after {
                        let tail = r["tail"].as_str().map(message_tail);
                        t.asks = agent_text::asks_user(tail.as_deref().unwrap_or(text));
                    }
                }
            }
            "tool_use" if t.said.is_none() => {
                tool_after = true;
                if t.action.is_none() {
                    let tool = r["tool"].as_str().unwrap_or("");
                    let input = r["input"]
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .unwrap_or(Value::Null);
                    t.action = Some(agent_text::tool_action(tool, &input));
                }
            }
            "tool_use" if t.action.is_none() => {
                let tool = r["tool"].as_str().unwrap_or("");
                let input = r["input"]
                    .as_str()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .unwrap_or(Value::Null);
                t.action = Some(agent_text::tool_action(tool, &input));
            }
            "ask_user" if t.question.is_none() => {
                let q = agent_text::clean_text(text, agent_text::HEADLINE_MAX);
                if !q.is_empty() {
                    t.question = Some(q);
                }
            }
            "error" if t.error.is_none() => {
                let e = agent_text::clean_text(text, agent_text::HEADLINE_MAX);
                if !e.is_empty() {
                    t.error = Some(e);
                }
            }
            _ => {}
        }
    }
    t
}

impl CindySessionWatcher {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            seen: HashMap::new(),
            schema_cache: HashMap::new(),
            seeded: false,
            last_read: None,
        }
    }

    pub fn scan(&mut self) -> Vec<IncomingAgentEvent> {
        let dbs = find_cindy_dbs(&self.home);
        if dbs.is_empty() {
            return Vec::new();
        }

        // Pick the freshest database that actually has `sessions` and `messages`
        let mut chosen: Option<(PathBuf, CindySchemaCaps)> = None;
        for db in dbs.into_iter().take(4) {
            let stale = match self.schema_cache.get(&db) {
                None => true,
                Some((at, caps)) => {
                    let ttl = if caps.has_sessions && caps.has_messages {
                        SCHEMA_TTL
                    } else {
                        SCHEMA_TTL_INCOMPLETE
                    };
                    at.elapsed() >= ttl
                }
            };
            if stale {
                let caps = probe_schema_caps(&db);
                self.schema_cache.insert(db.clone(), (Instant::now(), caps));
            }
            let caps = self.schema_cache[&db].1.clone();
            if caps.has_sessions && caps.has_messages {
                chosen = Some((db, caps));
                break;
            }
        }
        let Some((db_path, caps)) = chosen else {
            return Vec::new();
        };
        let stamp = precise_stamp(&db_path);
        if let Some((p, m, at)) = &self.last_read {
            if *p == db_path && *m == stamp && at.elapsed() < FULL_READ_EVERY {
                return Vec::new();
            }
        }
        self.last_read = Some((db_path.clone(), stamp, Instant::now()));

        let rewind_filter = if caps.messages_has_rewind_at {
            "AND m.rewind_at IS NULL"
        } else {
            ""
        };
        let subagent_expr = if caps.has_subagent_runs {
            let del_filter = if caps.subagent_has_deleted_at {
                "AND sr.deleted_at IS NULL"
            } else {
                ""
            };
            format!(
                "COALESCE((SELECT count(*) FROM subagent_runs sr WHERE sr.session_id = s.id AND sr.status = 'running' {del_filter}), 0)"
            )
        } else {
            "0".to_string()
        };
        let turn_expr = if caps.sessions_has_turn_times { "COALESCE(s.active_turn_started_at, 0)" } else { "0" };
        let running_expr = if caps.sessions_has_turn_times {
            "CASE WHEN s.active_turn_started_at IS NOT NULL AND s.active_turn_started_at > COALESCE(s.last_turn_ended_at, 0) THEN 1 ELSE 0 END"
        } else {
            "-1"
        };
        let mut visible = String::new();
        if caps.sessions_has_hidden_at {
            visible.push_str(" AND s.hidden_at IS NULL");
        }
        if caps.sessions_has_archived_at {
            visible.push_str(" AND s.archived_at IS NULL");
        }
        if caps.sessions_has_snoozed_until {
            visible.push_str(
                " AND (s.snoozed_until IS NULL OR s.snoozed_until = '' OR s.snoozed_until < strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
            );
        }

        let sql = format!(
            r#"
SELECT
  s.id AS session_id,
  s.title AS title,
  COALESCE(s.working_dir, '') AS working_dir,
  COALESCE(s.updated_at, 0) AS session_updated_at,
  {running_expr} AS running,
  {turn_expr} AS turn_started,
  COALESCE(lm.id, '') AS last_msg_id,
  COALESCE(lm.role, '') AS last_role,
  COALESCE(substr(lm.content, 1, 600), '') AS last_content,
  COALESCE(lm.created_at, 0) AS last_created_at,
  {subagent_expr} AS running_subagents
FROM sessions s
LEFT JOIN messages lm ON lm.id = (
  SELECT m.id FROM messages m
  WHERE m.session_id = s.id
    {rewind_filter}
    AND m.role NOT IN ('message_tombstone', 'context_rebuild', 'agent_switch')
  ORDER BY m.created_at DESC LIMIT 1
)
WHERE s.status = 'active'{visible}
ORDER BY COALESCE(lm.created_at, s.updated_at) DESC
LIMIT 6;
"#
        );

        let Some(rows) = query_sqlite_json(&db_path, &sql) else {
            return Vec::new();
        };

        let now_sec = Utc::now().timestamp();
        let mut events = Vec::new();

        for row in rows {
            let Some(session_id) = row["session_id"].as_str() else {
                continue;
            };
            let title = row["title"].as_str().unwrap_or("");
            let working_dir = row["working_dir"].as_str().unwrap_or("");
            let last_msg_id = row["last_msg_id"].as_str().unwrap_or("");
            let last_role = row["last_role"].as_str().unwrap_or("");
            let last_content = row["last_content"].as_str().unwrap_or("");
            let running = row["running"].as_i64().unwrap_or(-1);
            let running_subagents = row["running_subagents"].as_i64().unwrap_or(0);
            let ts_ms = row["last_created_at"]
                .as_i64()
                .filter(|v| *v > 0)
                .unwrap_or_else(|| row["session_updated_at"].as_i64().unwrap_or(0));
            let ts_sec = if ts_ms > 10_000_000_000 {
                ts_ms / 1000
            } else {
                ts_ms
            };

            if last_role.is_empty() && running_subagents == 0 {
                continue;
            }

            let age_secs = now_sec.saturating_sub(ts_sec);
            let Some(status) =
                decide_cindy_status(running, last_role, last_content, running_subagents, age_secs)
            else {
                continue;
            };

            let state_sig = SeenSessionState {
                last_msg_id: last_msg_id.to_string(),
                status,
                running_subagents,
                running,
            };

            let prev = self.seen.get(session_id);
            if prev == Some(&state_sig) {
                continue;
            }
            // An expired error only matters to clear a task we already put on screen as Error;
            // a session never shown before should not appear just to say "idle".
            let first_sight = prev.is_none();
            self.seen.insert(session_id.to_string(), state_sig);
            if status == AgentStatus::Idle && first_sight {
                continue;
            }

            // On initial seed, only surface sessions active in the last 24 hours
            if !self.seeded && age_secs > 86_400 {
                continue;
            }

            // The latest leg of the turn (ms); without the column, the whole turn counts.
            let leg_start_ms = row["turn_started"]
                .as_i64()
                .filter(|v| *v > 0)
                .map(|v| if v > 10_000_000_000 { v } else { v * 1000 })
                .unwrap_or(0);
            let turn = self.read_turn_rows(&db_path, session_id, rewind_filter, leg_start_ms);
            let steps = self.read_steps(&db_path, session_id, rewind_filter);

            let (headline, action) = match status {
                AgentStatus::Waiting => (
                    turn.question.clone().or_else(|| turn.said.clone()).unwrap_or_else(|| "Cindy 在等你回复".into()),
                    turn.action.clone(),
                ),
                AgentStatus::Error => (
                    turn.error.clone().unwrap_or_else(|| "本轮执行遇到异常".into()),
                    None,
                ),
                AgentStatus::Idle => ("上次执行异常，已过期".into(), None),
                AgentStatus::Working => {
                    let action = turn.action.clone().or_else(|| {
                        (running_subagents > 0).then(|| format!("{running_subagents} 个子任务并行中"))
                    });
                    let headline = turn
                        .said
                        .clone()
                        .or_else(|| turn.prompt.clone())
                        .unwrap_or_else(|| "思考中…".into());
                    (headline, action.or_else(|| Some("思考中…".into())))
                }
                AgentStatus::Done => (
                    turn.said.clone().unwrap_or_else(|| "Cindy 已回复".into()),
                    None,
                ),
            };

            let workspace = Path::new(working_dir)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Cindy")
                .to_string();
            let clean_title = agent_text::clean_text(title, agent_text::TITLE_MAX);
            let event_name = match status {
                AgentStatus::Working => "working",
                AgentStatus::Waiting => "waiting",
                AgentStatus::Done => "done",
                AgentStatus::Error => "error",
                AgentStatus::Idle => "idle",
            };
            events.push(IncomingAgentEvent {
                agent: "Cindy".into(),
                event: event_name.into(),
                session_id: Some(format!("cindy-{session_id}")),
                workspace: Some(workspace),
                cwd: Some(working_dir.to_string()).filter(|d| !d.is_empty()),
                turn_started_at: row["turn_started"].as_i64().filter(|v| *v > 0).map(|v| if v > 10_000_000_000 { v / 1000 } else { v }),
                title: Some(if clean_title.is_empty() {
                    "Cindy 会话".into()
                } else {
                    clean_title
                }),
                detail: Some(headline.clone()),
                timestamp: Some(if ts_sec > 0 { ts_sec } else { now_sec }),
                headline: Some(headline),
                action: Some(action.unwrap_or_default()),
                steps,
                asks: turn.asks.clone().filter(|_| status == AgentStatus::Done),
                background: status == AgentStatus::Done && turn.background,
                ..Default::default()
            });
        }

        self.seeded = true;
        events
    }

    /// The latest messages of one session, newest first, with tool inputs reduced to the few
    /// fields an action label needs (a `Write` can carry a whole file).
    fn read_turn_rows(&self, db: &Path, session_id: &str, rewind_filter: &str, leg_start_ms: i64) -> CindyTurn {
        let sid = sql_str(session_id);
        let sql = format!(
            r#"
SELECT m.role AS role,
  CASE WHEN m.role = 'tool_use' AND json_valid(m.content) THEN json_extract(m.content, '$.toolName') END AS tool,
  CASE WHEN m.role = 'tool_use' AND json_valid(m.content) THEN json_object(
    'command', substr(json_extract(m.content, '$.input.command'), 1, 400),
    'cmd', substr(json_extract(m.content, '$.input.cmd'), 1, 400),
    'description', substr(json_extract(m.content, '$.input.description'), 1, 200),
    'file_path', json_extract(m.content, '$.input.file_path'),
    'path', json_extract(m.content, '$.input.path'),
    'pattern', substr(json_extract(m.content, '$.input.pattern'), 1, 120),
    'query', substr(json_extract(m.content, '$.input.query'), 1, 120),
    'url', substr(json_extract(m.content, '$.input.url'), 1, 300),
    'name', json_extract(m.content, '$.input.name'),
    'prompt', substr(json_extract(m.content, '$.input.prompt'), 1, 200),
    'questions', json(json_extract(m.content, '$.input.questions'))
  ) END AS input,
  CASE WHEN m.role IN ('assistant', 'user', 'ask_user', 'error') THEN substr(m.content, 1, 2000) END AS text,
  CASE WHEN m.role = 'assistant' AND length(m.content) > 2000 THEN substr(m.content, -3000) END AS tail,
  CASE WHEN m.role = 'tool_use' AND json_valid(m.content) AND (
    json_extract(m.content, '$.toolName') IN ('ScheduleWakeup', 'Monitor')
    OR json_extract(m.content, '$.input.run_in_background') = 1
  ) AND COALESCE(json_extract(m.content, '$.input.stop'), 0) != 1 THEN 1 ELSE 0 END AS bg,
  m.created_at AS at
FROM messages m
WHERE m.session_id = {sid} {rewind_filter}
  AND m.role IN ('assistant', 'user', 'ask_user', 'error', 'tool_use')
ORDER BY m.created_at DESC
LIMIT {TURN_LOOKBACK};
"#
        );
        let rows = query_sqlite_json(db, &sql).unwrap_or_default();
        read_turn_since(&rows, leg_start_ms)
    }

    /// Cindy's checklist for the session (Claude engine `TaskCreate`/`TaskUpdate`/`TodoWrite`,
    /// Codex engine `update_plan`).
    fn read_steps(&self, db: &Path, session_id: &str, rewind_filter: &str) -> Option<TaskSteps> {
        let sid = sql_str(session_id);
        let sql = format!(
            r#"
SELECT m.role AS role,
  CASE WHEN m.role = 'tool_use' THEN json_extract(m.content, '$.toolName') END AS tool,
  CASE WHEN m.role = 'tool_use' THEN json_object(
    'taskId', json_extract(m.content, '$.input.taskId'),
    'status', json_extract(m.content, '$.input.status'),
    'subject', json_extract(m.content, '$.input.subject'),
    'todos', json(json_extract(m.content, '$.input.todos')),
    'plan', json(json_extract(m.content, '$.input.plan'))
  ) END AS input,
  CASE WHEN m.role = 'tool_result' THEN substr(m.content, 1, 300) END AS text
FROM messages m
WHERE m.session_id = {sid} {rewind_filter}
  AND (
    (m.role = 'tool_use' AND json_valid(m.content)
      AND json_extract(m.content, '$.toolName') IN ('TaskCreate', 'TaskUpdate', 'TodoWrite', 'update_plan'))
    OR (m.role = 'tool_result' AND m.content LIKE 'Task #% created successfully%')
  )
ORDER BY m.created_at ASC;
"#
        );
        let rows = query_sqlite_json(db, &sql)?;
        let mut tracker = agent_text::StepTracker::default();
        for r in rows {
            match r["role"].as_str() {
                Some("tool_use") => {
                    let input = r["input"]
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .unwrap_or(Value::Null);
                    tracker.feed_tool(r["tool"].as_str().unwrap_or(""), &input);
                }
                Some("tool_result") => tracker.feed_result(r["text"].as_str().unwrap_or("")),
                _ => {}
            }
        }
        tracker.steps()
    }
}

/// How long a Cindy turn that ended in an error is still shown as an error.
pub const ERROR_STALE_SECS: i64 = 30 * 60;

pub fn map_cindy_state(
    last_role: &str,
    last_content: &str,
    last_assistant_content: &str,
    running_subagents: i64,
    age_secs: i64,
) -> Option<(AgentStatus, &'static str, String)> {
    if running_subagents > 0 {
        return Some((
            AgentStatus::Working,
            "working",
            format!("{} 个子任务并行执行中", running_subagents),
        ));
    }

    match last_role {
        "ask_user" => {
            if age_secs > 1800 {
                return None;
            }
            let q = extract_message_snippet(last_content, 48);
            let detail = if q.is_empty() {
                "Cindy 等待你的回复确认".into()
            } else {
                format!("待回复：{q}")
            };
            Some((AgentStatus::Waiting, "waiting", detail))
        }
        "user" | "thinking" | "tool_use" | "tool_result" => {
            // If an in-flight role hasn't progressed in > 12 minutes, treat as stale/done
            if age_secs > 720 {
                let latest = extract_message_snippet(last_assistant_content, 48);
                return if latest.is_empty() {
                    None
                } else {
                    Some((AgentStatus::Done, "done", latest))
                };
            }
            let detail = match last_role {
                "tool_use" => {
                    if let Some(tool) = extract_tool_name(last_content) {
                        format!("正在调用 {tool}")
                    } else {
                        "正在执行工具调用…".into()
                    }
                }
                "thinking" => "正在思考推理…".into(),
                "tool_result" => "正在整理执行结果…".into(),
                _ => {
                    let prompt = extract_message_snippet(last_content, 40);
                    if prompt.is_empty() {
                        "已收到新指令，处理中…".into()
                    } else {
                        format!("处理中：{prompt}")
                    }
                }
            };
            Some((AgentStatus::Working, "working", detail))
        }
        "assistant" => {
            let snippet = extract_message_snippet(last_content, 52);
            let detail = if snippet.is_empty() {
                "Cindy 已回复最新消息".into()
            } else {
                snippet
            };
            Some((AgentStatus::Done, "done", detail))
        }
        "error" => {
            // A failed turn that nobody followed up on is history, not a live fault. Without this
            // an error from last night kept the screen on "卡住了" long after Cindy went idle.
            if age_secs > ERROR_STALE_SECS {
                return Some((AgentStatus::Idle, "idle", "上次执行异常，已过期".into()));
            }
            let err = extract_message_snippet(last_content, 48);
            let detail = if err.is_empty() {
                "本轮执行遇到异常".into()
            } else {
                err
            };
            Some((AgentStatus::Error, "error", detail))
        }
        _ => None,
    }
}

fn extract_tool_name(raw: &str) -> Option<String> {
    let v: Value = serde_json::from_str(raw).ok()?;
    v["toolName"]
        .as_str()
        .or_else(|| v["name"].as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn extract_message_snippet(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Some Cindy roles (`thinking`, `ask_user`, `error`) store JSON payloads
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            for key in ["question", "text", "message", "summary", "title", "error"] {
                if let Some(s) = v[key].as_str() {
                    let cleaned = clean_one_line(s, max_chars);
                    if !cleaned.is_empty() {
                        return cleaned;
                    }
                }
            }
            if let Some(arr) = v["questions"].as_array() {
                if let Some(q) = arr.first().and_then(|it| it["question"].as_str()) {
                    return clean_one_line(q, max_chars);
                }
            }
        }
    }
    clean_one_line(trimmed, max_chars)
}

pub fn clean_one_line(raw: &str, max_chars: usize) -> String {
    let first_meaningful = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("```") && !l.starts_with("---"))
        .unwrap_or("");
    let stripped = first_meaningful
        .trim_start_matches(|c: char| matches!(c, '#' | '>' | '-' | '*' | ' ' | '\t'))
        .replace("**", "")
        .replace('`', "");
    let mut out = String::new();
    let mut prev_space = false;
    for ch in stripped.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    let out = out.trim();
    if out.chars().count() <= max_chars {
        out.to_string()
    } else {
        let prefix: String = out.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn cindy_message_cleaning_and_state_mapping_work() {
        let (st, ev, detail) = map_cindy_state(
            "assistant",
            "## 完成总结\n\n**README** 和 `.gitignore` 已推送到远程仓库。",
            "",
            0,
            12,
        )
        .unwrap();
        assert_eq!(st, AgentStatus::Done);
        assert_eq!(ev, "done");
        assert_eq!(detail, "完成总结");

        let (st2, _, detail2) = map_cindy_state(
            "tool_use",
            r#"{"toolUseId":"1","toolName":"Bash","input":{"command":"cargo test"}}"#,
            "",
            0,
            5,
        )
        .unwrap();
        assert_eq!(st2, AgentStatus::Working);
        assert_eq!(detail2, "正在调用 Bash");

        let (st3, _, detail3) = map_cindy_state(
            "ask_user",
            r#"{"questions":[{"question":"是否需要一并推送到远程分支？"}]}"#,
            "",
            0,
            30,
        )
        .unwrap();
        assert_eq!(st3, AgentStatus::Waiting);
        assert!(detail3.contains("是否需要一并推送"));

        let (st4, _, detail4) = map_cindy_state("assistant", "ok", "", 2, 10).unwrap();
        assert_eq!(st4, AgentStatus::Working);
        assert!(detail4.contains("2 个子任务"));
    }

    #[test]
    fn cindy_errors_expire_instead_of_sticking_forever() {
        let raw = r#"{"message":"ACP session/prompt failed (-32603): NOT_FOUND"}"#;
        let (fresh, _, _) = map_cindy_state("error", raw, "", 0, 60).unwrap();
        assert_eq!(fresh, AgentStatus::Error);
        let (old, ev, _) = map_cindy_state("error", raw, "", 0, ERROR_STALE_SECS + 1).unwrap();
        assert_eq!(old, AgentStatus::Idle);
        assert_eq!(ev, "idle");
    }

    #[test]
    fn cindy_watcher_supports_both_opensource_minimal_and_custom_schemas() {
        let dir = tempdir().unwrap();
        let oss_dir = dir.path().join("Library/Application Support/CindyCN");
        fs::create_dir_all(&oss_dir).unwrap();
        let db = oss_dir.join("cindy.db");
        let now_ms = Utc::now().timestamp_millis();

        // Minimal open-source schema WITHOUT `subagent_runs` or `messages.rewind_at`
        let init_sql = format!(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT, working_dir TEXT, status TEXT, updated_at INTEGER);\
             CREATE TABLE messages (id TEXT PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, created_at INTEGER);\
             INSERT INTO sessions VALUES ('s1','开源版测试','/tmp/demo','active',{now_ms});\
             INSERT INTO messages VALUES ('m1','s1','assistant','代码已整理完毕，请查收！',{now_ms});"
        );
        let st = Command::new("/usr/bin/sqlite3")
            .arg(&db)
            .arg(&init_sql)
            .status()
            .unwrap();
        assert!(st.success());

        assert!(is_cindy_installed(dir.path()));
        let found = find_cindy_dbs(dir.path());
        assert_eq!(found.len(), 1);

        let mut watcher = CindySessionWatcher::new(dir.path().to_path_buf());
        let events = watcher.scan();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].agent, "Cindy");
        assert_eq!(events[0].event, "done");
        // The title stays the title; what Cindy said is the headline.
        assert_eq!(events[0].title.as_deref(), Some("开源版测试"));
        assert_eq!(events[0].headline.as_deref(), Some("代码已整理完毕，请查收！"));
    }

    #[test]
    fn cindy_watcher_reads_turn_state_action_and_steps() {
        let dir = tempdir().unwrap();
        let app_dir = dir.path().join("Library/Application Support/CindyGlobal");
        fs::create_dir_all(&app_dir).unwrap();
        let db = app_dir.join("cindy-abc.db");
        let now = Utc::now().timestamp_millis();
        // A long tool call (> 500 chars) used to defeat the old JSON parsing.
        let long = "x".repeat(900);
        let init_sql = format!(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT, working_dir TEXT, status TEXT, updated_at INTEGER, active_turn_started_at INTEGER, last_turn_ended_at INTEGER, hidden_at INTEGER, archived_at TEXT, snoozed_until TEXT);\
             CREATE TABLE messages (id TEXT PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, created_at INTEGER);\
             INSERT INTO sessions VALUES ('run','请你帮我研究一下目前的这个项目，帮我 debug 一下，这个是 Gemini 写的','/u/ai_display','active',{now},{now},{old},NULL,NULL,NULL);\
             INSERT INTO sessions VALUES ('gone','关掉的任务','/u/x','active',{now},{old},{now},{now},NULL,NULL);\
             INSERT INTO messages VALUES ('u1','run','user','帮我修一下',{a});\
             INSERT INTO messages VALUES ('t1','run','tool_result','Task #1 created successfully: 读数据',{b});\
             INSERT INTO messages VALUES ('t2','run','tool_result','Task #2 created successfully: 改卡片',{c});\
             INSERT INTO messages VALUES ('t3','run','tool_use','{{\"toolName\":\"TaskUpdate\",\"input\":{{\"taskId\":\"1\",\"status\":\"completed\"}}}}',{d});\
             INSERT INTO messages VALUES ('a1','run','assistant','## 进展\n先说一下进展：读取代码已经看完。',{e});\
             INSERT INTO messages VALUES ('t4','run','tool_use','{{\"toolName\":\"Bash\",\"input\":{{\"command\":\"cd /u/ai_display && cargo test {long}\"}}}}',{f});\
             INSERT INTO messages VALUES ('g1','gone','assistant','不该出现',{f});",
            old = now - 1000,
            a = now - 900,
            b = now - 800,
            c = now - 700,
            d = now - 600,
            e = now - 500,
            f = now - 400,
        );
        assert!(Command::new("/usr/bin/sqlite3").arg(&db).arg(&init_sql).status().unwrap().success());

        let mut watcher = CindySessionWatcher::new(dir.path().to_path_buf());
        let events = watcher.scan();
        assert_eq!(events.len(), 1, "hidden sessions are skipped");
        let ev = &events[0];
        assert_eq!(ev.event, "working");
        assert_eq!(ev.headline.as_deref(), Some("先说一下进展：读取代码已经看完。"));
        assert!(ev.action.as_deref().unwrap().starts_with("$ cargo test"));
        assert_eq!(ev.steps, Some(TaskSteps { done: 1, total: 2, current: "改卡片".into(), ..Default::default() }));
        assert!(ev.title.as_deref().unwrap().chars().count() <= agent_text::TITLE_MAX);

        // The turn closes: Done, with what it said last.
        let close = format!(
            "INSERT INTO messages VALUES ('a2','run','assistant','全部修好了。',{n}); UPDATE sessions SET last_turn_ended_at = {n} WHERE id = 'run';",
            n = now + 10
        );
        assert!(Command::new("/usr/bin/sqlite3").arg(&db).arg(&close).status().unwrap().success());
        let events = watcher.scan();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "done");
        assert_eq!(events[0].headline.as_deref(), Some("全部修好了。"));
        assert_eq!(events[0].action.as_deref(), Some(""));
    }

    #[test]
    fn open_turns_beat_the_old_guess_and_questions_beat_subagents() {
        // A 20-minute build with no new message is still running when Cindy says the turn is open.
        assert_eq!(decide_cindy_status(1, "tool_use", "", 0, 20 * 60), Some(AgentStatus::Working));
        assert_eq!(decide_cindy_status(0, "tool_use", "", 0, 20 * 60), Some(AgentStatus::Done));
        assert_eq!(decide_cindy_status(1, "ask_user", "", 3, 5), Some(AgentStatus::Waiting));
        assert_eq!(
            decide_cindy_status(0, "error", r#"{"message":"closed","dismissed":true}"#, 0, 5),
            Some(AgentStatus::Done)
        );
        assert_eq!(decide_cindy_status(0, "error", r#"{"message":"boom"}"#, 0, 5), Some(AgentStatus::Error));
    }

    #[test]
    fn cindy_watcher_picks_up_schema_created_after_first_scan() {
        let dir = tempdir().unwrap();
        let app_dir = dir.path().join("Library/Application Support/Cindy");
        fs::create_dir_all(&app_dir).unwrap();
        let db = app_dir.join("cindy.db");
        // Cindy has created the file but not run its migrations yet
        assert!(Command::new("/usr/bin/sqlite3").arg(&db).arg("CREATE TABLE meta (k TEXT);").status().unwrap().success());

        let mut watcher = CindySessionWatcher::new(dir.path().to_path_buf());
        assert!(watcher.scan().is_empty());

        let now_ms = Utc::now().timestamp_millis();
        let init_sql = format!(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT, working_dir TEXT, status TEXT, updated_at INTEGER);\
             CREATE TABLE messages (id TEXT PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, created_at INTEGER);\
             INSERT INTO sessions VALUES ('s1','迁移后','/tmp/demo','active',{now_ms});\
             INSERT INTO messages VALUES ('m1','s1','assistant','好了',{now_ms});"
        );
        assert!(Command::new("/usr/bin/sqlite3").arg(&db).arg(&init_sql).status().unwrap().success());

        // Age the cached probe past the short TTL used for incomplete schemas
        for (at, _) in watcher.schema_cache.values_mut() {
            *at = Instant::now().checked_sub(SCHEMA_TTL_INCOMPLETE + Duration::from_secs(1)).unwrap();
        }
        assert_eq!(watcher.scan().len(), 1);
    }
}

/// Every turn Cindy worked since `since` (unix seconds), from its own message log: a turn runs
/// from a message of yours to the last thing Cindy did before your next one. `(task id, start,
/// end)`, for the work log (a restart of this app, or turns before it was installed).
pub fn turns_since(home: &Path, since: i64) -> Vec<(String, i64, i64)> {
    let Some(db) = find_cindy_db(home) else { return Vec::new() };
    let sql = format!(
        r#"
WITH m AS (
  SELECT session_id, role, created_at,
         SUM(CASE WHEN role = 'user' THEN 1 ELSE 0 END)
           OVER (PARTITION BY session_id ORDER BY created_at ROWS UNBOUNDED PRECEDING) AS turn
  FROM messages
  WHERE created_at >= {since_ms}
    AND role NOT IN ('message_tombstone', 'context_rebuild', 'agent_switch')
)
SELECT session_id,
       MIN(CASE WHEN role = 'user' THEN created_at END) AS s,
       MAX(created_at) AS e
FROM m
GROUP BY session_id, turn
HAVING s IS NOT NULL AND e > s;
"#,
        since_ms = since * 1000
    );
    let Some(rows) = query_sqlite_json(&db, &sql) else { return Vec::new() };
    let sec = |v: i64| if v > 10_000_000_000 { v / 1000 } else { v };
    rows.iter()
        .filter_map(|r| {
            let id = r["session_id"].as_str()?;
            Some((format!("cindy-{id}"), sec(r["s"].as_i64()?), sec(r["e"].as_i64()?)))
        })
        .collect()
}

