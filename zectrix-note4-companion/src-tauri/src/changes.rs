//! What one turn of an agent changed in its project: files touched, lines added and removed.
//!
//! When a turn starts, the project's git state is noted (HEAD, the per-file diff against it, the
//! untracked files). When the turn finishes it is compared again: commits made during the turn
//! count (the diff is against the HEAD it started from), changes that were already there before
//! it started do not. Agents working in the same repository at the same time share the count.
//!
//! Kept beside the task list (by task id) rather than in it, so the task model stays as it is.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ChangeStats {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, Default)]
struct Baseline {
    head: String,
    numstat: HashMap<String, (u32, u32)>,
    /// Untracked files at the start: their line count and a fingerprint of their content.
    untracked: HashMap<String, (u32, u64)>,
}

#[derive(Default)]
struct Entry {
    cwd: String,
    base: Option<Baseline>,
    /// The result and the finish time it belongs to (a later turn must not show it).
    stats: Option<(ChangeStats, i64)>,
}

static STATE: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Untracked files bigger than this are counted as a file without lines.
const MAX_COUNT_BYTES: u64 = 512 * 1024;

fn git(cwd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0") // never take the index lock from under the agent
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn numstat(cwd: &str, base: &str) -> HashMap<String, (u32, u32)> {
    let mut m = HashMap::new();
    if let Some(s) = git(cwd, &["diff", "--numstat", "--no-renames", base]) {
        for line in s.lines() {
            let mut it = line.splitn(3, '\t');
            let (a, d, f) = match (it.next(), it.next(), it.next()) {
                (Some(a), Some(d), Some(f)) => (a, d, f),
                _ => continue,
            };
            // Binary files show "-": a changed file, no lines.
            m.insert(f.to_string(), (a.parse().unwrap_or(0), d.parse().unwrap_or(0)));
        }
    }
    m
}

fn untracked(cwd: &str) -> HashMap<String, (u32, u64)> {
    git(cwd, &["ls-files", "--others", "--exclude-standard"])
        .map(|s| {
            s.lines()
                .take(2000)
                .map(|f| (f.to_string(), measure(&Path::new(cwd).join(f))))
                .collect()
        })
        .unwrap_or_default()
}

fn snapshot(cwd: &str) -> Option<Baseline> {
    if cwd.is_empty() || !Path::new(cwd).is_dir() {
        return None;
    }
    let head = git(cwd, &["rev-parse", "HEAD"])?.trim().to_string();
    Some(Baseline {
        numstat: numstat(cwd, &head),
        untracked: untracked(cwd),
        head,
    })
}

/// Line count (0 for binary or big files) and a content fingerprint (size and mtime for big ones).
fn measure(path: &Path) -> (u32, u64) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let Ok(m) = std::fs::metadata(path) else { return (0, 0) };
    if !m.is_file() || m.len() > MAX_COUNT_BYTES {
        m.len().hash(&mut h);
        m.modified().ok().hash(&mut h);
        return (0, h.finish());
    }
    let Ok(b) = std::fs::read(path) else { return (0, 0) };
    b.hash(&mut h);
    let lines = if b.contains(&0u8) {
        0
    } else {
        let n = b.iter().filter(|&&c| c == b'\n').count();
        (n + usize::from(!b.is_empty() && b.last() != Some(&b'\n'))) as u32
    };
    (lines, h.finish())
}

fn compare(cwd: &str, base: &Baseline) -> ChangeStats {
    let now = numstat(cwd, &base.head);
    let mut st = ChangeStats::default();
    let mut files: HashSet<&str> = now.keys().map(String::as_str).collect();
    files.extend(base.numstat.keys().map(String::as_str));
    for f in files {
        let (a1, d1) = now.get(f).copied().unwrap_or((0, 0));
        let (a0, d0) = base.numstat.get(f).copied().unwrap_or((0, 0));
        if (a1, d1) == (a0, d0) && now.contains_key(f) == base.numstat.contains_key(f) {
            continue;
        }
        st.files += 1;
        // Lines this turn added or took back, against what was already pending.
        st.added += a1.abs_diff(a0);
        st.removed += d1.abs_diff(d0);
    }
    for (f, (lines, sum)) in untracked(cwd) {
        match base.untracked.get(&f) {
            None => {
                st.files += 1;
                st.added += lines;
            }
            // Already there, changed during the turn: the line difference (an estimate).
            Some(&(l0, s0)) if s0 != sum => {
                st.files += 1;
                if lines >= l0 {
                    st.added += lines - l0;
                } else {
                    st.removed += l0 - lines;
                }
            }
            _ => {}
        }
    }
    st
}

