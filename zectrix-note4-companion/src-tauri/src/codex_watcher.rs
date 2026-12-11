use chrono::DateTime;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::events_server::IncomingAgentEvent;
use crate::agent_text::{self, StepTracker};
use crate::models::AgentStatus;

#[derive(Default)]
struct SessionCursor {
    offset: u64,
    turn_id: Option<String>,
    turn_started: Option<i64>,
    thread_id: Option<String>,
    workspace: String,
    cwd: String,
    title: String,
    state: Option<AgentStatus>,
    discarding: bool,
    /// What Codex last said in the current turn, the prompt that started it, its latest tool call
    /// and its `update_plan` checklist.
    said: Option<String>,
    /// The last reply hands the work back (see `agent_text::asks_user`).
    asks: Option<String>,
    prompt: Option<String>,
    action: Option<String>,
    question: Option<String>,
    plan: StepTracker,
}

/// Zero-config local Codex session watcher (reads ~/.codex/sessions). Besides turn start/end it
/// keeps the latest sentence Codex said, the command it is running and its plan, so the speaker can
/// show progress. Everything stays on this Mac and the speaker on your desk; tool output and file
/// contents are never read.
pub struct CodexSessionWatcher {
    sessions_root: PathBuf,
    cursors: HashMap<PathBuf, SessionCursor>,
    seeded: bool,
    seed_window: i64,
}

impl CodexSessionWatcher {
    pub fn new(codex_home: PathBuf) -> Self {
        Self {
            sessions_root: codex_home.join("sessions"),
            cursors: HashMap::new(),
            seeded: false,
            seed_window: 86_400,
        }
    }

