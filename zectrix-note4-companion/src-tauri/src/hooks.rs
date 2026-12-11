use anyhow::{Context, Result};
use chrono::Local;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use toml_edit::{Array, DocumentMut, Item, Table, Value as TomlValue};

use crate::models::{HookStatusReport, DEFAULT_EVENT_PORT};

const HOOK_MARKER: &str = "note4-ai-companion";

pub struct HookPaths {
    pub home: PathBuf,
    pub support_dir: PathBuf,
    pub port: u16,
}

impl HookPaths {
    pub fn default_system() -> Self {
        Self {
            home: dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
            support_dir: crate::models::Settings::storage_dir(),
            port: DEFAULT_EVENT_PORT,
        }
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.support_dir.join("hooks")
    }

    pub fn notify_script_path(&self) -> PathBuf {
        self.scripts_dir().join("note4-hook-report.py")
    }

    pub fn claude_statusline_script_path(&self) -> PathBuf {
        self.scripts_dir().join("note4-claude-statusline.py")
    }

    pub fn claude_cache_path(&self) -> PathBuf {
        self.support_dir.join("claude_quota_cache.json")
    }

    pub fn original_claude_statusline_path(&self) -> PathBuf {
        self.scripts_dir().join("original_claude_statusline.json")
    }
}

/// Inspects which AI coding tools are present and whether our hooks are installed.
pub fn inspect_hooks(paths: &HookPaths) -> HookStatusReport {
    let codex_dir = paths.home.join(".codex");
    let gemini_dir = paths.home.join(".gemini");
    let claude_dir = paths.home.join(".claude");

    let codex_installed = codex_dir.is_dir();
    let antigravity_installed = gemini_dir.join("antigravity").is_dir() || gemini_dir.join("config").is_dir();
    let claude_installed = claude_dir.is_dir();

    let codex_hook_configured = codex_dir
        .join("hooks.json")
        .is_file()
        && fs::read_to_string(codex_dir.join("hooks.json"))
            .map(|s| s.contains(HOOK_MARKER))
            .unwrap_or(false)
        || codex_dir
            .join("config.toml")
            .is_file()
            && fs::read_to_string(codex_dir.join("config.toml"))
                .map(|s| s.contains(HOOK_MARKER))
                .unwrap_or(false);

    let antigravity_hook_configured = fs::read_to_string(gemini_dir.join("config/hooks.json"))
        .map(|s| s.contains(HOOK_MARKER))
        .unwrap_or(false);

    let claude_settings_text = fs::read_to_string(claude_dir.join("settings.json")).unwrap_or_default();
    let claude_hook_configured = claude_settings_text.contains("note4-hook-report.py");
    let claude_statusline_configured = claude_settings_text.contains("note4-claude-statusline.py");

    let mut backup_files = HashMap::new();
    for (name, p) in [
        ("codex_hooks", codex_dir.join("hooks.json.bak")),
        ("codex_config", codex_dir.join("config.toml.bak")),
        ("antigravity_hooks", gemini_dir.join("config/hooks.json.bak")),
        ("claude_settings", claude_dir.join("settings.json.bak")),
    ] {
        if p.is_file() {
            backup_files.insert(name.into(), p.display().to_string());
        }
    }

    let agy_cli_path = crate::quota::find_agy_binary();
    let antigravity_cli_installed = agy_cli_path.is_some();
    let cindy_installed = crate::cindy_watcher::is_cindy_installed(&paths.home);

    HookStatusReport {
        codex_installed,
        codex_hook_configured,
        antigravity_installed,
        antigravity_hook_configured,
        antigravity_cli_installed,
        antigravity_cli_path: agy_cli_path.map(|p| p.display().to_string()),
        claude_installed,
        claude_hook_configured,
        claude_statusline_configured,
        cindy_installed,
        backup_files,
    }
}

