use chrono::Utc;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use crate::events_server::IncomingAgentEvent;
use crate::models::AgentStatus;
use crate::quota::run_with_timeout;

/// Locate the active Cindy SQLite database (`~/Library/Application Support/CindyGlobal/cindy-*.db`).
pub fn find_cindy_db(home: &Path) -> Option<PathBuf> {
    let dirs = [
        home.join("Library/Application Support/CindyGlobal"),
        home.join("Library/Application Support/Cindy"),
    ];
    let mut best: Option<(u64, PathBuf)> = None;
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.starts_with("cindy-") || !name.ends_with(".db") {
                continue;
            }
            if name.contains(".bak") || name.contains(".lock") {
                continue;
            }
            if !path.is_file() {
                continue;
            }
            let mtime = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if best.as_ref().is_none_or(|(b, _)| mtime > *b) {
                best = Some((mtime, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub fn is_cindy_installed(home: &Path) -> bool {
    find_cindy_db(home).is_some()
        || Path::new("/Applications/Cindy.app").is_dir()
        || home.join("Library/Application Support/CindyGlobal").is_dir()
}

/// Execute a strictly read-only SQLite query via macOS `/usr/bin/sqlite3 -readonly -json`
/// with a tight timeout so we never lock or interfere with Cindy's WAL database.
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

#[derive(Clone, PartialEq, Eq)]
struct SeenSessionState {
    last_msg_id: String,
    status: AgentStatus,
    running_subagents: i64,
}

/// Zero-config read-only watcher for Cindy desktop sessions, live working status,
/// and latest assistant/user message summaries.
pub struct CindySessionWatcher {
    home: PathBuf,
    seen: HashMap<String, SeenSessionState>,
    seeded: bool,
}

impl CindySessionWatcher {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            seen: HashMap::new(),
            seeded: false,
        }
    }

    pub fn scan(&mut self) -> Vec<IncomingAgentEvent> {
        let Some(db_path) = find_cindy_db(&self.home) else {
            return Vec::new();
        };

        let sql = r#"
SELECT
  s.id AS session_id,
  s.title AS title,
  COALESCE(s.working_dir, '') AS working_dir,
  COALESCE(s.updated_at, 0) AS session_updated_at,
  COALESCE(lm.id, '') AS last_msg_id,
  COALESCE(lm.role, '') AS last_role,
  COALESCE(substr(lm.content, 1, 500), '') AS last_content,
  COALESCE(lm.created_at, 0) AS last_created_at,
  COALESCE(la.id, '') AS last_assistant_id,
  COALESCE(substr(la.content, 1, 500), '') AS last_assistant_content,
  COALESCE((
    SELECT count(*) FROM subagent_runs sr
    WHERE sr.session_id = s.id AND sr.status = 'running' AND sr.deleted_at IS NULL
  ), 0) AS running_subagents
FROM sessions s
LEFT JOIN messages lm ON lm.id = (
  SELECT m.id FROM messages m
  WHERE m.session_id = s.id
    AND m.rewind_at IS NULL
    AND m.role NOT IN ('message_tombstone', 'context_rebuild', 'agent_switch')
  ORDER BY m.created_at DESC LIMIT 1
)
LEFT JOIN messages la ON la.id = (
  SELECT m.id FROM messages m
  WHERE m.session_id = s.id
    AND m.rewind_at IS NULL
    AND m.role = 'assistant'
  ORDER BY m.created_at DESC LIMIT 1
)
WHERE s.status = 'active'
ORDER BY COALESCE(lm.created_at, s.updated_at) DESC
LIMIT 6;
"#;

        let Some(rows) = query_sqlite_json(&db_path, sql) else {
            return Vec::new();
        };

        let now_sec = Utc::now().timestamp();
        let mut events = Vec::new();

        for row in rows {
            let Some(session_id) = row["session_id"].as_str() else {
                continue;
            };
            let title = row["title"].as_str().unwrap_or("Cindy 会话");
            let working_dir = row["working_dir"].as_str().unwrap_or("");
            let last_msg_id = row["last_msg_id"].as_str().unwrap_or("");
            let last_role = row["last_role"].as_str().unwrap_or("");
            let last_content = row["last_content"].as_str().unwrap_or("");
            let last_assistant_content = row["last_assistant_content"].as_str().unwrap_or("");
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
            let Some((status, event_name, detail)) = map_cindy_state(
                last_role,
                last_content,
                last_assistant_content,
                running_subagents,
                age_secs,
            ) else {
                continue;
            };

            let state_sig = SeenSessionState {
                last_msg_id: last_msg_id.to_string(),
                status,
                running_subagents,
            };

            let prev = self.seen.get(session_id);
            if prev == Some(&state_sig) {
                continue;
            }
            self.seen.insert(session_id.to_string(), state_sig);

            // On initial seed, only surface sessions active in the last 24 hours
            if !self.seeded && age_secs > 86_400 {
                continue;
            }

            let workspace = Path::new(working_dir)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Cindy")
                .to_string();

            let clean_title = clean_one_line(title, 36);
            let session_label = if clean_title.is_empty() {
                "Cindy 会话".into()
            } else {
                clean_title
            };
            // On Done / Waiting, promote Cindy's latest message / question into `title`
            // so even minimalist Maison/Artsy themes surface the latest message prominently!
            let (display_title, display_detail) = match status {
                AgentStatus::Done | AgentStatus::Waiting => (detail, session_label),
                _ => (session_label, detail),
            };
            events.push(IncomingAgentEvent {
                agent: "Cindy".into(),
                event: event_name.into(),
                session_id: Some(format!("cindy-{session_id}")),
                workspace: Some(workspace),
                title: Some(display_title),
                detail: Some(display_detail),
                timestamp: Some(if ts_sec > 0 { ts_sec } else { now_sec }),
                pid: None,
            });
        }

        self.seeded = true;
        events
    }
}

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
}
