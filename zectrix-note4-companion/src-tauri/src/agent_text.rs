//! Turns what an agent wrote and did into the three lines the speaker shows:
//! **headline** (the latest sentence worth reading), **action** (what it is doing right now, in
//! plain words) and **steps** (its own checklist, never estimated). Shared by every source:
//! Cindy, Claude Code, Codex and Antigravity.

use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::events_server::IncomingAgentEvent;
use crate::models::TaskSteps;

pub const HEADLINE_MAX: usize = 72;
pub const ACTION_MAX: usize = 40;
pub const TITLE_MAX: usize = 40;

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

/// The first sentence worth reading from a message: code blocks (including `cindy-ui` cards),
/// tables and rules are skipped, a heading is only used when nothing else is there, markdown is
/// stripped, and long text is cut at a sentence end when possible.
pub fn clean_text(raw: &str, max: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            return json_text(&v).map(|s| clean_text(&s, max)).unwrap_or_default();
        }
    }

    let mut in_fence = false;
    let mut heading: Option<String> = None;
    let mut picked: Option<String> = None;
    for line in trimmed.lines() {
        let l = line.trim();
        if l.starts_with("```") || l.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || l.is_empty() {
            continue;
        }
        if l.starts_with('|') || l.starts_with('<') || is_rule(l) || l.starts_with("![") {
            continue;
        }
        if l.starts_with('#') {
            if heading.is_none() {
                let h = inline_markdown(l.trim_start_matches('#'));
                if !h.is_empty() {
                    heading = Some(h);
                }
            }
            continue;
        }
        let body = strip_list_marker(l);
        let text = inline_markdown(body);
        if text.is_empty() {
            continue;
        }
        match picked.take() {
            // "已经清理完成了：" introduces the next line; say both.
            Some(intro) => {
                picked = Some(format!("{intro}{text}"));
                break;
            }
            None if text.ends_with('：') || text.ends_with(':') => picked = Some(text),
            None => {
                picked = Some(text);
                break;
            }
        }
    }
    let text = picked.or(heading).unwrap_or_default();
    cut(&text, max)
}

/// How a finished turn ends: the sentence that hands the work back to you, if it does. A
/// question ("用哪种方案？") or a request ("插好了告诉我") counts; an offer after the work is
/// done ("要不要我顺便再改一下？") does not, the work itself is finished. Code blocks and
/// `cindy-ui` cards are skipped; only the last two sentences are read.
pub fn asks_user(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            return json_text(&v).and_then(|s| asks_user(&s));
        }
    }
    let mut in_fence = false;
    // (text, is a list item)
    let mut lines: Vec<(String, bool)> = Vec::new();
    for line in trimmed.lines() {
        let l = line.trim();
        if l.starts_with("```") || l.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || l.is_empty() || l.starts_with('|') || l.starts_with('<') || is_rule(l) || l.starts_with("![") {
            continue;
        }
        let body = l.trim_start_matches('#').trim();
        let item = strip_list_marker(body);
        let text = inline_markdown(item);
        if !text.is_empty() {
            lines.push((text, item.len() != body.len()));
        }
    }
    let (last, last_is_item) = lines.last()?;
    let sentences = |line: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut cur = String::new();
        for ch in line.chars() {
            cur.push(ch);
            if matches!(ch, '。' | '！' | '？' | '!' | '?' | '；') {
                let s = cur.trim().to_string();
                if s.chars().count() > 1 {
                    out.push(s);
                }
                cur.clear();
            }
        }
        if !cur.trim().is_empty() {
            out.push(cur.trim().to_string());
        }
        out
    };
    let own = sentences(last);
    let mut tail: Vec<String> = own.iter().rev().take(2).cloned().collect();
    // A list at the end ("重启好了告诉我，我来测：" then the items): its intro line counts too.
    if *last_is_item {
        if let Some((intro, _)) = lines.iter().rev().find(|(_, item)| !item) {
            if let Some(s) = sentences(intro).pop() {
                tail.push(s);
            }
        }
    }
    let end = tail.first()?.clone();
    let lower = |s: &str| s.to_lowercase();
    const OFFERS: [&str; 13] = [
        "要不要我", "需要我", "我可以", "我也可以", "如果你", "如果需要", "如果想", "到时我",
        "want me to", "should i also", "if you'd like", "if you want", "let me know if",
    ];
    const REQUESTS: [&str; 23] = [
        "告诉我", "跟我说", "你确认", "请确认", "确认一下", "等你", "需要你再", "需要你来", "请你", "麻烦你",
        "你来选", "你来定", "选一个", "回复我", "你挑", "你选", "你看看", "你同意", "你觉得",
        "please confirm", "let me know when", "once you've", "your call",
    ];
    // "需要推送的话告诉我" / "要的话跟我说" offer more; "你同意的话我就开工" waits for you.
    let conditional_offer = |s: &str| {
        s.find("的话").map_or(false, |i| {
            let clause = s[..i].rsplit(['，', ',']).next().unwrap_or("");
            clause.contains('要') || clause.contains('想')
        })
    };
    let is_offer = |s: &str| OFFERS.iter().any(|o| lower(s).contains(o)) || conditional_offer(s);
    let is_request = |s: &str| REQUESTS.iter().any(|r| lower(s).contains(r)) && !is_offer(s);
    let is_question = |s: &str| (s.ends_with('？') || s.ends_with('?')) && !is_offer(s);
    let hit = if is_question(&end) || is_request(&end) {
        end.clone()
    } else if is_offer(&end) {
        return None;
    } else {
        tail.iter().skip(1).find(|s| is_request(s) || is_question(s))?.clone()
    };
    let hit = &hit;
    let c = cut(hit, HEADLINE_MAX);
    (!c.is_empty()).then_some(c)
}