/// One-click safe installation:
/// 1. Writes lightweight local Python reporter & Claude statusLine passthrough scripts.
/// 2. Creates `.bak` backups before touching any user config file.
/// 3. Losslessly merges our hook definitions into detected Codex / Antigravity / Claude Code configs.
pub fn install_all_hooks(paths: &HookPaths) -> Result<HookStatusReport> {
    write_helper_scripts(paths)?;

    let codex_dir = paths.home.join(".codex");
    if codex_dir.is_dir() {
        install_codex_hooks(&codex_dir, paths)?;
    }

    let gemini_config_dir = paths.home.join(".gemini/config");
    if gemini_config_dir.is_dir() || paths.home.join(".gemini/antigravity").is_dir() {
        fs::create_dir_all(&gemini_config_dir)?;
        install_antigravity_hooks(&gemini_config_dir.join("hooks.json"), paths)?;
    }

    let claude_dir = paths.home.join(".claude");
    if claude_dir.is_dir() {
        install_claude_hooks(&claude_dir.join("settings.json"), paths)?;
    }

    Ok(inspect_hooks(paths))
}

/// After an app update: if our Claude Code hooks are installed but predate the speaker approval
/// hook, refresh the helper script and Claude's entries (nothing is installed where there was
/// nothing before).
pub fn upgrade_installed_hooks(paths: &HookPaths) -> Result<bool> {
    let settings_path = paths.home.join(".claude/settings.json");
    let text = fs::read_to_string(&settings_path).unwrap_or_default();
    if !text.contains("note4-hook-report.py") || text.contains("PermissionRequest") && text.contains(" approval") {
        return Ok(false);
    }
    write_helper_scripts(paths)?;
    install_claude_hooks(&settings_path, paths)?;
    Ok(true)
}

/// One-click safe uninstall / restore: removes ONLY our hooks & restores original Claude statusLine.
pub fn uninstall_all_hooks(paths: &HookPaths) -> Result<HookStatusReport> {
    let codex_dir = paths.home.join(".codex");
    if codex_dir.join("hooks.json").is_file() {
        remove_json_hooks(&codex_dir.join("hooks.json"))?;
    }
    if codex_dir.join("config.toml").is_file() {
        remove_codex_toml_marker(&codex_dir.join("config.toml"))?;
    }

    let agy_hooks = paths.home.join(".gemini/config/hooks.json");
    if agy_hooks.is_file() {
        remove_json_hooks(&agy_hooks)?;
    }

    let claude_settings = paths.home.join(".claude/settings.json");
    if claude_settings.is_file() {
        remove_claude_hooks(&claude_settings, paths)?;
    }

    Ok(inspect_hooks(paths))
}

fn backup_file_if_exists(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Ok(());
    }
    let bak = PathBuf::from(format!("{}.bak", path.display()));
    // Always preserve first clean .bak plus a timestamped snapshot
    if !bak.is_file() {
        fs::copy(path, &bak)?;
    }
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let ts_bak = PathBuf::from(format!("{}.note4-{}.bak", path.display(), stamp));
    let _ = fs::copy(path, ts_bak);
    Ok(())
}

