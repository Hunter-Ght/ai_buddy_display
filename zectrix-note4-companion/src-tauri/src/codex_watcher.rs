use chrono::DateTime;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::events_server::IncomingAgentEvent;
use crate::models::AgentStatus;

#[derive(Default)]
struct SessionCursor {
    offset: u64,
    turn_id: Option<String>,
    thread_id: Option<String>,
    workspace: String,
    title: String,
    state: Option<AgentStatus>,
    discarding: bool,
}

/// Zero-config local Codex session watcher (reads lifecycle metadata only from ~/.codex/sessions).
/// Never reads or publishes prompts, code, or credentials.
pub struct CodexSessionWatcher {
    sessions_root: PathBuf,
    cursors: HashMap<PathBuf, SessionCursor>,
    seeded: bool,
}

impl CodexSessionWatcher {
    pub fn new(codex_home: PathBuf) -> Self {
        Self {
            sessions_root: codex_home.join("sessions"),
            cursors: HashMap::new(),
            seeded: false,
        }
    }

    pub fn scan(&mut self) -> Vec<IncomingAgentEvent> {
        if !self.sessions_root.is_dir() {
            return Vec::new();
        }
        let mut files = Vec::new();
        collect_recent_sessions(&self.sessions_root, 0, &mut files);
        files.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
        files.truncate(16);
        self.cursors.retain(|p, _| files.iter().any(|(x, _)| x == p));

        let titles = read_session_titles(self.sessions_root.parent().unwrap_or(&self.sessions_root));
        let mut events = Vec::new();

        for (path, _) in files {
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let size = meta.len();
            let c = self.cursors.entry(path.clone()).or_default();
            if size < c.offset {
                *c = SessionCursor::default();
            }

            let Ok(mut f) = File::open(&path) else {
                continue;
            };

            if c.workspace.is_empty() {
                let mut first = Vec::new();
                let _ = BufReader::new(&mut f)
                    .take(512 * 1024)
                    .read_until(b'\n', &mut first);
                if let Ok(v) = serde_json::from_slice::<Value>(&first) {
                    c.thread_id = v["payload"]["id"].as_str().map(str::to_owned);
                    let cwd = v["payload"]["cwd"].as_str().unwrap_or("");
                    let name = Path::new(cwd)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("codex");
                    c.workspace = name.to_string();
                    c.title = name.to_string();
                }
                if c.workspace.is_empty() {
                    c.workspace = "codex".into();
                    c.title = "Codex 任务".into();
                }
                if size > 2 * 1024 * 1024 {
                    c.offset = size - 2 * 1024 * 1024;
                    c.discarding = true;
                }
            }

            if let Some(t) = c.thread_id.as_ref().and_then(|id| titles.get(id)) {
                c.title = t.clone();
            }

            if f.seek(SeekFrom::Start(c.offset)).is_err() {
                continue;
            }
            let mut data = Vec::new();
            if f.take(2 * 1024 * 1024).read_to_end(&mut data).is_err() {
                continue;
            }

            let mut consumed = 0usize;
            let mut last_event: Option<IncomingAgentEvent> = None;

            for line in data.split_inclusive(|b| *b == b'\n') {
                if !line.ends_with(b"\n") {
                    break;
                }
                consumed += line.len();
                if c.discarding {
                    c.discarding = false;
                    continue;
                }
                if line.len() > 512 * 1024 {
                    continue;
                }
                let Ok(v) = serde_json::from_slice::<Value>(line) else {
                    continue;
                };
                let p = &v["payload"];
                let kind = p["type"].as_str().unwrap_or("");
                let at = v["timestamp"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.timestamp())
                    .unwrap_or_else(|| chrono::Utc::now().timestamp());

                let (event_name, new_state) = match (v["type"].as_str().unwrap_or(""), kind) {
                    ("event_msg", "task_started") => {
                        if let Some(turn) = p["turn_id"].as_str() {
                            c.turn_id = Some(turn.to_string());
                        }
                        ("working", AgentStatus::Working)
                    }
                    ("event_msg", "task_complete" | "task_completed") => ("done", AgentStatus::Done),
                    ("event_msg", "turn_aborted") => ("error", AgentStatus::Error),
                    ("response_item", "function_call") => {
                        let name = p["name"].as_str().unwrap_or("");
                        if name.ends_with("request_user_input")
                            || name.ends_with("request_user_input_async")
                        {
                            ("waiting", AgentStatus::Waiting)
                        } else {
                            continue;
                        }
                    }
                    _ => continue,
                };

                c.state = Some(new_state);
                let session_id = c
                    .thread_id
                    .clone()
                    .or_else(|| c.turn_id.clone())
                    .unwrap_or_else(|| format!("codex-{}", c.workspace));

                last_event = Some(IncomingAgentEvent {
                    agent: "Codex".into(),
                    event: event_name.into(),
                    session_id: Some(session_id),
                    workspace: Some(c.workspace.clone()),
                    title: Some(c.title.clone()),
                    detail: Some(match new_state {
                        AgentStatus::Working => "本机 Codex 运行中".into(),
                        AgentStatus::Waiting => "等待你回复确认".into(),
                        AgentStatus::Done => "本轮任务已完成".into(),
                        AgentStatus::Error => "本轮任务已中止".into(),
                        AgentStatus::Idle => String::new(),
                    }),
                    timestamp: Some(at),
                    pid: None,
                });
            }

            c.offset += consumed as u64;
            if let Some(ev) = last_event {
                // On very first seed scan, only surface recent events (within 24h)
                let now = chrono::Utc::now().timestamp();
                if self.seeded || now.saturating_sub(ev.timestamp.unwrap_or(0)) < 86400 {
                    events.push(ev);
                }
            }
        }

        self.seeded = true;
        events
    }
}

fn collect_recent_sessions(root: &Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) {
    if depth > 3 {
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for ent in entries.flatten() {
        let Ok(ft) = ent.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let path = ent.path();
        if ft.is_dir() {
            collect_recent_sessions(&path, depth + 1, out);
        } else if ft.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
            let m = ent
                .metadata()
                .ok()
                .and_then(|md| md.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now.saturating_sub(m) < 7 * 86400 && !is_subagent_file(&path) {
                out.push((path, m));
            }
        }
    }
}

fn is_subagent_file(path: &Path) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    let mut first = Vec::new();
    let _ = BufReader::new(f).take(256 * 1024).read_until(b'\n', &mut first);
    let Ok(v) = serde_json::from_slice::<Value>(&first) else {
        return false;
    };
    let src = &v["payload"]["source"];
    v["type"] == "session_meta"
        && (src.get("subagent").is_some() || src.as_str() == Some("subagent"))
}

fn read_session_titles(codex_home: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(mut f) = File::open(codex_home.join("session_index.jsonl")) else {
        return map;
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(size.saturating_sub(2 * 1024 * 1024)));
    let mut raw = String::new();
    if f.take(2 * 1024 * 1024).read_to_string(&mut raw).is_ok() {
        for line in raw.lines() {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                if let (Some(id), Some(name)) = (v["id"].as_str(), v["thread_name"].as_str()) {
                    if !name.trim().is_empty() {
                        map.insert(id.to_string(), name.trim().to_string());
                    }
                }
            }
        }
    }
    map
}
