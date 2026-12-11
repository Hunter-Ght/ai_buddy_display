//! The work log behind the speaker's 今天 page: every turn an agent works, from start to end.
//!
//! The task list keeps one entry per session and restarts its clock with each new turn, so it
//! cannot tell how long anyone worked today. This log keeps each turn on its own (a long Cindy
//! or Claude Code conversation is many turns), uses the turn's real start when the watcher knows
//! it, and is saved to disk so a restart of this app keeps the day. Two days are kept.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use crate::models::{AgentStatus, AgentTask};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub id: String,
    pub agent: String,
    pub start: i64,
    /// None while the turn is still going.
    pub end: Option<i64>,
    pub status: AgentStatus,
}

#[derive(Default)]
struct Log {
    turns: Vec<Turn>,
    path: Option<PathBuf>,
    loaded: bool,
}

static LOG: LazyLock<Mutex<Log>> = LazyLock::new(|| Mutex::new(Log::default()));

/// Two sightings of a turn's start this close are the same turn.
const SAME_TURN_SECS: i64 = 90;
/// A turn longer than this is not believed (a session left open): it counts this much.
pub const MAX_TURN_SECS: i64 = 6 * 3600;
const KEEP_SECS: i64 = 2 * 86_400;

#[cfg(not(test))]
fn default_path() -> PathBuf {
    crate::models::Settings::storage_dir().join("worklog.json")
}

#[cfg(test)]
fn default_path() -> PathBuf {
    std::env::temp_dir().join(format!("lx04-worklog-test-{}.json", std::process::id()))
}

/// Tests that touch the shared log take this first.
#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

fn ensure_loaded(log: &mut Log) {
    if log.loaded {
        return;
    }
    log.loaded = true;
    let path = log.path.clone().unwrap_or_else(default_path);
    if let Ok(raw) = std::fs::read(&path) {
        if let Ok(turns) = serde_json::from_slice::<Vec<Turn>>(&raw) {
            log.turns = turns;
        }
    }
    log.path = Some(path);
}