fn atomic_write(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = PathBuf::from(format!("{}.note4.tmp", path.display()));
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Rewrites our own reporter scripts if hooks were installed before, so an app update reaches
/// them without the user re-installing. Never touches the agents' config files.
pub fn refresh_installed_scripts(paths: &HookPaths) {
    if paths.notify_script_path().is_file() {
        if let Err(err) = write_helper_scripts(paths) {
            tracing::warn!("refreshing hook scripts failed: {err}");
        }
    }
}

fn write_helper_scripts(paths: &HookPaths) -> Result<()> {
    fs::create_dir_all(paths.scripts_dir())?;

    let reporter_script = format!(
        r#"#!/usr/bin/env python3
"""NOTE4 AI Companion local hook reporter ({marker}).

Reports what agents do. The one exception is the `approval` event (Claude Code's
PermissionRequest): when you are away from the Mac it waits for your 允许 / 拒绝 on the
speaker. Without an answer it prints nothing, and the terminal asks as usual."""
import json, os, sys, time, urllib.request

def main():
    agent = sys.argv[1] if len(sys.argv) > 1 else "Agent"
    event = sys.argv[2] if len(sys.argv) > 2 else "activity"
    raw_stdin = ""
    try:
        if not sys.stdin.isatty():
            raw_stdin = sys.stdin.read(65536)
    except Exception:
        pass

    payload_in = {{}}
    if raw_stdin.strip():
        try:
            payload_in = json.loads(raw_stdin)
        except Exception:
            pass

    # Codex `notify` passes its payload as the last argv JSON instead of stdin
    # ({{"type":"agent-turn-complete","thread-id":...,"cwd":...}}).
    if not payload_in and len(sys.argv) > 3:
        try:
            payload_in = json.loads(sys.argv[-1])
        except Exception:
            payload_in = {{}}
    if not isinstance(payload_in, dict):
        payload_in = {{}}

    cwd = payload_in.get("cwd") or payload_in.get("workspace") or os.getcwd()
    workspace = os.path.basename(os.path.normpath(cwd)) if cwd else "workspace"
    session_id = (
        payload_in.get("session_id")
        or payload_in.get("thread-id")
        or payload_in.get("thread_id")
        or payload_in.get("conversation_id")
        or payload_in.get("turn_id")
        or f"{{agent.lower()}}-{{workspace}}"
    )
    tool_name = payload_in.get("tool_name") or payload_in.get("tool") or ""

    def clip(v, n):
        return v[:n] if isinstance(v, str) else None

    def shrink(v, depth=0):
        # Tool inputs can carry whole files; keep only short strings and small structures.
        if isinstance(v, str):
            return v[:400]
        if isinstance(v, dict) and depth < 3:
            return {{k: shrink(x, depth + 1) for k, x in list(v.items())[:24]}}
        if isinstance(v, list) and depth < 3:
            return [shrink(x, depth + 1) for x in v[:24]]
        if isinstance(v, (int, float, bool)) or v is None:
            return v
        return None

    if event == "approval":
        ask = json.dumps({{
            "agent": agent,
            "cwd": cwd,
            "tool_name": clip(tool_name, 200),
            "tool_input": shrink(payload_in.get("tool_input")),
        }}).encode("utf-8")
        try:
            out = urllib.request.urlopen(urllib.request.Request(
                "http://127.0.0.1:{port}/api/approval",
                data=ask,
                headers={{"Content-Type": "application/json"}},
                method="POST",
            ), timeout=590).read().decode("utf-8").strip()
            if out and out != "{{}}":
                sys.stdout.write(out)
        except Exception:
            pass
        return

    last_msg = payload_in.get("last_assistant_message") or payload_in.get("last-assistant-message")
    body = json.dumps({{
        "agent": agent,
        "event": event,
        "session_id": str(session_id),
        "workspace": workspace,
        "cwd": cwd,
        "title": payload_in.get("title") or workspace,
        "detail": tool_name,
        "timestamp": int(time.time()),
        "pid": os.getppid(),
        # Turned into "latest sentence / current action / steps" by the companion app.
        "transcript_path": clip(payload_in.get("transcript_path"), 1024),
        "prompt": clip(payload_in.get("prompt"), 2000),
        "message": clip(payload_in.get("message"), 1000),
        "last_assistant_message": clip(last_msg, 4000),
        "tool_name": clip(tool_name, 200),
        "tool_input": shrink(payload_in.get("tool_input")),
    }}).encode("utf-8")

    req = urllib.request.Request(
        "http://127.0.0.1:{port}/api/event",
        data=body,
        headers={{"Content-Type": "application/json"}},
        method="POST",
    )
    try:
        urllib.request.urlopen(req, timeout=0.8).read()
    except Exception:
        pass

if __name__ == "__main__":
    main()
"#,
        marker = HOOK_MARKER,
        port = paths.port
    );

    let reporter_path = paths.notify_script_path();
    atomic_write(&reporter_path, &reporter_script)?;
    fs::set_permissions(&reporter_path, fs::Permissions::from_mode(0o755))?;

    let statusline_script = format!(
        r#"#!/usr/bin/env python3
"""NOTE4 AI Companion Claude Code statusLine tap ({marker}). Preserves user's original statusLine output."""
import json, os, subprocess, sys, time

CACHE_PATH = {cache_path:?}
ORIG_PATH = {orig_path:?}

def extract_pct(obj):
    if not isinstance(obj, dict):
        return None, None
    rem = obj.get("remaining_percentage")
    if rem is None:
        rem = obj.get("remaining_percent")
    if rem is None:
        used = obj.get("used_percentage")
        if used is None:
            used = obj.get("used_percent")
        if used is None:
            used = obj.get("utilization")
        if isinstance(used, (int, float)):
            rem = max(0.0, min(100.0, 100.0 - float(used)))
    resets = obj.get("resets_at") or obj.get("reset_at")
    return (float(rem) if isinstance(rem, (int, float)) else None), (int(resets) if isinstance(resets, (int, float)) else None)

def main():
    raw = sys.stdin.read()
    try:
        data = json.loads(raw) if raw.strip() else {{}}
        rl = data.get("rate_limits") or {{}}
        five_rem, five_reset = extract_pct(rl.get("five_hour"))
        seven_rem, seven_reset = extract_pct(rl.get("seven_day"))
        model = None
        if isinstance(data.get("model"), dict):
            model = data["model"].get("display_name") or data["model"].get("id")
        elif isinstance(data.get("model"), str):
            model = data["model"]
        if five_rem is not None or seven_rem is not None:
            os.makedirs(os.path.dirname(CACHE_PATH), exist_ok=True)
            tmp = CACHE_PATH + ".tmp"
            with open(tmp, "w", encoding="utf-8") as f:
                json.dump({{
                    "updated_at": int(time.time()),
                    "five_hour_remaining_percent": five_rem,
                    "five_hour_resets_at": five_reset,
                    "seven_day_remaining_percent": seven_rem,
                    "seven_day_resets_at": seven_reset,
                    "model": model,
                }}, f)
            os.replace(tmp, CACHE_PATH)
    except Exception:
        pass

    # Pass through to user's original statusLine command if one existed
    try:
        if os.path.isfile(ORIG_PATH):
            with open(ORIG_PATH, "r", encoding="utf-8") as f:
                orig = json.load(f)
            cmd = orig.get("command") if isinstance(orig, dict) else None
            if cmd:
                proc = subprocess.run(cmd, input=raw, text=True, shell=True, capture_output=True, timeout=2)
                if proc.stdout:
                    sys.stdout.write(proc.stdout)
                    return
    except Exception:
        pass

if __name__ == "__main__":
    main()
"#,
        marker = HOOK_MARKER,
        cache_path = paths.claude_cache_path().display().to_string(),
        orig_path = paths.original_claude_statusline_path().display().to_string(),
    );

    let sl_path = paths.claude_statusline_script_path();
    atomic_write(&sl_path, &statusline_script)?;
    fs::set_permissions(&sl_path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn install_codex_hooks(codex_dir: &Path, paths: &HookPaths) -> Result<()> {
    // 1. Modern Codex hooks.json (non-destructive merge)
    let hooks_json_path = codex_dir.join("hooks.json");
    backup_file_if_exists(&hooks_json_path)?;
    let mut root: Value = if hooks_json_path.is_file() {
        serde_json::from_str(&fs::read_to_string(&hooks_json_path)?)
            .unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };

    let script = paths.notify_script_path().display().to_string();
    let events = [
        ("SessionStart", "start", None),
        ("PostToolUse", "working", None),
        ("PermissionRequest", "waiting", None),
        ("Stop", "done", None),
        ("Interrupt", "error", None),
    ];
    merge_hook_entries(&mut root, "Codex", &script, &events);
    atomic_write(&hooks_json_path, &(serde_json::to_string_pretty(&root)? + "\n"))?;

    // 2. Also non-destructively ensure ~/.codex/config.toml has our optional companion section
    //    WITHOUT overwriting the user's existing `notify` or any project/plugin tables!
    let config_toml_path = codex_dir.join("config.toml");
    if config_toml_path.is_file() {
        backup_file_if_exists(&config_toml_path)?;
        let raw = fs::read_to_string(&config_toml_path)?;
        let mut doc = raw
            .parse::<DocumentMut>()
            .context("解析 ~/.codex/config.toml 失败")?;
        // Only add `notify` if the user hasn't set one; otherwise preserve their existing `notify` intact
        if !doc.contains_key("notify") {
            let mut arr = Array::new();
            arr.push("python3");
            arr.push(script.as_str());
            arr.push("Codex");
            arr.push("done");
            doc["notify"] = Item::Value(TomlValue::Array(arr));
        }
        // Store a clean metadata marker table so we can detect & remove cleanly
        let mut meta = Table::new();
        meta["enabled"] = toml_edit::value(true);
        meta["endpoint"] = toml_edit::value(format!("http://127.0.0.1:{}/api/event", paths.port));
        doc[HOOK_MARKER] = Item::Table(meta);
        atomic_write(&config_toml_path, &doc.to_string())?;
    }
    Ok(())
}

fn remove_codex_toml_marker(config_toml_path: &Path) -> Result<()> {
    let raw = fs::read_to_string(config_toml_path)?;
    let mut doc = raw.parse::<DocumentMut>()?;
    doc.remove(HOOK_MARKER);
    // Only remove `notify` if it points to our script
    if let Some(notify_item) = doc.get("notify") {
        if notify_item.to_string().contains("note4-hook-report.py") {
            doc.remove("notify");
        }
    }
    atomic_write(config_toml_path, &doc.to_string())?;
    Ok(())
}

fn install_antigravity_hooks(hooks_path: &Path, paths: &HookPaths) -> Result<()> {
    backup_file_if_exists(hooks_path)?;
    let mut root: Value = if hooks_path.is_file() {
        serde_json::from_str(&fs::read_to_string(hooks_path)?).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };

    let script = paths.notify_script_path().display().to_string();
    let events = [
        ("SessionStart", "start", None),
        ("PreToolUse", "working", None),
        ("PostToolUse", "working", None),
        ("Stop", "done", None),
    ];
    merge_hook_entries(&mut root, "Antigravity", &script, &events);
    atomic_write(hooks_path, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    Ok(())
}

fn install_claude_hooks(settings_path: &Path, paths: &HookPaths) -> Result<()> {
    backup_file_if_exists(settings_path)?;
    let mut root: Value = if settings_path.is_file() {
        serde_json::from_str(&fs::read_to_string(settings_path)?).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };

    let script = paths.notify_script_path().display().to_string();
    // `Notification` also fires for "Claude is waiting for your input" ~60 s after a turn ends.
    // Unfiltered, that flipped every finished task from DONE back to "等待确认". Only permission
    // prompts mean the agent is blocked on the user.
    let events = [
        ("UserPromptSubmit", "working", None),
        ("PreToolUse", "working", None),
        ("Notification", "waiting", Some("permission_prompt")),
        ("Stop", "done", None),
        // Waits for 允许 / 拒绝 on the speaker when you are away (see approvals.rs).
        ("PermissionRequest", "approval", None),
    ];
    merge_hook_entries(&mut root, "Claude Code", &script, &events);

    // Non-destructively wrap existing statusLine so user's original output is preserved
    let sl_cmd = format!(
        "python3 {}",
        shell_escape(&paths.claude_statusline_script_path().display().to_string())
    );
    if let Some(existing_sl) = root.get("statusLine").cloned() {
        let already_ours = existing_sl
            .get("command")
            .and_then(|c| c.as_str())
            .is_some_and(|c| c.contains("note4-claude-statusline.py"));
        if !already_ours {
            atomic_write(
                &paths.original_claude_statusline_path(),
                &serde_json::to_string_pretty(&existing_sl)?,
            )?;
        }
    }
    root["statusLine"] = json!({
        "type": "command",
        "command": sl_cmd
    });

    atomic_write(settings_path, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    Ok(())
}

fn remove_claude_hooks(settings_path: &Path, paths: &HookPaths) -> Result<()> {
    let mut root: Value =
        serde_json::from_str(&fs::read_to_string(settings_path)?).unwrap_or_else(|_| json!({}));
    strip_our_hooks_from_value(&mut root);

    let is_our_sl = root
        .get("statusLine")
        .and_then(|s| s.get("command"))
        .and_then(|c| c.as_str())
        .is_some_and(|c| c.contains("note4-claude-statusline.py"));
    if is_our_sl {
        if let Ok(orig_raw) = fs::read_to_string(paths.original_claude_statusline_path()) {
            if let Ok(orig_val) = serde_json::from_str::<Value>(&orig_raw) {
                root["statusLine"] = orig_val;
            } else if let Some(obj) = root.as_object_mut() {
                obj.remove("statusLine");
            }
            let _ = fs::remove_file(paths.original_claude_statusline_path());
        } else if let Some(obj) = root.as_object_mut() {
            obj.remove("statusLine");
        }
    }

    atomic_write(settings_path, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    Ok(())
}

fn remove_json_hooks(path: &Path) -> Result<()> {
    let mut root: Value =
        serde_json::from_str(&fs::read_to_string(path)?).unwrap_or_else(|_| json!({}));
    strip_our_hooks_from_value(&mut root);
    atomic_write(path, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    Ok(())
}

fn merge_hook_entries(
    root: &mut Value,
    agent: &str,
    script_path: &str,
    events: &[(&str, &str, Option<&str>)],
) {
    if !root.is_object() {
        *root = json!({});
    }
    let hooks_map = root
        .as_object_mut()
        .unwrap()
        .entry("hooks")
        .or_insert_with(|| json!({}));
    if !hooks_map.is_object() {
        *hooks_map = json!({});
    }
    let hooks_obj = hooks_map.as_object_mut().unwrap();

    for &(event_name, action_arg, matcher) in events {
        let arr = hooks_obj
            .entry(event_name)
            .or_insert_with(|| json!([]))
            .as_array_mut();
        let Some(groups) = arr else { continue };

        // Remove any prior entry created by NOTE4 companion to stay idempotent
        for group in groups.iter_mut() {
            if let Some(inner) = group.get_mut("hooks").and_then(|h| h.as_array_mut()) {
                inner.retain(|item| !is_our_hook_item(item));
            }
        }
        groups.retain(|g| {
            g.get("hooks")
                .and_then(|h| h.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(true)
        });

        let cmd = format!(
            "python3 {} {} {}",
            shell_escape(script_path),
            shell_escape(agent),
            action_arg
        );
        let mut group = json!({
            "hooks": [{
                "type": "command",
                "command": cmd,
                // The approval hook may wait for an answer on the speaker; the rest only report.
                "timeout": if action_arg == "approval" { 600 } else { 2 },
                "statusMessage": format!("NOTE4 AI 伴侣 ({})", HOOK_MARKER)
            }]
        });
        if let Some(m) = matcher {
            group["matcher"] = json!(m);
        }
        groups.push(group);
    }
}

fn strip_our_hooks_from_value(root: &mut Value) {
    let Some(hooks_obj) = root.get_mut("hooks").and_then(|h| h.as_object_mut()) else {
        return;
    };
    let mut empty_keys = Vec::new();
    for (event_name, val) in hooks_obj.iter_mut() {
        if let Some(groups) = val.as_array_mut() {
            for group in groups.iter_mut() {
                if let Some(inner) = group.get_mut("hooks").and_then(|h| h.as_array_mut()) {
                    inner.retain(|item| !is_our_hook_item(item));
                }
            }
            groups.retain(|g| {
                g.get("hooks")
                    .and_then(|h| h.as_array())
                    .map(|a| !a.is_empty())
                    .unwrap_or(true)
            });
            if groups.is_empty() {
                empty_keys.push(event_name.clone());
            }
        }
    }
    for k in empty_keys {
        hooks_obj.remove(&k);
    }
}

fn is_our_hook_item(item: &Value) -> bool {
    let cmd_match = item
        .get("command")
        .and_then(|c| c.as_str())
        .is_some_and(|c| c.contains("note4-hook-report.py"));
    let msg_match = item
        .get("statusMessage")
        .and_then(|m| m.as_str())
        .is_some_and(|m| m.contains(HOOK_MARKER));
    cmd_match || msg_match
}

fn shell_escape(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_'))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn lossless_json_and_toml_merge_and_clean_uninstall() {
        let dir = tempdir().unwrap();
        let home = dir.path().to_path_buf();
        let support = dir.path().join("support");

        // Setup simulated user configs with pre-existing settings & hooks
        fs::create_dir_all(home.join(".codex")).unwrap();
        fs::write(
            home.join(".codex/config.toml"),
            "model = \"gpt-6.1-sol\"\nnotify = [\"/usr/local/bin/my-notifier\"]\n\n[projects.\"/tmp/demo\"]\ntrust_level = \"trusted\"\n",
        )
        .unwrap();

        fs::create_dir_all(home.join(".gemini/config")).unwrap();
        fs::write(
            home.join(".gemini/config/hooks.json"),
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo existing-agy"}]}]}}"#,
        )
        .unwrap();

        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(
            home.join(".claude/settings.json"),
            r#"{"env":{"ANTHROPIC_MODEL":"sonnet"},"statusLine":{"type":"command","command":"echo user-sl"},"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo existing-claude"}]}]}}"#,
        )
        .unwrap();

        let paths = HookPaths {
            home: home.clone(),
            support_dir: support,
            port: 47890,
        };

        let status = install_all_hooks(&paths).unwrap();
        assert!(status.codex_hook_configured);
        assert!(status.antigravity_hook_configured);
        assert!(status.claude_hook_configured);
        assert!(status.claude_statusline_configured);

        // The reporter script must be valid Python (it is generated from a Rust format string).
        let compiled = std::process::Command::new("python3")
            .args(["-m", "py_compile"])
            .arg(paths.notify_script_path())
            .status()
            .unwrap();
        assert!(compiled.success());

        // Verify backups were created
        assert!(home.join(".codex/config.toml.bak").is_file());
        assert!(home.join(".gemini/config/hooks.json.bak").is_file());
        assert!(home.join(".claude/settings.json.bak").is_file());

        // Verify user's existing Codex notify & model were untouched!
        let codex_toml = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        assert!(codex_toml.contains("my-notifier"));
        assert!(codex_toml.contains("gpt-6.1-sol"));

        // Verify user's existing Antigravity hook was preserved
        let agy_raw = fs::read_to_string(home.join(".gemini/config/hooks.json")).unwrap();
        assert!(agy_raw.contains("existing-agy"));
        assert!(agy_raw.contains("note4-hook-report.py"));

        // Verify user's existing Claude env & hook were preserved
        let claude_json: Value =
            serde_json::from_str(&fs::read_to_string(home.join(".claude/settings.json")).unwrap())
                .unwrap();
        assert_eq!(claude_json["env"]["ANTHROPIC_MODEL"], "sonnet");
        assert!(claude_json.to_string().contains("existing-claude"));
        assert_eq!(
            claude_json["hooks"]["Notification"][0]["matcher"],
            "permission_prompt"
        );
        assert!(claude_json["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("note4-claude-statusline.py"));

        // Now uninstall and verify clean restoration!
        let after = uninstall_all_hooks(&paths).unwrap();
        assert!(!after.codex_hook_configured);
        assert!(!after.antigravity_hook_configured);
        assert!(!after.claude_hook_configured);
        assert!(!after.claude_statusline_configured);

        let restored_claude: Value =
            serde_json::from_str(&fs::read_to_string(home.join(".claude/settings.json")).unwrap())
                .unwrap();
        assert_eq!(restored_claude["statusLine"]["command"], "echo user-sl");
        assert!(restored_claude.to_string().contains("existing-claude"));
        assert!(!restored_claude.to_string().contains("note4-hook-report.py"));
    }
}