    /// How far back the first scan reaches (default one day).
    pub fn with_seed_window(mut self, secs: i64) -> Self {
        self.seed_window = secs;
        self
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
                    c.cwd = cwd.to_string();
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
            let mut changed_at: Option<i64> = None;
            let mut lifecycle = false;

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

                match (v["type"].as_str().unwrap_or(""), kind) {
                    ("event_msg", "task_started") => {
                        c.turn_started = Some(at);
                        if let Some(turn) = p["turn_id"].as_str() {
                            c.turn_id = Some(turn.to_string());
                        }
                        c.state = Some(AgentStatus::Working);
                        c.said = None;
                        c.asks = None;
                        c.prompt = None;
                        c.action = None;
                        c.question = None;
                        lifecycle = true;
                    }
                    ("event_msg", "task_complete" | "task_completed") => {
                        if let Some(m) = p["last_agent_message"].as_str() {
                            c.asks = agent_text::asks_user(m);
                            let t = agent_text::clean_text(m, agent_text::HEADLINE_MAX);
                            if !t.is_empty() {
                                c.said = Some(t);
                            }
                        }
                        c.state = Some(AgentStatus::Done);
                        c.action = None;
                        lifecycle = true;
                    }
                    ("event_msg", "turn_aborted") => {
                        c.state = Some(AgentStatus::Error);
                        c.action = None;
                        lifecycle = true;
                    }
                    ("event_msg", "agent_message") => {
                        let t = agent_text::clean_text(p["message"].as_str().unwrap_or(""), agent_text::HEADLINE_MAX);
                        if t.is_empty() {
                            continue;
                        }
                        c.said = Some(t);
                    }
                    ("response_item", "message") => {
                        let role = p["role"].as_str().unwrap_or("");
                        let text: String = p["content"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|it| it["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        let t = agent_text::clean_text(&text, agent_text::HEADLINE_MAX);
                        // Injected context (<environment_context>, <tools>…) is not a message.
                        if t.is_empty() || text.trim_start().starts_with('<') {
                            continue;
                        }
                        match role {
                            "assistant" => c.said = Some(t),
                            "user" => c.prompt = Some(t),
                            _ => continue,
                        }
                    }
                    ("response_item", "function_call" | "custom_tool_call") => {
                        let name = p["name"].as_str().unwrap_or("");
                        let input = codex_tool_input(p);
                        if name.ends_with("request_user_input") || name.ends_with("request_user_input_async") {
                            c.state = Some(AgentStatus::Waiting);
                            c.question = agent_text::json_text(&input)
                                .map(|q| agent_text::clean_text(&q, agent_text::HEADLINE_MAX));
                            lifecycle = true;
                        } else {
                            c.plan.feed_tool(name, &input);
                            c.action = Some(agent_text::tool_action(codex_tool_name(name, p), &input));
                            if c.state == Some(AgentStatus::Waiting) {
                                c.state = Some(AgentStatus::Working);
                                lifecycle = true;
                            }
                        }
                    }
                    _ => continue,
                }
                changed_at = Some(at);
            }

            // Progress inside a running turn is worth an update too, not only start / end.
            let worth_sending = lifecycle || c.state == Some(AgentStatus::Working);
            if let (Some(at), Some(state), true) = (changed_at, c.state, worth_sending) {
                let session_id = c
                    .thread_id
                    .clone()
                    .or_else(|| c.turn_id.clone())
                    .unwrap_or_else(|| format!("codex-{}", c.workspace));
                let headline = match state {
                    AgentStatus::Waiting => c.question.clone().or_else(|| c.said.clone()).unwrap_or_else(|| "Codex 在等你回复".into()),
                    AgentStatus::Error => "本轮任务已中止".into(),
                    AgentStatus::Done => c.said.clone().unwrap_or_else(|| "本轮任务已完成".into()),
                    _ => c.said.clone().or_else(|| c.prompt.clone()).unwrap_or_else(|| "思考中…".into()),
                };
                let action = match state {
                    AgentStatus::Working | AgentStatus::Waiting => c.action.clone().unwrap_or_else(|| "思考中…".into()),
                    _ => String::new(),
                };
                last_event = Some(IncomingAgentEvent {
                    agent: "Codex".into(),
                    event: match state {
                        AgentStatus::Working => "working",
                        AgentStatus::Waiting => "waiting",
                        AgentStatus::Done => "done",
                        AgentStatus::Error => "error",
                        AgentStatus::Idle => "idle",
                    }
                    .into(),
                    session_id: Some(session_id),
                    workspace: Some(c.workspace.clone()),
                    cwd: Some(c.cwd.clone()).filter(|d| !d.is_empty()),
                    turn_started_at: c.turn_started,
                    title: Some(agent_text::clean_text(&c.title, agent_text::TITLE_MAX)),
                    detail: Some(headline.clone()),
                    timestamp: Some(at),
                    headline: Some(headline),
                    action: Some(action),
                    steps: c.plan.steps(),
                    asks: c.asks.clone().filter(|_| state == AgentStatus::Done),
                    ..Default::default()
                });
            }

            c.offset += consumed as u64;
            if let Some(ev) = last_event {
                // On very first seed scan, only surface recent events (within 24h)
                let now = chrono::Utc::now().timestamp();
                if self.seeded || now.saturating_sub(ev.timestamp.unwrap_or(0)) < self.seed_window {
                    events.push(ev);
                }
            }
        }

        self.seeded = true;
        events
    }
}

/// Tool arguments as JSON. `function_call` carries a JSON string; the `exec` custom tool carries
/// JavaScript such as `tools.exec_command({cmd:"cargo test"})`, from which the command is pulled.
fn codex_tool_input(p: &Value) -> Value {
    if let Some(args) = p["arguments"].as_str() {
        return serde_json::from_str(args).unwrap_or(Value::Null);
    }
    let input = p["input"].as_str().unwrap_or("");
    if p["name"].as_str() == Some("apply_patch") {
        return serde_json::json!({ "input": input });
    }
    if let Some(cmd) = js_string_prop(input, "cmd").or_else(|| js_string_prop(input, "command")) {
        return serde_json::json!({ "cmd": cmd });
    }
    Value::Null
}