fn save(log: &Log) {
    let Some(path) = log.path.as_ref() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(raw) = serde_json::to_vec(&log.turns) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// Notes an event of task `id`: a turn starts, goes on or ends. `at` is the event's time,
/// `turn_start` the turn's real start when the source knows it.
pub fn record(id: &str, agent: &str, status: AgentStatus, at: i64, turn_start: Option<i64>) {
    let Ok(mut log) = LOG.lock() else { return };
    ensure_loaded(&mut log);
    if apply(&mut log.turns, id, agent, status, at, turn_start) {
        let cut = at - KEEP_SECS;
        log.turns.retain(|t| t.end.unwrap_or(t.start) >= cut);
        save(&log);
    }
}

/// The rule behind `record`; returns whether the log changed.
fn apply(turns: &mut Vec<Turn>, id: &str, agent: &str, status: AgentStatus, at: i64, hint: Option<i64>) -> bool {
    let hint = hint.filter(|h| *h <= at && at - h < MAX_TURN_SECS * 2);
    let mut open = turns.iter().position(|t| t.id == id && t.end.is_none());
    // A later turn has begun while an older one was never seen to end: the older one was over
    // by then at the latest.
    if let (Some(i), Some(h)) = (open, hint) {
        if h > turns[i].start + SAME_TURN_SECS {
            turns[i].end = Some(h);
            open = None;
        }
    }
    let active = matches!(status, AgentStatus::Working | AgentStatus::Waiting);
    if active {
        if let Some(i) = open {
            let t = &mut turns[i];
            let mut changed = t.status != status;
            t.status = status;
            // The watcher knows an earlier, real start (this app started mid-turn).
            if let Some(h) = hint {
                if h < t.start - 5 && t.start - h < SAME_TURN_SECS * 40 {
                    t.start = h;
                    changed = true;
                }
            }
            return changed;
        }
        let start = hint.unwrap_or(at);
        // The same turn seen again (a restart re-reads it): carry on with it.
        if let Some(t) = turns.iter_mut().rev().find(|t| t.id == id && (t.start - start).abs() <= SAME_TURN_SECS) {
            t.end = None;
            t.status = status;
            return true;
        }
        turns.push(Turn { id: id.into(), agent: agent.into(), start, end: None, status });
        return true;
    }
    if let Some(i) = open {
        let t = &mut turns[i];
        t.end = Some(at.max(t.start));
        t.status = status;
        return true;
    }
    // Seen only at its end (it ran while this app was closed): the watcher still knows its start.
    if let Some(h) = hint {
        if !turns.iter().any(|t| t.id == id && (t.start - h).abs() <= SAME_TURN_SECS) {
            turns.push(Turn { id: id.into(), agent: agent.into(), start: h, end: Some(at.max(h)), status });
            return true;
        }
    }
    false
}

/// Adds turns known from an agent's own history (finished ones), unless already in the log.
pub fn backfill(agent: &str, turns: &[(String, i64, i64)]) {
    let Ok(mut log) = LOG.lock() else { return };
    ensure_loaded(&mut log);
    let mut changed = false;
    for (id, start, end) in turns {
        if log.turns.iter().any(|t| &t.id == id && (t.start - start).abs() <= SAME_TURN_SECS) {
            continue;
        }
        log.turns.push(Turn { id: id.clone(), agent: agent.into(), start: *start, end: Some(*end), status: AgentStatus::Done });
        changed = true;
    }
    if changed {
        log.turns.sort_by_key(|t| t.start);
        save(&log);
    }
}

/// Turns still open whose task has ended or left the list are closed at its last news.
pub fn reconcile(tasks: &[AgentTask]) {
    let Ok(mut log) = LOG.lock() else { return };
    ensure_loaded(&mut log);
    let mut changed = false;
    for t in log.turns.iter_mut().filter(|t| t.end.is_none()) {
        match tasks.iter().find(|k| k.id == t.id) {
            Some(k) if !k.status.is_terminal() => {}
            Some(k) => {
                t.end = Some(k.finished_at.unwrap_or(k.updated_at).max(t.start));
                t.status = k.status;
                changed = true;
            }
            None => {
                t.end = Some(t.start);
                t.status = AgentStatus::Idle;
                changed = true;
            }
        }
    }
    if changed {
        save(&log);
    }
}

/// Today's turns, clipped to `[day_start, now]`; an open turn runs until `now`.
pub fn between(day_start: i64, now: i64) -> Vec<Turn> {
    let Ok(mut log) = LOG.lock() else { return Vec::new() };
    ensure_loaded(&mut log);
    log.turns
        .iter()
        .filter_map(|t| {
            let end = t.end.unwrap_or(now).min(now);
            if end < day_start {
                return None;
            }
            let start = t.start.max(day_start);
            Some(Turn { end: Some(end.max(start)), start, ..t.clone() })
        })
        .collect()
}

#[cfg(test)]
pub fn reset_for_test(path: PathBuf) {
    let mut log = LOG.lock().unwrap();
    *log = Log { turns: Vec::new(), path: Some(path), loaded: true };
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentStatus::*;

    #[test]
    fn keeps_every_turn_of_a_session() {
        let mut t = Vec::new();
        // Three turns of one conversation: all three count, not just the last.
        for (s, e) in [(1000, 1600), (2000, 2300), (5000, 5900)] {
            apply(&mut t, "s", "Cindy", Working, s, Some(s));
            apply(&mut t, "s", "Cindy", Working, s + 60, Some(s)); // progress: no new turn
            apply(&mut t, "s", "Cindy", Done, e, Some(s));
        }
        assert_eq!(t.len(), 3);
        let total: i64 = t.iter().map(|x| x.end.unwrap() - x.start).sum();
        assert_eq!(total, 600 + 300 + 900);
    }

    #[test]
    fn a_restart_keeps_the_real_start() {
        let mut t = Vec::new();
        // The app starts mid-turn: the first event is progress, but the watcher knows the start.
        apply(&mut t, "s", "Codex", Working, 4000, Some(3000));
        assert_eq!(t[0].start, 3000);
        // The same turn seen again after another restart (closed meanwhile): not counted twice.
        apply(&mut t, "s", "Codex", Done, 4500, Some(3000));
        apply(&mut t, "s", "Codex", Working, 4600, Some(3000));
        assert_eq!(t.len(), 1);
        // A turn that ran while the app was closed: counted from its known start.
        apply(&mut t, "s", "Codex", Done, 9000, Some(8000));
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].end, Some(9000));
        // Seen only at the end, start unknown: nothing to count.
        assert!(!apply(&mut t, "x", "Codex", Done, 9000, None));
    }

    #[test]
    fn clips_to_the_day_and_saves() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lx04-worklog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        reset_for_test(dir.join("worklog.json"));
        record("a", "Claude Code", Working, 900, Some(900));
        record("a", "Claude Code", Done, 1500, Some(900));
        record("b", "Codex", Working, 1800, None);
        let today = between(1000, 2000);
        assert_eq!(today.len(), 2);
        assert_eq!((today[0].start, today[0].end), (1000, Some(1500)));
        assert_eq!((today[1].start, today[1].end), (1800, Some(2000)));
        assert!(dir.join("worklog.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
