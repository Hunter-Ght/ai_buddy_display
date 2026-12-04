//! Prints what each watcher reads from this Mac right now: `cargo run --example watch_probe`.
use zectrix_note4_companion_lib::{antigravity_watcher, cindy_watcher, codex_watcher};

fn show(src: &str, evs: Vec<zectrix_note4_companion_lib::events_server::IncomingAgentEvent>) {
    for e in evs {
        let steps = e.steps.map(|s| format!("{}/{} {}", s.done, s.total, s.current)).unwrap_or_default();
        println!(
            "[{src}] {:<8} {:<12} 标题={:?}\n    最新一句={:?}\n    动作={:?} 步骤={steps}",
            e.event,
            e.workspace.unwrap_or_default(),
            e.title.unwrap_or_default(),
            e.headline.unwrap_or_default(),
            e.action.unwrap_or_default(),
        );
    }
}

fn main() {
    let home = dirs::home_dir().unwrap();
    let which = std::env::args().nth(1).unwrap_or_default();
    if which.is_empty() || which == "cindy" {
        show("cindy", cindy_watcher::CindySessionWatcher::new(home.clone()).scan());
    }
    if which.is_empty() || which == "codex" {
        show("codex", codex_watcher::CodexSessionWatcher::new(home.join(".codex")).with_seed_window(7 * 86_400).scan());
    }
    if which.is_empty() || which == "agy" {
        show("agy", antigravity_watcher::AntigravityWatcher::new(home.join(".gemini/antigravity")).with_window(7 * 86_400).scan());
    }
    if which.is_empty() || which == "wb" {
        show("wb", zectrix_note4_companion_lib::workbuddy_watcher::WorkBuddyWatcher::new(home.join(".workbuddy")).with_window(14 * 86_400).scan());
        println!("wb credits: {:?}", zectrix_note4_companion_lib::workbuddy_watcher::credit_usage(&home.join(".workbuddy")));
    }
}