/// A tool call that leaves work going after the turn ends: a background command or agent, a
/// monitor, a scheduled wake-up. The agent comes back by itself when it finishes.
pub fn starts_background(name: &str, input: &Value) -> bool {
    matches!(name, "ScheduleWakeup" | "Monitor") && input["stop"].as_bool() != Some(true)
        || input["run_in_background"].as_bool() == Some(true)
}

/// The readable text inside a JSON payload some roles store (`ask_user`, `error`, `thinking`).
pub fn json_text(v: &Value) -> Option<String> {
    if let Some(q) = v["questions"].as_array().and_then(|a| a.first()) {
        if let Some(s) = q["question"].as_str().or_else(|| q["header"].as_str()) {
            return Some(s.to_string());
        }
    }
    for key in ["question", "text", "message", "summary", "title", "error"] {
        if let Some(s) = v[key].as_str() {
            if !s.trim().is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn is_rule(l: &str) -> bool {
    l.len() >= 3 && l.chars().all(|c| matches!(c, '-' | '*' | '_' | '=' | ' '))
}

fn strip_list_marker(l: &str) -> &str {
    let l = l.trim_start_matches('>').trim_start();
    for m in ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "• "] {
        if let Some(rest) = l.strip_prefix(m) {
            return rest.trim_start();
        }
    }
    // "1. " / "12) "
    let digits = l.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits < 4 {
        let rest = &l[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return r.trim_start();
        }
    }
    l
}

/// `[text](url)` → text, drops `**`, `__`, backticks, and collapses whitespace.
fn inline_markdown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().filter(|c| *c != '`').collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '[' {
            if let Some(close) = chars[i + 1..].iter().position(|&x| x == ']') {
                let close = i + 1 + close;
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(end) = chars[close + 2..].iter().position(|&x| x == ')') {
                        out.extend(&chars[i + 1..close]);
                        i = close + 2 + end + 1;
                        continue;
                    }
                }
            }
        }
        if c == '`' || c == '*' || (c == '_' && chars.get(i + 1) == Some(&'_')) {
            i += if c == '_' { 2 } else { 1 };
            continue;
        }
        out.push(c);
        i += 1;
    }
    let mut collapsed = String::with_capacity(out.len());
    let mut space = false;
    for ch in out.trim().chars() {
        if ch.is_whitespace() {
            if !space {
                collapsed.push(' ');
            }
            space = true;
        } else {
            collapsed.push(ch);
            space = false;
        }
    }
    collapsed
}

