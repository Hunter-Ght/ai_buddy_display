//! Zero-config Claude Code watcher: reads the transcripts Claude Code keeps on this Mac
//! (`~/.claude/projects/<project>/<session>.jsonl`), read only, so a fresh install shows Claude
//! Code work without installing hooks. Hooks stay the richer path (the speaker's 允许 / 拒绝 and
//! exact permission prompts); while they are configured this watcher stands aside.
//!
//! From each recent transcript: whether a turn is running, waiting (AskUserQuestion), done or
//! interrupted; the latest sentence, the current action and the checklist (shared with the hook
//! path, see `agent_text::summarize_claude_lines`). Tool output and file contents are never shown.
//!
//! Sessions driven by Cindy (which runs on the same engine and writes here too) are skipped: the
//! Cindy watcher already follows them.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::DateTime;
use serde_json::Value;

use crate::agent_text;
use crate::events_server::IncomingAgentEvent;
use crate::models::AgentStatus;

/// Only the end of a long transcript is read (a turn's own lines are near the end).
const READ_TAIL: u64 = 4 * 1024 * 1024;
/// A turn left "running" with no line for this long: Claude Code was closed or crashed.
const STALE_WORKING_SECS: i64 = 20 * 60;
/// How many recent sessions are followed.
const MAX_SESSIONS: usize = 12;

#[derive(Default)]
struct Cursor {
    /// File size and mtime at the last read: unchanged files are not read again.
    seen: (u64, i64),
    cindy: bool,
    /// What was last reported, so only changes are sent.
    last: Option<(AgentStatus, String, String, String)>,
}

pub struct ClaudeSessionWatcher {
    projects: PathBuf,
    cursors: HashMap<PathBuf, Cursor>,
    seed_window: i64,
}

#[derive(Debug, Default, PartialEq)]
struct Reading {
    state: Option<AgentStatus>,
    session_id: String,
    cwd: String,
    title: String,
    question: Option<String>,
    last_at: i64,
    /// When the current turn's prompt came in.
    turn_at: i64,
    cindy: bool,
}

impl ClaudeSessionWatcher {
    pub fn new(claude_home: PathBuf) -> Self {
        Self { projects: claude_home.join("projects"), cursors: HashMap::new(), seed_window: 86_400 }
    }

    pub fn scan(&mut self) -> Vec<IncomingAgentEvent> {
        let now = chrono::Utc::now().timestamp();
        let mut files = recent_transcripts(&self.projects, now - self.seed_window);
        files.sort_by_key(|(_, _, m)| std::cmp::Reverse(*m));
        files.truncate(MAX_SESSIONS);
        self.cursors.retain(|p, _| files.iter().any(|(x, _, _)| x == p));

        let mut events = Vec::new();
        for (path, size, mtime) in files {
            let c = self.cursors.entry(path.clone()).or_default();
            if c.cindy {
                continue;
            }
            // A running turn is re-checked even when the file is quiet (it may have gone stale).
            let running = matches!(c.last.as_ref().map(|l| l.0), Some(AgentStatus::Working));
            if c.seen == (size, mtime) && !running {
                continue;
            }
            c.seen = (size, mtime);
            let Some(text) = read_tail(&path, size) else { continue };
            if path.to_string_lossy().contains("CindyGlobal") {
                c.cindy = true;
                continue;
            }
            let r = read_state(text.lines());
            if r.cindy {
                c.cindy = true;
                continue;
            }
            let Some(mut state) = r.state else { continue };
            if state == AgentStatus::Working && now - r.last_at.max(mtime) > STALE_WORKING_SECS {
                state = AgentStatus::Idle;
            }
            let summary = agent_text::summarize_claude_lines(text.lines());
            let headline = match state {
                AgentStatus::Waiting => r.question.clone().or(summary.headline.clone()),
                AgentStatus::Idle => Some("本轮已中断".to_string()),
                _ => summary.headline.clone().or(summary.prompt.clone()),
            }
            .unwrap_or_else(|| "Claude Code 在工作".into());
            let action = if state == AgentStatus::Working { summary.action.clone() } else { None };
            let steps_key = summary.steps.as_ref().map(|s| format!("{}/{}", s.done, s.total)).unwrap_or_default();
            let key = (state, headline.clone(), action.clone().unwrap_or_default(), steps_key);
            if c.last.as_ref() == Some(&key) {
                continue;
            }
            c.last = Some(key);

            let workspace = Path::new(&r.cwd)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("claude")
                .to_string();
            let title = if r.title.is_empty() { summary.prompt.clone().unwrap_or_else(|| workspace.clone()) } else { r.title.clone() };
            events.push(IncomingAgentEvent {
                agent: "Claude Code".into(),
                event: match state {
                    AgentStatus::Working => "working",
                    AgentStatus::Waiting => "waiting",
                    AgentStatus::Done => "done",
                    AgentStatus::Error => "error",
                    AgentStatus::Idle => "idle",
                }
                .into(),
                // The same id the hooks use: switching between the two paths keeps one task.
                session_id: Some(r.session_id.clone()).filter(|s| !s.is_empty()),
                workspace: Some(workspace),
                cwd: Some(r.cwd.clone()).filter(|s| !s.is_empty()),
                turn_started_at: Some(r.turn_at).filter(|t| *t > 0),
                title: Some(agent_text::clean_text(&title, agent_text::TITLE_MAX)),
                detail: Some(headline.clone()),
                headline: Some(headline),
                action,
                steps: summary.steps.clone(),
                asks: summary.asks.clone().filter(|_| state == AgentStatus::Done),
                background: state == AgentStatus::Done && summary.background,
                // The transcript's own time: a silent running turn shows as quiet on the speaker.
                timestamp: Some(if r.last_at > 0 { r.last_at } else { mtime }),
                ..Default::default()
            });
        }
        events
    }
}

