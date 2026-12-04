use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use crate::models::{ProviderQuota, QuotaWindow, Settings};

/// Extensible plugin trait for AI Quota providers.
pub trait QuotaProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn probe(&self) -> ProviderQuota;
}

pub struct QuotaRegistry {
    providers: Vec<Box<dyn QuotaProvider>>,
}

impl QuotaRegistry {
    pub fn default_for_home(home: PathBuf, claude_cache: PathBuf) -> Self {
        Self {
            providers: vec![
                Box::new(CodexQuotaProvider {
                    codex_home: home.join(".codex"),
                }),
                Box::new(AntigravityQuotaProvider {
                    gemini_home: home.join(".gemini"),
                    find_agy: find_agy_binary,
                }),
                Box::new(CindyQuotaProvider { home: home.clone() }),
                Box::new(ClaudeCodeQuotaProvider {
                    claude_home: home.join(".claude"),
                    cache_path: claude_cache,
                }),
                Box::new(WorkBuddyQuotaProvider { root: home.join(".workbuddy") }),
            ],
        }
    }

    pub fn probe_all(&self) -> Vec<ProviderQuota> {
        self.providers.iter().map(|p| p.probe()).collect()
    }
}

/// A cached usage snapshot whose reset time has already passed is stale: the provider has
/// refilled that window since the snapshot was taken. Show it as full instead of the old value.
pub fn normalize_window(win: Option<QuotaWindow>, now: i64) -> Option<QuotaWindow> {
    win.map(|mut w| {
        if w.resets_at.is_some_and(|r| r <= now) {
            w.remaining_percent = 100.0;
            w.resets_at = None;
        }
        w
    })
}

/// Filter to only active & user-visible providers for rendering on the E-Ink screen.
pub fn filter_active_quotas(all: &[ProviderQuota], settings: &Settings) -> Vec<ProviderQuota> {
    all.iter()
        .filter(|q| q.active && settings.is_provider_enabled(&q.id))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// 1. Codex Provider
// ---------------------------------------------------------------------------

pub struct CodexQuotaProvider {
    pub codex_home: PathBuf,
}

impl QuotaProvider for CodexQuotaProvider {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn probe(&self) -> ProviderQuota {
        let now = Utc::now().timestamp();
        let auth_path = self.codex_home.join("auth.json");
        let sessions_dir = self.codex_home.join("sessions");
        let installed = self.codex_home.is_dir() || command_exists("codex");

        if !installed {
            return inactive_quota("codex", "Codex", "CDX", false, false, "未检测到 Codex");
        }

        let logged_in = auth_path.is_file()
            && fs::metadata(&auth_path).map(|m| m.len() > 20).unwrap_or(false);

        if !logged_in {
            return inactive_quota(
                "codex",
                "Codex",
                "CDX",
                true,
                false,
                "未登录 Codex 账号",
            );
        }

        // Read the most recent rate_limits event from ~/.codex/sessions/**/*.jsonl
        if let Some(parsed) = scan_latest_codex_rate_limits(&sessions_dir) {
            return ProviderQuota {
                id: "codex".into(),
                name: "Codex".into(),
                short_name: "CDX".into(),
                active: true,
                installed: true,
                logged_in: true,
                plan: parsed.plan_type,
                primary: normalize_window(parsed.primary, now),
                secondary: normalize_window(parsed.secondary, now),
                extra_note: parsed.credits_note,
                updated_at: now,
                status_reason: "来自本机 Codex 会话遥测".into(),
            };
        }

        inactive_quota(
            "codex",
            "Codex",
            "CDX",
            true,
            true,
            "暂无近期额度快照（开始一次 Codex 对话后自动显示）",
        )
    }
}

struct ParsedCodexLimits {
    plan_type: Option<String>,
    primary: Option<QuotaWindow>,
    secondary: Option<QuotaWindow>,
    credits_note: Option<String>,
}

fn scan_latest_codex_rate_limits(sessions_dir: &Path) -> Option<ParsedCodexLimits> {
    if !sessions_dir.is_dir() {
        return None;
    }
    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    collect_jsonl_files(sessions_dir, 0, &mut files);
    files.sort_by_key(|(_, mtime)| std::cmp::Reverse(*mtime));

    for (path, _) in files.into_iter().take(12) {
        if let Some(found) = extract_rate_limits_from_file(&path) {
            return Some(found);
        }
    }
    None
}

fn collect_jsonl_files(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        let Ok(ft) = ent.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let path = ent.path();
        if ft.is_dir() {
            collect_jsonl_files(&path, depth + 1, out);
        } else if ft.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
            let mtime = ent
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push((path, mtime));
        }
    }
}