/// Shortens to `max` characters, preferring to end on a full sentence.
pub fn cut(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.to_string();
    }
    let head: Vec<char> = text.chars().take(max).collect();
    if let Some(pos) = head.iter().rposition(|c| matches!(c, '。' | '！' | '？' | '!' | '?' | '；')) {
        if pos >= 8 {
            return head[..=pos].iter().collect();
        }
    }
    let mut s: String = head[..max.saturating_sub(1)].iter().collect();
    s.push('…');
    s
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn s<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .filter_map(|k| v.get(*k).and_then(|x| x.as_str()))
        .map(str::trim)
        .find(|x| !x.is_empty())
}

fn file_name(p: &str) -> String {
    let p = p.trim().trim_start_matches("file://");
    Path::new(p)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or(p)
        .to_string()
}

/// `cd /some/dir && cargo test 2>&1 | tail` → `cargo test 2>&1 | tail`. Leading `cd` and
/// variable assignments are dropped; a heredoc script shows as "python3 脚本".
pub fn short_command(cmd: &str) -> String {
    let first = cmd.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut rest = first;
    loop {
        let (seg, tail) = split_first_segment(rest);
        let seg_t = seg.trim();
        let is_cd = seg_t == "cd" || seg_t.starts_with("cd ");
        let is_assign = !seg_t.is_empty()
            && !seg_t.contains(' ')
            && seg_t.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
        if (is_cd || is_assign) && !tail.trim().is_empty() {
            rest = tail.trim_start();
            continue;
        }
        break;
    }
    let mut out = rest.trim().to_string();
    if let Some(i) = out.find("<<") {
        let head = out[..i].trim().trim_end_matches(" -").trim_end_matches('-').trim().to_string();
        out = if head.is_empty() { "脚本".into() } else { format!("{head} 脚本") };
    }
    out
}

/// Splits off the first `&&` / `;` separated command, ignoring separators inside quotes.
fn split_first_segment(s: &str) -> (&str, &str) {
    let b = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'\'' | b'"' => quote = Some(c),
                b';' => return (&s[..i], &s[i + 1..]),
                b'&' if b.get(i + 1) == Some(&b'&') => return (&s[..i], &s[i + 2..]),
                _ => {}
            },
        }
        i += 1;
    }
    (s, "")
}