/// `(path, size, mtime)` of transcripts touched since `since` (subagent transcripts excluded).
fn recent_transcripts(projects: &Path, since: i64) -> Vec<(PathBuf, u64, i64)> {
    let mut out = Vec::new();
    let Ok(dirs) = fs::read_dir(projects) else { return out };
    for d in dirs.flatten() {
        let Ok(files) = fs::read_dir(d.path()) else { continue };
        for f in files.flatten() {
            let p = f.path();
            if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Ok(m) = f.metadata() else { continue };
            let mtime = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            if mtime >= since {
                out.push((p, m.len(), mtime));
            }
        }
    }
    out
}

fn read_tail(path: &Path, size: u64) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let start = size.saturating_sub(READ_TAIL);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut raw = Vec::new();
    f.take(READ_TAIL).read_to_end(&mut raw).ok()?;
    let mut text = String::from_utf8_lossy(&raw).into_owned();
    if start > 0 {
        // Drop the partial first line.
        let cut = text.find('\n').map(|i| i + 1).unwrap_or(text.len());
        text.drain(..cut);
    }
    Some(text)
}

fn user_text(v: &Value) -> Option<String> {
    let c = &v["message"]["content"];
    if let Some(s) = c.as_str() {
        return Some(s.to_string());
    }
    c.as_array()?.iter().find_map(|i| (i["type"].as_str() == Some("text")).then(|| i["text"].as_str().unwrap_or("").to_string()))
}