/// The tool inside Codex's `exec` wrapper (`tools.exec_command(...)` → `exec_command`).
fn codex_tool_name<'a>(name: &'a str, p: &'a Value) -> &'a str {
    if name != "exec" {
        return name;
    }
    let input = p["input"].as_str().unwrap_or("");
    input
        .split("tools.")
        .nth(1)
        .and_then(|rest| rest.split('(').next())
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(name)
}

/// Reads `key:"..."` (a JSON-style string literal) out of a snippet of JavaScript.
fn js_string_prop(src: &str, key: &str) -> Option<String> {
    for pat in [format!("{key}:\""), format!("\"{key}\":\""), format!("{key}: \"")] {
        if let Some(i) = src.find(&pat) {
            let start = i + pat.len() - 1; // at the opening quote
            let bytes = src.as_bytes();
            let mut j = start + 1;
            while j < bytes.len() {
                match bytes[j] {
                    b'\\' => j += 2,
                    b'"' => {
                        return serde_json::from_str::<String>(&src[start..=j]).ok();
                    }
                    _ => j += 1,
                }
            }
        }
    }
    None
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn line(v: serde_json::Value) -> String {
        v.to_string() + "\n"
    }

    #[test]
    fn codex_turn_reports_sentence_command_and_plan() {
        let dir = tempfile::tempdir().unwrap();
        let day = dir.path().join("sessions/2026/12/04");
        fs::create_dir_all(&day).unwrap();
        let file = day.join("rollout-test.jsonl");
        let now = chrono::Utc::now().to_rfc3339();
        let mut f = File::create(&file).unwrap();
        for v in [
            serde_json::json!({"timestamp": now, "type":"session_meta","payload":{"id":"thread-1","cwd":"/u/ai_display"}}),
            serde_json::json!({"timestamp": now, "type":"event_msg","payload":{"type":"task_started","turn_id":"t1"}}),
            serde_json::json!({"timestamp": now, "type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"}]}}),
            serde_json::json!({"timestamp": now, "type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"帮我跑一下测试"}]}}),
            serde_json::json!({"timestamp": now, "type":"response_item","payload":{"type":"function_call","name":"update_plan","arguments":"{\"plan\":[{\"step\":\"跑测试\",\"status\":\"in_progress\"},{\"step\":\"修复\",\"status\":\"pending\"}]}"}}),
            serde_json::json!({"timestamp": now, "type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"我先跑一遍测试看看。"}]}}),
            serde_json::json!({"timestamp": now, "type":"response_item","payload":{"type":"custom_tool_call","name":"exec","input":"const r=await tools.exec_command({cmd:\"cd /u/ai_display && cargo test\"});"}}),
        ] {
            f.write_all(line(v).as_bytes()).unwrap();
        }
        drop(f);

        let mut w = CodexSessionWatcher::new(dir.path().to_path_buf());
        let evs = w.scan();
        assert_eq!(evs.len(), 1);
        let ev = &evs[0];
        assert_eq!(ev.event, "working");
        assert_eq!(ev.headline.as_deref(), Some("我先跑一遍测试看看。"));
        assert_eq!(ev.action.as_deref(), Some("$ cargo test"));
        assert_eq!(ev.steps.as_ref().map(|s| (s.done, s.total)), Some((0, 2)));
        assert_eq!(ev.title.as_deref(), Some("ai_display"));

        let mut f = fs::OpenOptions::new().append(true).open(&file).unwrap();
        f.write_all(
            line(serde_json::json!({"timestamp": now, "type":"event_msg","payload":{"type":"task_complete","last_agent_message":"## 结果\n测试全部通过。"}}))
                .as_bytes(),
        )
        .unwrap();
        drop(f);
        let evs = w.scan();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].event, "done");
        assert_eq!(evs[0].headline.as_deref(), Some("测试全部通过。"));
        assert_eq!(evs[0].action.as_deref(), Some(""));
    }
}