/// What a tool call is doing, in plain words.
pub fn tool_action(name: &str, input: &Value) -> String {
    let raw = name.trim();
    let lower = raw.to_ascii_lowercase();
    let summary = s(input, &["toolSummary", "description"]);
    let text = match lower.as_str() {
        "bash" | "exec_command" | "shell" | "local_shell" | "run_command" | "exec" | "terminal" => {
            match summary {
                Some(d) => d.to_string(),
                None => match s(input, &["command", "cmd", "CommandLine"]) {
                    Some(c) => format!("$ {}", short_command(c)),
                    None => "运行命令".into(),
                },
            }
        }
        "read" | "view_file" | "read_file" | "view_image" | "view_file_outline" => {
            match s(input, &["file_path", "path", "AbsolutePath", "File"]) {
                Some(p) => format!("查看 {}", file_name(p)),
                None => "查看文件".into(),
            }
        }
        "write" | "write_to_file" => match s(input, &["file_path", "path", "TargetFile"]) {
            Some(p) => format!("写入 {}", file_name(p)),
            None => "写入文件".into(),
        },
        "edit" | "multiedit" | "replace_file_content" | "multi_replace_file_content" | "notebookedit" => {
            match s(input, &["file_path", "path", "TargetFile", "notebook_path"]) {
                Some(p) => format!("修改 {}", file_name(p)),
                None => "修改文件".into(),
            }
        }
        "apply_patch" => {
            let patch = s(input, &["input", "patch"]).unwrap_or("");
            match patch
                .lines()
                .find_map(|l| l.strip_prefix("*** Update File: ").or_else(|| l.strip_prefix("*** Add File: ")))
            {
                Some(p) => format!("修改 {}", file_name(p)),
                None => "修改文件".into(),
            }
        }
        "grep" | "glob" | "grep_search" | "find_by_name" | "codebase_search" | "search_files" => {
            match s(input, &["pattern", "Query", "query", "Pattern"]) {
                Some(p) => format!("搜索 {p}"),
                None => "搜索代码".into(),
            }
        }
        "websearch" | "web_search" | "search_web" => match s(input, &["query", "Query"]) {
            Some(q) => format!("搜索网页：{q}"),
            None => "搜索网页".into(),
        },
        "webfetch" | "read_url_content" | "read_url" | "fetch" => match s(input, &["url", "Url"]) {
            Some(u) => format!("打开网页 {}", host(u)),
            None => "打开网页".into(),
        },
        "task" | "agent" | "invoke_subagent" | "spawn_agent" | "run invoke_subagent" => {
            match s(input, &["description", "prompt", "toolSummary"]) {
                Some(d) => format!("派出子任务：{d}"),
                None => "派出子任务".into(),
            }
        }
        "taskcreate" | "taskupdate" | "todowrite" | "update_plan" | "update_steps" | "tasklist"
        | "taskget" | "taskstop" => "整理任务清单".into(),
        "askuserquestion" | "request_user_input" | "request_user_input_async" => {
            json_text(input).unwrap_or_else(|| "向你提问".into())
        }
        "toolsearch" => "查找工具".into(),
        _ => {
            if let Some(d) = summary {
                d.to_string()
            } else if let Some(rest) = raw.strip_prefix("mcp__") {
                // mcp__cindy_browser__call_tool {name:"navigate"} → 调用 cindy_browser·navigate
                let mut parts = rest.splitn(2, "__");
                let server = parts.next().unwrap_or("");
                let tool = parts.next().unwrap_or("");
                let inner = s(input, &["name"]);
                match (tool, inner) {
                    ("call_tool", Some(n)) => format!("调用 {server}·{n}"),
                    ("", _) => format!("调用 {server}"),
                    (t, _) => format!("调用 {t}"),
                }
            } else if raw.is_empty() {
                "执行工具".into()
            } else {
                format!("调用 {raw}")
            }
        }
    };
    cut(&inline_markdown(&text), ACTION_MAX)
}

fn host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest).to_string()
}

// ---------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StepState {
    Todo,
    Doing,
    Done,
}

/// Rebuilds an agent's own checklist from its tool calls.
#[derive(Default, Clone, Debug)]
pub struct StepTracker {
    items: Vec<(String, String, StepState)>,
}

fn step_state(s: &str) -> Option<StepState> {
    match s.trim().to_ascii_lowercase().as_str() {
        "completed" | "complete" | "done" | "finished" => Some(StepState::Done),
        "in_progress" | "in-progress" | "running" | "active" | "doing" => Some(StepState::Doing),
        "pending" | "todo" | "not_started" | "" => Some(StepState::Todo),
        _ => None, // deleted / cancelled / unknown: drop
    }
}