/// Where the session stands, from its lines in order.
fn read_state<'a>(lines: impl Iterator<Item = &'a str>) -> Reading {
    let mut r = Reading::default();
    for line in lines {
        if line.contains("\"name\":\"mcp__cindy") || line.contains("[客户端说明]") || line.contains("[Session handoff") {
            r.cindy = true;
            return r;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(t) = v["aiTitle"].as_str() {
            r.title = t.to_string();
        }
        if v["isSidechain"].as_bool() == Some(true) || v["isMeta"].as_bool() == Some(true) {
            continue;
        }
        if let Some(s) = v["sessionId"].as_str() {
            r.session_id = s.to_string();
        }
        if let Some(d) = v["cwd"].as_str() {
            r.cwd = d.to_string();
        }
        let at = v["timestamp"].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp());
        let before = r.state;
        match v["type"].as_str().unwrap_or("") {
            "user" => {
                let has_result = v["message"]["content"]
                    .as_array()
                    .map_or(false, |a| a.iter().any(|i| i["type"].as_str() == Some("tool_result")));
                let text = user_text(&v).unwrap_or_default();
                let t = text.trim();
                if t.starts_with("[Request interrupted by user") {
                    r.state = Some(AgentStatus::Idle);
                } else if has_result {
                    if r.state.is_some() {
                        r.state = Some(AgentStatus::Working);
                        r.question = None;
                    }
                } else if !t.is_empty() && !t.starts_with('<') && !t.starts_with("Caveat:") {
                    r.state = Some(AgentStatus::Working); // a new prompt
                    r.question = None;
                    if let Some(at) = at {
                        r.turn_at = at;
                    }
                }
            }
            "assistant" => {
                let m = &v["message"];
                let mut asked = None;
                let mut tool = false;
                for i in m["content"].as_array().into_iter().flatten() {
                    if i["type"].as_str() == Some("tool_use") {
                        tool = true;
                        if i["name"].as_str() == Some("AskUserQuestion") {
                            asked = agent_text::json_text(&i["input"])
                                .map(|q| agent_text::clean_text(&q, agent_text::HEADLINE_MAX))
                                .or_else(|| Some("Claude Code 在等你回答".into()));
                        }
                    }
                }
                if asked.is_some() {
                    r.state = Some(AgentStatus::Waiting);
                    r.question = asked;
                } else if tool || m["stop_reason"].as_str() == Some("tool_use") {
                    r.state = Some(AgentStatus::Working);
                } else if matches!(m["stop_reason"].as_str(), Some("end_turn") | Some("stop_sequence")) {
                    r.state = Some(AgentStatus::Done);
                } else if r.state.is_none() {
                    r.state = Some(AgentStatus::Working);
                }
            }
            "system" if v["subtype"].as_str() == Some("api_error") => {
                // Claude Code retries these itself; the turn is still on.
            }
            _ => {}
        }
        if let (Some(at), true) = (at, r.state.is_some() && (before != r.state || matches!(v["type"].as_str(), Some("user" | "assistant")))) {
            r.last_at = at;
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROMPT: &str = r#"{"type":"user","sessionId":"s1","cwd":"/u/proj","timestamp":"2026-12-10T10:00:00Z","message":{"role":"user","content":"修一下登录页"}}"#;
    const TOOL: &str = r#"{"type":"assistant","sessionId":"s1","cwd":"/u/proj","timestamp":"2026-12-10T10:00:05Z","message":{"role":"assistant","stop_reason":"tool_use","content":[{"type":"tool_use","name":"Read","input":{"file_path":"/u/proj/login.tsx"}}]}}"#;
    const RESULT: &str = r#"{"type":"user","sessionId":"s1","cwd":"/u/proj","timestamp":"2026-12-10T10:00:06Z","message":{"role":"user","content":[{"type":"tool_result","content":"..."}]}}"#;
    const DONE: &str = r#"{"type":"assistant","sessionId":"s1","cwd":"/u/proj","timestamp":"2026-12-10T10:01:00Z","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"登录页修好了。"}]}}"#;
    const ASK: &str = r#"{"type":"assistant","sessionId":"s1","cwd":"/u/proj","timestamp":"2026-12-10T10:00:30Z","message":{"role":"assistant","stop_reason":"tool_use","content":[{"type":"tool_use","name":"AskUserQuestion","input":{"questions":[{"question":"要保留旧样式吗？"}]}}]}}"#;

    #[test]
    fn follows_a_turn() {
        let r = read_state([PROMPT, TOOL].into_iter());
        assert_eq!(r.state, Some(AgentStatus::Working));
        assert_eq!(r.session_id, "s1");
        assert_eq!(r.cwd, "/u/proj");
        let r = read_state([PROMPT, TOOL, RESULT, ASK].into_iter());
        assert_eq!(r.state, Some(AgentStatus::Waiting));
        assert!(r.question.unwrap().contains("保留旧样式"));
        let r = read_state([PROMPT, TOOL, RESULT, DONE].into_iter());
        assert_eq!(r.state, Some(AgentStatus::Done));
        assert_eq!(r.last_at, DateTime::parse_from_rfc3339("2026-12-10T10:01:00Z").unwrap().timestamp());
    }

    #[test]
    fn skips_cindy_sessions() {
        let cindy = r#"{"type":"user","sessionId":"s2","message":{"role":"user","content":"[客户端说明] 系统追加"}}"#;
        assert!(read_state([PROMPT, cindy].into_iter()).cindy);
    }

    #[test]
    fn reports_from_a_projects_folder() {
        let home = std::env::temp_dir().join(format!("lx04-claude-{}", std::process::id()));
        let dir = home.join("projects").join("-u-proj");
        fs::create_dir_all(&dir).unwrap();
        let now = chrono::Utc::now();
        let ts = |s: i64| (now + chrono::Duration::seconds(s)).to_rfc3339();
        let lines = [
            PROMPT.replace("2026-12-10T10:00:00Z", &ts(-30)),
            TOOL.replace("2026-12-10T10:00:05Z", &ts(-20)),
        ];
        fs::write(dir.join("s1.jsonl"), lines.join("\n") + "\n").unwrap();
        let mut w = ClaudeSessionWatcher::new(home.clone());
        let ev = w.scan();
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].event, "working");
        assert_eq!(ev[0].workspace.as_deref(), Some("proj"));
        assert_eq!(ev[0].cwd.as_deref(), Some("/u/proj"));
        assert!(ev[0].action.as_deref().unwrap_or("").contains("login.tsx"));
        assert!(w.scan().is_empty(), "nothing new, nothing sent");
        let _ = fs::remove_dir_all(&home);
    }
}