/// Remembers where a task works (its project folder). Cheap; called for every event with a cwd.
pub fn note_cwd(id: &str, cwd: &str) {
    if cwd.trim().is_empty() {
        return;
    }
    if let Ok(mut s) = STATE.lock() {
        s.entry(id.to_string()).or_default().cwd = cwd.trim().to_string();
    }
}

fn cwd_of(id: &str) -> Option<String> {
    STATE.lock().ok()?.get(id).map(|e| e.cwd.clone()).filter(|c| !c.is_empty())
}

/// A turn started: note the project's state. Runs git; call off the async runtime.
pub fn turn_started(id: &str) {
    let Some(cwd) = cwd_of(id) else { return };
    let base = snapshot(&cwd);
    if let Ok(mut s) = STATE.lock() {
        let e = s.entry(id.to_string()).or_default();
        e.base = base;
        e.stats = None;
    }
}

/// A turn finished at `finished_at`: work out what it changed. Runs git; call off the runtime.
/// Returns whether there is something to show.
pub fn turn_finished(id: &str, finished_at: i64) -> bool {
    let (cwd, base) = match STATE.lock() {
        Ok(s) => match s.get(id) {
            Some(e) if !e.cwd.is_empty() => (e.cwd.clone(), e.base.clone()),
            _ => return false,
        },
        Err(_) => return false,
    };
    let Some(base) = base else { return false };
    let st = compare(&cwd, &base);
    if let Ok(mut s) = STATE.lock() {
        if let Some(e) = s.get_mut(id) {
            e.stats = Some((st, finished_at));
        }
    }
    st.files > 0
}

/// What the finished turn changed, if it is the turn that finished at `finished_at`.
pub fn stats_for(id: &str, finished_at: Option<i64>) -> Option<ChangeStats> {
    let at = finished_at?;
    let s = STATE.lock().ok()?;
    match s.get(id)?.stats {
        Some((st, t)) if t == at && st.files > 0 => Some(st),
        _ => None,
    }
}

/// Drops entries of tasks no longer in the list.
pub fn retain(ids: &HashSet<&str>) {
    if let Ok(mut s) = STATE.lock() {
        s.retain(|k, _| ids.contains(k.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(dir: &Path, cmd: &str) {
        let ok = Command::new("sh").arg("-c").arg(cmd).current_dir(dir).status().unwrap().success();
        assert!(ok, "{cmd}");
    }

    #[test]
    fn counts_only_what_the_turn_changed() {
        let dir = std::env::temp_dir().join(format!("lx04-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        sh(&dir, "git init -q && git config user.email t@t && git config user.name t \
                  && printf 'a\\nb\\nc\\n' > keep.txt && printf 'x\\n' > other.txt \
                  && git add . && git commit -qm init");
        // Pending before the turn: must not count.
        sh(&dir, "printf 'x\\ny\\n' > other.txt && printf 'old\\n' > scratch.txt");
        let cwd = dir.to_str().unwrap();
        note_cwd("t1", cwd);
        turn_started("t1");
        // The turn: edits a file, commits it, adds a new file.
        sh(&dir, "printf 'a\\nB\\nc\\nd\\n' > keep.txt && git commit -qam turn && printf '1\\n2\\n3\\n' > new.txt");
        assert!(turn_finished("t1", 100));
        let st = stats_for("t1", Some(100)).unwrap();
        assert_eq!(st, ChangeStats { files: 2, added: 2 + 3, removed: 1 });
        assert_eq!(stats_for("t1", Some(101)), None);
        // A file already untracked before the turn, grown during it, counts as changed.
        turn_started("t1");
        sh(&dir, "printf 'old\\nmore\\n' > scratch.txt");
        assert!(turn_finished("t1", 200));
        assert_eq!(stats_for("t1", Some(200)), Some(ChangeStats { files: 1, added: 1, removed: 0 }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