fn extract_rate_limits_from_file(path: &Path) -> Option<ParsedCodexLimits> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    // Read tail up to 2 MiB to stay ultra-fast even on huge rollouts
    let start = size.saturating_sub(2 * 1024 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = String::new();
    file.take(2 * 1024 * 1024).read_to_string(&mut buf).ok()?;

    let mut best: Option<ParsedCodexLimits> = None;
    for line in buf.lines().rev() {
        if !line.contains("\"rate_limits\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let rl = &v["payload"]["rate_limits"];
        if !rl.is_object() {
            continue;
        }

        let primary = parse_codex_window(&rl["primary"], "5小时");
        let secondary = parse_codex_window(&rl["secondary"], "7天周额");
        if primary.is_none() && secondary.is_none() {
            continue;
        }

        let plan_type = rl["plan_type"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_uppercase());
        let credits_note = rl["credits"]["balance"]
            .as_str()
            .filter(|b| *b != "0" && !b.is_empty())
            .map(|b| format!("Credits ${b}"));

        best = Some(ParsedCodexLimits {
            plan_type,
            primary,
            secondary,
            credits_note,
        });
        break;
    }
    best
}

fn parse_codex_window(v: &Value, default_label: &str) -> Option<QuotaWindow> {
    if !v.is_object() {
        return None;
    }
    let used = v["used_percent"].as_f64()? as f32;
    let remaining = (100.0 - used).clamp(0.0, 100.0);
    let resets_at = v["resets_at"].as_i64();
    let label = match v["window_minutes"].as_i64() {
        Some(300) => "5h".into(),
        Some(10080) => "7d".into(),
        Some(m) if m >= 1440 => format!("{}d", m / 1440),
        Some(m) if m >= 60 => format!("{}h", m / 60),
        _ => default_label.into(),
    };
    Some(QuotaWindow {
        label,
        remaining_percent: remaining,
        resets_at,
    })
}

// ---------------------------------------------------------------------------
// 2. Antigravity Provider
// ---------------------------------------------------------------------------

pub struct AntigravityQuotaProvider {
    pub gemini_home: PathBuf,
    /// Locates the `agy` CLI on each probe (so a CLI installed after launch is picked up).
    /// Injectable so tests never reach the real signed-in account.
    pub find_agy: fn() -> Option<PathBuf>,
}

impl QuotaProvider for AntigravityQuotaProvider {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn probe(&self) -> ProviderQuota {
        let now = Utc::now().timestamp();
        let agy_dir = self.gemini_home.join("antigravity");
        let agy_bin = (self.find_agy)();
        let installed = agy_dir.is_dir() || agy_bin.is_some();

        if !installed {
            return inactive_quota(
                "antigravity",
                "Antigravity",
                "AGY",
                false,
                false,
                "未检测到 Antigravity",
            );
        }

        // Check if optional local quota cache file exists (e.g. written by user/hook or agy CLI)
        let cache_candidates = [
            Settings::storage_dir().join("antigravity_quota_cache.json"),
            agy_dir.join("cache").join("quota.json"),
        ];
        for cache_path in cache_candidates {
            if let Some(q) = read_cached_quota_json(&cache_path, "antigravity", "Antigravity", "AGY", now) {
                return q;
            }
        }

        // Attempt official headless `agy -p /usage --output-format json` if `agy` CLI is installed
        if let Some(bin) = &agy_bin {
            if let Some(q) = probe_agy_cli_usage(bin, now) {
                return q;
            }
        }

        // Graceful degradation per spec: if current version cannot read quota headlessly,
        // mark inactive (hidden from quota bars) without erroring or crashing; Agent status still works!
        let logged_in = agy_dir.join("installation_id").is_file()
            || agy_dir.join("antigravity_state.pbtxt").is_file();

        let reason = if agy_bin.is_none() {
            "已检测到桌面端；安装官方 agy CLI 并登录后即可自动读取 Gemini 额度"
        } else {
            "已检测到 agy CLI，暂未获取到有效额度（请先运行 agy 登录账号）"
        };

        inactive_quota(
            "antigravity",
            "Antigravity",
            "AGY",
            true,
            logged_in,
            reason,
        )
    }
}

pub fn find_agy_binary() -> Option<PathBuf> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let candidates = [
        home.join(".local/bin/agy"),
        home.join(".gemini/antigravity/bin/agy"),
        home.join(".antigravity/bin/agy"),
        PathBuf::from("/opt/homebrew/bin/agy"),
        PathBuf::from("/usr/local/bin/agy"),
        PathBuf::from("/usr/bin/agy"),
    ];
    for p in candidates {
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            let p = Path::new(dir).join("agy");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// `agy` is an interactive CLI: when it is logged out or offline it may wait for input or the
/// network indefinitely. A hung probe used to block `refresh_quotas()` forever, freezing the
/// confirm key, the refresh button and the periodic poll. Run it with stdin closed and a hard
/// timeout, and cache the result so the CLI is not spawned on every 90 s poll.
fn probe_agy_cli_usage(agy_bin: &Path, now: i64) -> Option<ProviderQuota> {
    use std::sync::Mutex;
    const MIN_INTERVAL_SECS: i64 = 10 * 60;
    static LAST: Mutex<Option<(i64, Option<ProviderQuota>)>> = Mutex::new(None);

    if let Ok(guard) = LAST.lock() {
        if let Some((at, cached)) = guard.as_ref() {
            // A failed probe (offline, not signed in yet) is retried after a minute instead of
            // hiding the quota for the full 10 minutes.
            let ttl = if cached.is_some() { MIN_INTERVAL_SECS } else { 60 };
            if now - at < ttl {
                return cached.clone();
            }
        }
    }

    let result = run_with_timeout(
        Command::new(agy_bin).args(["-p", "/usage", "--output-format", "json"]),
        std::time::Duration::from_secs(12),
    )
    .and_then(|stdout| serde_json::from_slice::<Value>(&stdout).ok())
    .and_then(|v| parse_agy_usage_json(&v, now));

    if let Ok(mut guard) = LAST.lock() {
        *guard = Some((now, result.clone()));
    }
    result
}

/// Runs a command with stdin closed and kills it if it does not finish within `timeout`.
/// Returns stdout only on a successful exit.
pub(crate) fn run_with_timeout(cmd: &mut Command, timeout: std::time::Duration) -> Option<Vec<u8>> {
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let out = reader.join().ok()?;
    status.filter(|s| s.success()).map(|_| out)
}

fn parse_agy_usage_json(v: &Value, now: i64) -> Option<ProviderQuota> {
    // 1. Official `agy -p /usage --output-format json` groups schema:
    //    `command.data.groups` or top-level `groups`
    let groups = v["command"]["data"]["groups"]
        .as_array()
        .or_else(|| v["data"]["groups"].as_array())
        .or_else(|| v["groups"].as_array());

    if let Some(groups) = groups {
        let mut gemini_win: Option<QuotaWindow> = None;
        let mut other_win: Option<QuotaWindow> = None;

        for g in groups {
            let raw_name = g["name"]
                .as_str()
                .or_else(|| g["label"].as_str())
                .or_else(|| g["id"].as_str())
                .unwrap_or("");
            let Some((rem, resets_at)) = agy_group_remaining(g, now) else { continue };

            let lower = raw_name.to_ascii_lowercase();
            if lower.contains("gemini") && gemini_win.is_none() {
                gemini_win = Some(QuotaWindow {
                    label: "Gemini".into(),
                    remaining_percent: rem,
                    resets_at,
                });
            } else if other_win.is_none() {
                let short = if lower.contains("claude") || lower.contains("gpt") {
                    "Claude/GPT".into()
                } else if raw_name.is_empty() {
                    "Other".into()
                } else {
                    raw_name.chars().take(10).collect()
                };
                other_win = Some(QuotaWindow {
                    label: short,
                    remaining_percent: rem,
                    resets_at,
                });
            }
        }

        if gemini_win.is_some() || other_win.is_some() {
            let primary = gemini_win.or_else(|| other_win.take());
            return Some(ProviderQuota {
                id: "antigravity".into(),
                name: "Antigravity".into(),
                short_name: "AGY".into(),
                active: true,
                installed: true,
                logged_in: true,
                plan: v["command"]["data"]["plan"]
                    .as_str()
                    .or_else(|| v["plan"].as_str())
                    .map(|s| s.to_uppercase()),
                primary,
                secondary: other_win,
                extra_note: v["command"]["data"]["credits"]
                    .as_str()
                    .or_else(|| v["credits"].as_str())
                    .map(str::to_owned),
                updated_at: now,
                status_reason: "来自官方 agy CLI (/usage)".into(),
            });
        }
    }

    // 2. Fallback flat JSON schema
    let primary_rem = v["gemini_remaining_percent"]
        .as_f64()
        .or_else(|| v["primary"]["remaining_percent"].as_f64())? as f32;
    let secondary_rem = v["claude_gpt_remaining_percent"]
        .as_f64()
        .or_else(|| v["secondary"]["remaining_percent"].as_f64())
        .map(|f| f as f32);

    Some(ProviderQuota {
        id: "antigravity".into(),
        name: "Antigravity".into(),
        short_name: "AGY".into(),
        active: true,
        installed: true,
        logged_in: true,
        plan: v["plan"].as_str().map(|s| s.to_uppercase()),
        primary: Some(QuotaWindow {
            label: "Gemini".into(),
            remaining_percent: primary_rem.clamp(0.0, 100.0),
            resets_at: v["resets_at"].as_i64(),
        }),
        secondary: secondary_rem.map(|rem| QuotaWindow {
            label: "Claude/GPT".into(),
            remaining_percent: rem.clamp(0.0, 100.0),
            resets_at: v["secondary_resets_at"].as_i64(),
        }),
        extra_note: v["credits"].as_str().map(str::to_owned),
        updated_at: now,
        status_reason: "来自 agy CLI 查询".into(),
    })
}

/// Real `agy /usage` output nests the numbers one level down:
/// `groups[].buckets[] = { window, remaining_fraction, reset_time, disabled? }`.
/// A group can carry several windows (e.g. 5h + weekly); the tightest one is what the user
/// actually runs into, so report the bucket with the lowest remaining share. Older/flat shapes
/// that put the fields directly on the group are still accepted.
fn agy_group_remaining(g: &Value, now: i64) -> Option<(f32, Option<i64>)> {
    if let Some(buckets) = g["buckets"].as_array() {
        let best = buckets
            .iter()
            .filter(|b| !b["disabled"].as_bool().unwrap_or(false))
            .filter_map(|b| extract_agy_remaining_pct(b).map(|r| (r, extract_agy_reset_ts(b, now))))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if best.is_some() {
            return best;
        }
    }
    extract_agy_remaining_pct(g).map(|r| (r, extract_agy_reset_ts(g, now)))
}

fn extract_agy_remaining_pct(g: &Value) -> Option<f32> {
    if let Some(frac) = g["remaining_fraction"]
        .as_f64()
        .or_else(|| g["remainingFraction"].as_f64())
    {
        return Some(((frac as f32) * 100.0).clamp(0.0, 100.0));
    }
    if let Some(rem) = g["remaining_percent"]
        .as_f64()
        .or_else(|| g["remainingPercent"].as_f64())
    {
        return Some((rem as f32).clamp(0.0, 100.0));
    }
    if let Some(used) = g["used_percent"]
        .as_f64()
        .or_else(|| g["usedPercent"].as_f64())
    {
        return Some((100.0 - used as f32).clamp(0.0, 100.0));
    }
    None
}

fn extract_agy_reset_ts(g: &Value, now: i64) -> Option<i64> {
    if let Some(ts) = g["resets_at"].as_i64().or_else(|| g["resetAt"].as_i64()) {
        return Some(ts);
    }
    if let Some(secs) = g["reset_in_seconds"]
        .as_i64()
        .or_else(|| g["resetInSeconds"].as_i64())
    {
        return Some(now + secs);
    }
    if let Some(rfc) = g["reset_time"]
        .as_str()
        .or_else(|| g["resetTime"].as_str())
    {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(rfc) {
            return Some(dt.timestamp());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 3. Claude Code Provider
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClaudeStatusLineCache {
    pub updated_at: i64,
    pub five_hour_remaining_percent: Option<f32>,
    pub five_hour_resets_at: Option<i64>,
    pub seven_day_remaining_percent: Option<f32>,
    pub seven_day_resets_at: Option<i64>,
    pub model: Option<String>,
}

pub struct ClaudeCodeQuotaProvider {
    pub claude_home: PathBuf,
    pub cache_path: PathBuf,
}

impl QuotaProvider for ClaudeCodeQuotaProvider {
    fn id(&self) -> &'static str {
        "claude_code"
    }

    fn probe(&self) -> ProviderQuota {
        let now = Utc::now().timestamp();
        let settings_path = self.claude_home.join("settings.json");
        let installed = self.claude_home.is_dir() || command_exists("claude");

        if !installed {
            return inactive_quota(
                "claude_code",
                "Claude Code",
                "CLD",
                false,
                false,
                "未检测到 Claude Code",
            );
        }

        let logged_in = settings_path.is_file() || self.claude_home.join("config.json").is_file();

        // Read cache written by our non-destructive Claude Code statusLine tap script
        if let Ok(raw) = fs::read_to_string(&self.cache_path) {
            if let Ok(cache) = serde_json::from_str::<ClaudeStatusLineCache>(&raw) {
                // Expire very stale cache (> 7 days old)
                let fresh = now.saturating_sub(cache.updated_at) < 7 * 86400;
                if fresh
                    && (cache.five_hour_remaining_percent.is_some()
                        || cache.seven_day_remaining_percent.is_some())
                {
                    return ProviderQuota {
                        id: "claude_code".into(),
                        name: "Claude Code".into(),
                        short_name: "CLD".into(),
                        active: true,
                        installed: true,
                        logged_in: true,
                        plan: cache.model.as_deref().and_then(claude_model_tag),
                        primary: normalize_window(
                            cache.five_hour_remaining_percent.map(|rem| QuotaWindow {
                                label: "5h".into(),
                                remaining_percent: rem.clamp(0.0, 100.0),
                                resets_at: cache.five_hour_resets_at,
                            }),
                            now,
                        ),
                        secondary: normalize_window(
                            cache.seven_day_remaining_percent.map(|rem| QuotaWindow {
                                label: "7d".into(),
                                remaining_percent: rem.clamp(0.0, 100.0),
                                resets_at: cache.seven_day_resets_at,
                            }),
                            now,
                        ),
                        extra_note: None,
                        updated_at: cache.updated_at,
                        status_reason: "来自 Claude statusLine 旁路采集".into(),
                    };
                }
            }
        }

        inactive_quota(
            "claude_code",
            "Claude Code",
            "CLD",
            true,
            logged_in,
            "等待 Claude Code statusLine 上报额度数据（未上报前自动隐藏）",
        )
    }
}

/// The statusLine only reports the model, not the subscription plan. A plan pill reading
/// "Claude" (truncated "Claude Opus …") is noise, so reduce it to the model family.
fn claude_model_tag(model: &str) -> Option<String> {
    let lower = model.to_ascii_lowercase();
    ["opus", "sonnet", "haiku", "fable"]
        .iter()
        .find(|f| lower.contains(*f))
        .map(|f| f.to_uppercase())
}

fn read_cached_quota_json(
    path: &Path,
    id: &str,
    name: &str,
    short: &str,
    now: i64,
) -> Option<ProviderQuota> {
    let raw = fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let rem = v["primary"]["remaining_percent"].as_f64()? as f32;
    let sec = v["secondary"]["remaining_percent"]
        .as_f64()
        .map(|f| QuotaWindow {
            label: v["secondary"]["label"]
                .as_str()
                .unwrap_or("7d")
                .to_string(),
            remaining_percent: (f as f32).clamp(0.0, 100.0),
            resets_at: v["secondary"]["resets_at"].as_i64(),
        });
    Some(ProviderQuota {
        id: id.into(),
        name: name.into(),
        short_name: short.into(),
        active: true,
        installed: true,
        logged_in: true,
        plan: v["plan"].as_str().map(str::to_owned),
        primary: normalize_window(
            Some(QuotaWindow {
                label: v["primary"]["label"].as_str().unwrap_or("5h").to_string(),
                remaining_percent: rem.clamp(0.0, 100.0),
                resets_at: v["primary"]["resets_at"].as_i64(),
            }),
            now,
        ),
        secondary: normalize_window(sec, now),
        extra_note: v["extra_note"].as_str().map(str::to_owned),
        updated_at: v["updated_at"].as_i64().unwrap_or(now),
        status_reason: "来自本地额度缓存".into(),
    })
}

// ---------------------------------------------------------------------------
// 4. Cindy Provider (read-only local SQLite account_usage_snapshots)
// ---------------------------------------------------------------------------

pub struct CindyQuotaProvider {
    pub home: PathBuf,
}

impl QuotaProvider for CindyQuotaProvider {
    fn id(&self) -> &'static str {
        "cindy"
    }

    fn probe(&self) -> ProviderQuota {
        let now = Utc::now().timestamp();
        let installed = crate::cindy_watcher::is_cindy_installed(&self.home);
        if !installed {
            return inactive_quota("cindy", "Cindy", "CND", false, false, "未检测到 Cindy");
        }

        let dbs = crate::cindy_watcher::find_cindy_dbs(&self.home);
        if dbs.is_empty() {
            return inactive_quota(
                "cindy",
                "Cindy",
                "CND",
                true,
                false,
                "未找到 Cindy 本地数据库",
            );
        }

        let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();

        // Scan freshest Cindy DBs first (supports both open-source Cindy / CindyCN / CindyDev
        // and customized CindyGlobal builds side-by-side).
        for db_path in dbs.into_iter().take(4) {
            let caps = crate::cindy_watcher::probe_schema_caps(&db_path);
            if !caps.has_usage_snapshots {
                continue;
            }
            let sql = "SELECT agent_kind, snapshot, updated_at FROM account_usage_snapshots ORDER BY updated_at DESC LIMIT 8;";
            let Some(rows) = crate::cindy_watcher::query_sqlite_json(&db_path, sql) else {
                continue;
            };

            let spend_note = if caps.has_daily_spend {
                let spend_sql = if caps.daily_spend_has_cost_amount && caps.daily_spend_has_cost_currency {
                    format!(
                        "SELECT cost_amount, cost_usd, cost_currency FROM daily_spend WHERE day = '{today_str}' ORDER BY updated_at DESC LIMIT 1;"
                    )
                } else {
                    format!(
                        "SELECT cost_usd FROM daily_spend WHERE day = '{today_str}' ORDER BY updated_at DESC LIMIT 1;"
                    )
                };
                crate::cindy_watcher::query_sqlite_json(&db_path, &spend_sql)
                    .and_then(|r| r.into_iter().next())
                    .and_then(|row| {
                        let amt = row["cost_amount"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .or_else(|| row["cost_usd"].as_f64().filter(|v| *v > 0.0))?;
                        let cur = row["cost_currency"].as_str().unwrap_or("USD");
                        let sym = if cur == "CNY" { "¥" } else { "$" };
                        Some(format!("今日 {sym}{amt:.2}"))
                    })
            } else {
                None
            };

            for row in rows {
                let Some(snap_str) = row["snapshot"].as_str() else {
                    continue;
                };
                let Ok(snap_json) = serde_json::from_str::<Value>(snap_str) else {
                    continue;
                };
                if let Some(mut q) = parse_cindy_usage_snapshot(&snap_json, now) {
                    if q.extra_note.is_none() {
                        q.extra_note = spend_note;
                    }
                    return q;
                }
            }
        }

        inactive_quota(
            "cindy",
            "Cindy",
            "CND",
            true,
            true,
            "等待 Cindy 同步账号额度快照",
        )
    }
}

pub fn parse_cindy_usage_snapshot(v: &Value, now: i64) -> Option<ProviderQuota> {
    let parse_win = |obj: &Value, label: &str| -> Option<QuotaWindow> {
        let util = obj["utilization"].as_f64()? as f32;
        let rem = (100.0 - util).clamp(0.0, 100.0);
        let raw_reset = obj["resetsAt"].as_i64().or_else(|| obj["resets_at"].as_i64());
        let resets_at = raw_reset.map(|ts| if ts > 10_000_000_000 { ts / 1000 } else { ts });
        Some(QuotaWindow {
            label: label.into(),
            remaining_percent: rem,
            resets_at,
        })
    };

    let primary = parse_win(&v["fiveHour"], "5h")
        .or_else(|| parse_win(&v["five_hour"], "5h"))
        .or_else(|| parse_win(&v["legacySnapshot"]["fiveHour"], "5h"));
    let secondary = parse_win(&v["sevenDay"], "7d")
        .or_else(|| parse_win(&v["seven_day"], "7d"))
        .or_else(|| parse_win(&v["legacySnapshot"]["sevenDay"], "7d"));

    if primary.is_none() && secondary.is_none() {
        return None;
    }

    let plan = v["planDisplayName"]
        .as_str()
        .or_else(|| v["planTier"].as_str())
        .or_else(|| v["subscriptionType"].as_str())
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());

    let updated_raw = v["updatedAt"].as_i64().unwrap_or(now);
    let updated_at = if updated_raw > 10_000_000_000 {
        updated_raw / 1000
    } else {
        updated_raw
    };

    Some(ProviderQuota {
        id: "cindy".into(),
        name: "Cindy".into(),
        short_name: "CND".into(),
        active: true,
        installed: true,
        logged_in: true,
        plan,
        primary: normalize_window(primary.or_else(|| secondary.clone()), now),
        secondary: normalize_window(secondary, now),
        extra_note: None,
        updated_at,
        status_reason: "来自本机 Cindy 实时额度快照".into(),
    })
}

// ---------------------------------------------------------------------------
// WorkBuddy Provider
// ---------------------------------------------------------------------------

/// The plan's monthly credits the user entered (0 = unknown). Set from settings.
pub static WORKBUDDY_MONTHLY_CREDITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// WorkBuddy keeps what each request cost locally, but not the account's balance (that is only
/// on Tencent's servers, behind the app's encrypted sign-in). So: usage is always shown; the
/// remaining ring only once the user enters the plan's monthly credits.
pub struct WorkBuddyQuotaProvider {
    pub root: PathBuf,
}

fn fmt_credits(c: f64) -> String {
    if c >= 100.0 {
        format!("{c:.0}")
    } else {
        let s = format!("{c:.1}");
        s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
    }
}

impl QuotaProvider for WorkBuddyQuotaProvider {
    fn id(&self) -> &'static str {
        "workbuddy"
    }

    fn probe(&self) -> ProviderQuota {
        let now = Utc::now().timestamp();
        if !self.root.join("workbuddy.db").is_file() {
            return inactive_quota("workbuddy", "WorkBuddy", "WB", false, false, "未检测到 WorkBuddy");
        }
        let Some(u) = crate::workbuddy_watcher::credit_usage(&self.root) else {
            return inactive_quota("workbuddy", "WorkBuddy", "WB", true, true, "读不到 WorkBuddy 本机用量");
        };
        let limit = WORKBUDDY_MONTHLY_CREDITS.load(std::sync::atomic::Ordering::Relaxed) as f64;
        let usage = format!(
            "今日 {} · 近 7 天 {} · 本月 {} 积分",
            fmt_credits(u.today),
            fmt_credits(u.week),
            fmt_credits(u.month)
        );
        if limit <= 0.0 {
            // No allowance known: nothing honest to draw as a ring.
            let mut q = inactive_quota(
                "workbuddy",
                "WorkBuddy",
                "WB",
                true,
                true,
                &format!("{usage}（填上套餐每月积分后在音箱上显示剩余）"),
            );
            q.plan = Some(format!("本月 {} 积分", fmt_credits(u.month)));
            q.extra_note = Some(usage);
            return q;
        }
        let left = ((limit - u.month) / limit * 100.0).clamp(0.0, 100.0) as f32;
        ProviderQuota {
            id: "workbuddy".into(),
            name: "WorkBuddy".into(),
            short_name: "WB".into(),
            active: true,
            installed: true,
            logged_in: true,
            plan: Some(format!("本月 {}/{} 积分", fmt_credits(u.month), fmt_credits(limit))),
            primary: Some(QuotaWindow {
                label: "本月积分".into(),
                remaining_percent: left,
                resets_at: Some(crate::workbuddy_watcher::next_month_start()),
            }),
            secondary: None,
            extra_note: Some(usage.clone()),
            updated_at: now,
            status_reason: format!("{usage} · 按自然月和你填的每月积分估算"),
        }
    }
}

fn inactive_quota(
    id: &str,
    name: &str,
    short: &str,
    installed: bool,
    logged_in: bool,
    reason: &str,
) -> ProviderQuota {
    ProviderQuota {
        id: id.into(),
        name: name.into(),
        short_name: short.into(),
        active: false,
        installed,
        logged_in,
        plan: None,
        primary: None,
        secondary: None,
        extra_note: None,
        updated_at: Utc::now().timestamp(),
        status_reason: reason.into(),
    }
}

fn command_exists(bin: &str) -> bool {
    let common_paths = [
        format!("/opt/homebrew/bin/{bin}"),
        format!("/usr/local/bin/{bin}"),
        format!("/usr/bin/{bin}"),
    ];
    if common_paths.iter().any(|p| Path::new(p).is_file()) {
        return true;
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            if Path::new(dir).join(bin).is_file() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_accounts_return_inactive_and_are_hidden() {
        let dir = tempdir().unwrap();
        let home = dir.path().to_path_buf();
        let claude_cache = dir.path().join("claude_cache.json");

        let codex = CodexQuotaProvider {
            codex_home: home.join(".codex_missing"),
        };
        let agy = AntigravityQuotaProvider {
            gemini_home: home.join(".gemini_missing"),
            find_agy: || None,
        };
        let claude = ClaudeCodeQuotaProvider {
            claude_home: home.join(".claude_missing"),
            cache_path: claude_cache,
        };

        let all = vec![codex.probe(), agy.probe(), claude.probe()];
        assert!(all.iter().all(|q| !q.active));

        let settings = Settings::default();
        let visible = filter_active_quotas(&all, &settings);
        assert!(visible.is_empty());
    }

    #[test]
    fn codex_reads_real_session_rate_limits_accurately() {
        let dir = tempdir().unwrap();
        let codex_home = dir.path().join(".codex");
        let sess = codex_home.join("sessions/2026/11/28");
        fs::create_dir_all(&sess).unwrap();
        fs::write(codex_home.join("auth.json"), "{\"access_token\":\"test-token-value\"}").unwrap();
        fs::write(
            sess.join("rollout.jsonl"),
            concat!(
                "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",",
                "\"rate_limits\":{\"plan_type\":\"plus\",",
                "\"primary\":{\"used_percent\":22.5,\"window_minutes\":300,\"resets_at\":1800000000},",
                "\"secondary\":{\"used_percent\":40.0,\"window_minutes\":10080,\"resets_at\":1800500000}}}}\n"
            ),
        )
        .unwrap();

        let provider = CodexQuotaProvider { codex_home };
        let q = provider.probe();
        assert!(q.active);
        assert_eq!(q.plan.as_deref(), Some("PLUS"));
        assert_eq!(q.primary.as_ref().unwrap().remaining_rounded(), 78);
        assert_eq!(q.secondary.as_ref().unwrap().remaining_rounded(), 60);
    }

    #[test]
    fn claude_code_reads_statusline_cache_and_hides_when_disabled() {
        let dir = tempdir().unwrap();
        let claude_home = dir.path().join(".claude");
        fs::create_dir_all(&claude_home).unwrap();
        fs::write(claude_home.join("settings.json"), "{}").unwrap();
        let cache_path = dir.path().join("claude_quota_cache.json");
        let cache = ClaudeStatusLineCache {
            updated_at: Utc::now().timestamp(),
            five_hour_remaining_percent: Some(64.0),
            five_hour_resets_at: Some(Utc::now().timestamp() + 7200),
            seven_day_remaining_percent: Some(81.0),
            seven_day_resets_at: Some(Utc::now().timestamp() + 86400 * 3),
            model: Some("Claude Sonnet".into()),
        };
        fs::write(&cache_path, serde_json::to_string(&cache).unwrap()).unwrap();

        let provider = ClaudeCodeQuotaProvider {
            claude_home,
            cache_path,
        };
        let q = provider.probe();
        assert!(q.active);
        assert_eq!(q.primary.as_ref().unwrap().remaining_rounded(), 64);

        let mut settings = Settings::default();
        settings.provider_visibility.claude_code = false;
        assert!(filter_active_quotas(&[q], &settings).is_empty());
    }

    #[test]
    fn expired_snapshot_windows_show_as_refilled() {
        let now = 1_800_000_000;
        let stale = normalize_window(
            Some(QuotaWindow {
                label: "5h".into(),
                remaining_percent: 3.0,
                resets_at: Some(now - 60),
            }),
            now,
        )
        .unwrap();
        assert_eq!(stale.remaining_rounded(), 100);
        assert!(stale.resets_at.is_none());

        let live = normalize_window(
            Some(QuotaWindow {
                label: "5h".into(),
                remaining_percent: 3.0,
                resets_at: Some(now + 60),
            }),
            now,
        )
        .unwrap();
        assert_eq!(live.remaining_rounded(), 3);
        assert_eq!(claude_model_tag("Claude Opus 5.5").as_deref(), Some("OPUS"));
    }

    #[test]
    fn hung_cli_is_killed_by_timeout() {
        let started = std::time::Instant::now();
        let out = run_with_timeout(
            Command::new("/bin/sleep").arg("30"),
            std::time::Duration::from_millis(300),
        );
        assert!(out.is_none());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn antigravity_parses_official_cli_usage_groups_json() {
        let now = 1_795_880_000;
        let payload: Value = serde_json::json!({
            "command": {
                "data": {
                    "plan": "pro",
                    "groups": [
                        {
                            "name": "Gemini",
                            "remaining_fraction": 0.74,
                            "reset_in_seconds": 7200
                        },
                        {
                            "name": "Claude / GPT",
                            "remaining_fraction": 0.51,
                            "reset_in_seconds": 10800
                        }
                    ]
                }
            }
        });
        let q = parse_agy_usage_json(&payload, now).unwrap();
        assert!(q.active);
        assert_eq!(q.plan.as_deref(), Some("PRO"));
        assert_eq!(q.primary.as_ref().unwrap().label, "Gemini");
        assert_eq!(q.primary.as_ref().unwrap().remaining_rounded(), 74);
        assert_eq!(q.secondary.as_ref().unwrap().label, "Claude/GPT");
        assert_eq!(q.secondary.as_ref().unwrap().remaining_rounded(), 51);
    }

    #[test]
    fn antigravity_parses_real_agy_usage_buckets() {
        // Verbatim shape of `agy -p /usage --output-format json` (2026-12).
        let now = 1_795_880_000;
        let payload: Value = serde_json::json!({
            "status": "SUCCESS", "num_turns": 0,
            "command": { "name": "usage", "data": { "groups": [
                { "name": "Gemini Models", "buckets": [
                    { "id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.8, "reset_time": "2026-12-10T14:10:42Z" },
                    { "id": "gemini-5h", "window": "5h", "remaining_fraction": 0.35, "reset_time": "2026-12-03T10:00:00Z" }
                ]},
                { "name": "Claude and GPT Models", "buckets": [
                    { "id": "x", "window": "weekly", "remaining_fraction": 1, "reset_time": "2026-12-10T14:10:42Z" }
                ]}
            ]}}
        });
        let q = parse_agy_usage_json(&payload, now).unwrap();
        assert!(q.active);
        let p = q.primary.as_ref().unwrap();
        assert_eq!(p.label, "Gemini");
        assert_eq!(p.remaining_rounded(), 35);
        assert!(p.resets_at.is_some());
        let s = q.secondary.as_ref().unwrap();
        assert_eq!(s.label, "Claude/GPT");
        assert_eq!(s.remaining_rounded(), 100);
    }

    #[test]
    fn cindy_parses_account_usage_snapshot_accurately() {
        let now = 1_795_888_900;
        let payload: Value = serde_json::json!({
            "fiveHour": { "utilization": 49, "resetsAt": 1795899000, "severity": "normal" },
            "sevenDay": { "utilization": 32, "resetsAt": 1796040000, "severity": "normal" },
            "planDisplayName": "Pro",
            "updatedAt": 1795888855071i64
        });
        let q = parse_cindy_usage_snapshot(&payload, now).unwrap();
        assert!(q.active);
        assert_eq!(q.id, "cindy");
        assert_eq!(q.plan.as_deref(), Some("PRO"));
        assert_eq!(q.primary.as_ref().unwrap().remaining_rounded(), 51);
        assert_eq!(q.secondary.as_ref().unwrap().remaining_rounded(), 68);
    }
}