impl StepTracker {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// A tool call that carries plan information.
    pub fn feed_tool(&mut self, name: &str, input: &Value) {
        match name.to_ascii_lowercase().as_str() {
            "todowrite" => self.replace(input["todos"].as_array(), &["content", "activeForm"]),
            "update_plan" => self.replace(input["plan"].as_array(), &["step"]),
            "update_steps" => self.replace(input["steps"].as_array(), &["title"]),
            "taskupdate" => {
                let id = input["taskId"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| input["taskId"].as_i64().map(|n| n.to_string()));
                let Some(id) = id else { return };
                let Some(pos) = self.items.iter().position(|(i, _, _)| *i == id) else {
                    return;
                };
                if let Some(subj) = input["subject"].as_str() {
                    self.items[pos].1 = subj.to_string();
                }
                if let Some(st) = input["status"].as_str() {
                    match step_state(st) {
                        Some(st) => self.items[pos].2 = st,
                        None => {
                            self.items.remove(pos);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// A tool result; Claude Code answers `TaskCreate` with "Task #5 created successfully: …".
    pub fn feed_result(&mut self, text: &str) {
        let t = text.trim();
        let Some(rest) = t.strip_prefix("Task #") else { return };
        let Some((id, tail)) = rest.split_once(" created successfully") else {
            return;
        };
        let subject = tail.trim_start_matches(':').trim();
        // A new batch after everything was finished starts a fresh list.
        if !self.items.is_empty() && self.items.iter().all(|(_, _, s)| *s == StepState::Done) {
            self.items.clear();
        }
        self.items.retain(|(i, _, _)| i != id);
        self.items.push((id.to_string(), subject.to_string(), StepState::Todo));
    }

    fn replace(&mut self, list: Option<&Vec<Value>>, label_keys: &[&str]) {
        let Some(list) = list else { return };
        self.items = list
            .iter()
            .enumerate()
            .filter_map(|(i, it)| {
                let label = label_keys.iter().find_map(|k| it[*k].as_str()).unwrap_or("");
                let st = step_state(it["status"].as_str().unwrap_or("pending"))?;
                Some((i.to_string(), label.to_string(), st))
            })
            .collect();
    }

    pub fn steps(&self) -> Option<TaskSteps> {
        let total = self.items.len() as u32;
        if total < 2 {
            return None;
        }
        let done = self.items.iter().filter(|(_, _, s)| *s == StepState::Done).count() as u32;
        let current = self
            .items
            .iter()
            .find(|(_, _, s)| *s == StepState::Doing)
            .or_else(|| self.items.iter().find(|(_, _, s)| *s == StepState::Todo))
            .map(|(_, l, _)| cut(&inline_markdown(l), ACTION_MAX))
            .unwrap_or_default();
        let doing = self.items.iter().any(|(_, _, s)| *s == StepState::Doing);
        Some(TaskSteps { done, total, current, doing })
    }
}

// ---------------------------------------------------------------------------
// Claude Code transcripts
// ---------------------------------------------------------------------------

#[derive(Default, Debug, Clone)]
pub struct TranscriptSummary {
    /// The latest thing the assistant said in the current turn.
    pub headline: Option<String>,
    /// The prompt that started the current turn.
    pub prompt: Option<String>,
    pub action: Option<String>,
    pub steps: Option<TaskSteps>,
    /// The end of the latest reply hands the work back to the user (see `asks_user`).
    pub asks: Option<String>,
    /// Background work was started since the last prompt or wake-up (see `starts_background`).
    pub background: bool,
}

const TRANSCRIPT_READ_MAX: u64 = 16 * 1024 * 1024;

/// Reads a Claude Code transcript (`~/.claude/projects/<dir>/<session>.jsonl`).
pub fn summarize_claude_transcript(path: &Path) -> Option<TranscriptSummary> {
    let mut f = File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let start = size.saturating_sub(TRANSCRIPT_READ_MAX);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut raw = Vec::new();
    f.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.lines();
    if start > 0 {
        lines.next(); // partial line
    }
    Some(summarize_claude_lines(lines))
}

pub fn summarize_claude_lines<'a>(lines: impl Iterator<Item = &'a str>) -> TranscriptSummary {
    let mut out = TranscriptSummary::default();
    let mut steps = StepTracker::default();
    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if v["isSidechain"].as_bool() == Some(true) || v["isMeta"].as_bool() == Some(true) {
            continue;
        }
        let kind = v["type"].as_str().unwrap_or("");
        let content = &v["message"]["content"];
        match kind {
            "user" => {
                if let Some(t) = content.as_str() {
                    start_turn(&mut out, t);
                    continue;
                }
                for item in content.as_array().into_iter().flatten() {
                    match item["type"].as_str() {
                        Some("text") => start_turn(&mut out, item["text"].as_str().unwrap_or("")),
                        Some("tool_result") => {
                            let c = &item["content"];
                            if let Some(t) = c.as_str() {
                                steps.feed_result(t);
                            } else {
                                for part in c.as_array().into_iter().flatten() {
                                    steps.feed_result(part["text"].as_str().unwrap_or(""));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "assistant" => {
                for item in content.as_array().into_iter().flatten() {
                    match item["type"].as_str() {
                        Some("text") => {
                            let raw = item["text"].as_str().unwrap_or("");
                            let t = clean_text(raw, HEADLINE_MAX);
                            if !t.is_empty() {
                                out.headline = Some(t);
                                out.asks = asks_user(raw);
                            }
                        }
                        Some("tool_use") => {
                            let name = item["name"].as_str().unwrap_or("");
                            let input = &item["input"];
                            steps.feed_tool(name, input);
                            out.asks = None;
                            out.background |= starts_background(name, input);
                            out.action = Some(tool_action(name, input));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    out.steps = steps.steps();
    out
}

fn start_turn(out: &mut TranscriptSummary, prompt: &str) {
    let p = prompt.trim();
    // A prompt, or the notice that background work finished, wakes the agent up again: what it
    // left running before is accounted for.
    if p.starts_with("<task-notification") || !(p.is_empty() || p.starts_with('<') || p.starts_with("Caveat:")) {
        out.background = false;
    }
    // Slash-command plumbing and injected context are not a new request from the user.
    if p.is_empty() || p.starts_with('<') || p.starts_with("Caveat:") {
        return;
    }
    out.prompt = Some(clean_text(p, HEADLINE_MAX));
    out.headline = None;
    out.action = None;
}

// ---------------------------------------------------------------------------
// Hook events
// ---------------------------------------------------------------------------

/// Fills `headline` / `action` / `steps` of an event posted by a hook (Claude Code, Codex,
/// Antigravity) from the raw payload bits the reporter script forwards.
pub fn enrich_hook_event(ev: &mut IncomingAgentEvent) {
    let event = ev.event.trim().to_ascii_lowercase();
    let is_claude = ev.agent.to_ascii_lowercase().contains("claude");

    let summary = if is_claude {
        ev.transcript_path
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .and_then(|p| summarize_claude_transcript(Path::new(p)))
    } else {
        None
    };

    let mut headline: Option<String> = None;
    let mut action: Option<String> = None;
    let mut steps: Option<TaskSteps> = None;

    if let Some(s) = &summary {
        headline = s.headline.clone().or_else(|| s.prompt.clone());
        action = s.action.clone();
        steps = s.steps.clone();
    }
    if let Some(p) = ev.prompt.as_deref().map(|p| clean_text(p, HEADLINE_MAX)).filter(|p| !p.is_empty()) {
        if matches!(event.as_str(), "working" | "start" | "userpromptsubmit") && summary.as_ref().map_or(true, |s| s.headline.is_none()) {
            headline = Some(p);
        }
    }
    if let Some(name) = ev.tool_name.as_deref().filter(|n| !n.trim().is_empty()) {
        let input = ev.tool_input.clone().unwrap_or(Value::Null);
        action = Some(tool_action(name, &input));
        if matches!(event.as_str(), "waiting" | "permissionrequest" | "approval") {
            headline = Some(format!("等你批准：{}", action.clone().unwrap_or_default()));
        }
    }
    if matches!(event.as_str(), "waiting" | "permissionrequest" | "notification" | "approval") {
        if let Some(m) = ev.message.as_deref().map(|m| clean_text(m, HEADLINE_MAX)).filter(|m| !m.is_empty()) {
            if headline.as_deref().map_or(true, |h| !h.starts_with("等你批准")) {
                headline = Some(m);
            }
        }
    }
    if matches!(event.as_str(), "done" | "stop" | "complete" | "completed" | "task_complete") {
        if let Some(m) = ev
            .last_assistant_message
            .as_deref()
            .map(|m| clean_text(m, HEADLINE_MAX))
            .filter(|m| !m.is_empty())
        {
            headline = Some(m);
        }
        action = None;
        // What the reporter already said stands; the payload and the transcript can add to it.
        ev.asks = ev
            .asks
            .take()
            .or_else(|| ev.last_assistant_message.as_deref().and_then(asks_user))
            .or_else(|| summary.as_ref().and_then(|s| s.asks.clone()));
        ev.background |= summary.as_ref().map_or(false, |s| s.background);
    }

    if ev.headline.is_none() {
        ev.headline = headline;
    }
    if ev.action.is_none() {
        ev.action = action;
    }
    if ev.steps.is_none() {
        ev.steps = steps;
    }
    // The hook's `title` is only the folder name; keep it as the source label.
    let legacy = ev.headline.clone().or_else(|| ev.action.clone());
    if legacy.is_some() {
        ev.detail = legacy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_reply_that_hands_the_work_back() {
        // Questions and requests at the end hand the turn back.
        assert_eq!(asks_user("改好了两版。\n\n你想用 A 还是 B？").as_deref(), Some("你想用 A 还是 B？"));
        assert!(asks_user("现在写入。插好 USB 后告诉我。").is_some());
        assert!(asks_user("Which layout should I keep?").is_some());
        // Offers after finished work do not.
        assert_eq!(asks_user("全部改完并推送了。要不要我顺便更新一下 README？"), None);
        assert_eq!(asks_user("Done. Want me to also add tests?"), None);
        assert_eq!(asks_user("测试全部通过，已经提交。"), None);
        // A question earlier in the reply is not the ending.
        assert_eq!(asks_user("为什么会这样？因为缓存没清。\n\n已经修好了。"), None);
        // Code blocks and cindy-ui cards are skipped.
        let ui = "已经修好了。\n\n```cindy-ui\n{\"label\":\"再来一次？\"}\n```";
        assert_eq!(asks_user(ui), None);
        let ask_ui = "两种都能做，你选哪个？\n\n```cindy-ui\n{\"label\":\"A\"}\n```";
        assert!(asks_user(ask_ui).is_some());
    }

    #[test]
    fn background_work_keeps_the_turn_going() {
        assert!(starts_background("Bash", &json!({"command": "make", "run_in_background": true})));
        assert!(starts_background("ScheduleWakeup", &json!({"delaySeconds": 600})));
        assert!(!starts_background("ScheduleWakeup", &json!({"stop": true})));
        assert!(!starts_background("Bash", &json!({"command": "ls"})));
        let lines = [
            r#"{"type":"user","message":{"content":"跑一下全部测试"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"cargo test","run_in_background":true}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"测试在后台跑，好了我再看。"}],"stop_reason":"end_turn"}}"#,
        ];
        let s = summarize_claude_lines(lines.iter().copied());
        assert!(s.background);
        // The finish notice wakes it up; the next ending stands on its own.
        let mut more = lines.to_vec();
        more.push(r#"{"type":"user","message":{"content":"<task-notification>done</task-notification>"}}"#);
        more.push(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"全部通过。"}],"stop_reason":"end_turn"}}"#);
        let s = summarize_claude_lines(more.iter().copied());
        assert!(!s.background);
        assert_eq!(s.asks, None);
    }

    #[test]
    fn clean_text_skips_headings_tables_and_cards() {
        let raw = "## 完成总结\n\n```cindy-ui\n{\"version\":1}\n```\n| a | b |\n|---|---|\n**README** 和 `.gitignore` 已推送到[远程仓库](https://x)。后面还有很多很多字。";
        assert_eq!(clean_text(raw, 72), "README 和 .gitignore 已推送到远程仓库。后面还有很多很多字。");
        assert_eq!(clean_text("## 只有标题", 72), "只有标题");
        assert_eq!(clean_text("- 第一条\n- 第二条", 72), "第一条");
        assert_eq!(clean_text("已经清理完成了：\n\n- 删除 3 个分支", 72), "已经清理完成了：删除 3 个分支");
        let long = "三个焦点卡 Bug 已修复，已推送到 GitHub 的 main。接下来还要做真机测试和声音确认，以及更多的事情需要处理。";
        assert_eq!(clean_text(long, 40), "三个焦点卡 Bug 已修复，已推送到 GitHub 的 main。");
        assert_eq!(clean_text(r#"{"questions":[{"question":"要合并吗？"}]}"#, 72), "要合并吗？");
    }

    #[test]
    fn tool_actions_read_like_words() {
        assert_eq!(tool_action("Bash", &json!({"command":"cd /a/b && cargo test 2>&1 | tail"})), "$ cargo test 2>&1 | tail");
        assert_eq!(tool_action("Bash", &json!({"command":"ls","description":"列出文件"})), "列出文件");
        assert_eq!(short_command("B=~/x; cd $B && venv/bin/python -I run.py"), "venv/bin/python -I run.py");
        assert_eq!(short_command("python3 - <<'EOF'\nprint(1)\nEOF"), "python3 脚本");
        assert_eq!(short_command("echo 'a;b' && ls"), "echo 'a;b' && ls");
        assert_eq!(tool_action("Edit", &json!({"file_path":"/x/FocusPage.java"})), "修改 FocusPage.java");
        assert_eq!(tool_action("run_command", &json!({"CommandLine":"git status","toolSummary":"Verify clean workspace"})), "Verify clean workspace");
        assert_eq!(tool_action("mcp__cindy_browser__call_tool", &json!({"name":"navigate"})), "调用 cindy_browser·navigate");
        assert_eq!(tool_action("WebSearch", &json!({"query":"LX04"})), "搜索网页：LX04");
    }

    #[test]
    fn steps_follow_task_create_and_update() {
        let mut t = StepTracker::default();
        t.feed_result("Task #1 created successfully: 读数据");
        t.feed_result("Task #2 created successfully: 改卡片");
        t.feed_result("Task #3 created successfully: 测试");
        t.feed_tool("TaskUpdate", &json!({"taskId":"1","status":"completed"}));
        t.feed_tool("TaskUpdate", &json!({"taskId":"2","status":"in_progress"}));
        assert_eq!(t.steps(), Some(TaskSteps { done: 1, total: 3, current: "改卡片".into(), doing: true }));
        t.feed_tool("TaskUpdate", &json!({"taskId":"3","status":"deleted"}));
        t.feed_tool("TaskUpdate", &json!({"taskId":"2","status":"completed"}));
        assert_eq!(t.steps(), Some(TaskSteps { done: 2, total: 2, current: String::new(), ..Default::default() }));
        // A new batch after everything finished starts over.
        t.feed_result("Task #4 created successfully: 下一轮");
        t.feed_result("Task #5 created successfully: 再下一步");
        assert_eq!(t.steps().unwrap().total, 2);

        let mut p = StepTracker::default();
        p.feed_tool("update_plan", &json!({"plan":[{"step":"a","status":"completed"},{"step":"b","status":"in_progress"},{"step":"c","status":"pending"}]}));
        assert_eq!(p.steps(), Some(TaskSteps { done: 1, total: 3, current: "b".into(), doing: true }));
    }

    #[test]
    fn claude_transcript_keeps_only_the_current_turn() {
        let lines = [
            r#"{"type":"user","message":{"role":"user","content":"第一轮"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"旧的回答"}]}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"帮我修一下登录"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"查原因","status":"completed"},{"content":"改代码","status":"in_progress"}]}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"找到原因了：token 过期没刷新。"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"/a/login.ts"}}]}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"子任务的话"}]}}"#,
        ];
        let s = summarize_claude_lines(lines.into_iter());
        assert_eq!(s.prompt.as_deref(), Some("帮我修一下登录"));
        assert_eq!(s.headline.as_deref(), Some("找到原因了：token 过期没刷新。"));
        assert_eq!(s.action.as_deref(), Some("修改 login.ts"));
        assert_eq!(s.steps, Some(TaskSteps { done: 1, total: 2, current: "改代码".into(), doing: true }));
    }

    #[test]
    fn hook_events_get_three_lines() {
        let mut ev = IncomingAgentEvent {
            agent: "Claude Code".into(),
            event: "working".into(),
            tool_name: Some("Bash".into()),
            tool_input: Some(json!({"command":"npm test"})),
            prompt: None,
            ..Default::default()
        };
        enrich_hook_event(&mut ev);
        assert_eq!(ev.action.as_deref(), Some("$ npm test"));

        let mut done = IncomingAgentEvent {
            agent: "Codex".into(),
            event: "done".into(),
            last_assistant_message: Some("## 结果\n测试全部通过。".into()),
            ..Default::default()
        };
        enrich_hook_event(&mut done);
        assert_eq!(done.headline.as_deref(), Some("测试全部通过。"));
        assert_eq!(done.detail.as_deref(), Some("测试全部通过。"));
    }
}

