//! Painted art for 伙伴小屋 (made with an image model, see docs/room-art-prompts.md). Drop PNGs
//! named below into `~/Library/Application Support/com.lx04.aicompanion/room/`; the speaker
//! uses each one it finds instead of its own drawing, and draws the rest itself.

use std::path::PathBuf;

/// Pictures the speaker knows how to use.
pub const NAMES: [&str; 6] = ["room_day", "room_dusk", "room_night", "gift_closed", "gift_open", "visitor"];

pub fn dir() -> PathBuf {
    crate::models::Settings::storage_dir().join("room")
}

/// (revision, names present). The revision changes whenever a file is added, removed or
/// replaced, so the speaker's cache never shows an old picture.
pub fn scan() -> (String, Vec<&'static str>) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut present = Vec::new();
    for n in NAMES {
        if let Ok(meta) = std::fs::metadata(dir().join(format!("{n}.png"))) {
            if meta.is_file() && meta.len() > 0 && meta.len() < 8 * 1024 * 1024 {
                n.hash(&mut h);
                meta.len().hash(&mut h);
                if let Ok(m) = meta.modified() {
                    m.hash(&mut h);
                }
                present.push(n);
            }
        }
    }
    (format!("{:010x}", h.finish() & 0xFF_FFFF_FFFF), present)
}

pub fn scene_value() -> serde_json::Value {
    let (rev, art) = scan();
    serde_json::json!({ "rev": rev, "art": art })
}

/// `room/<rev>/<name>.png` → the file's bytes (only known names; no paths from outside).
pub fn bytes(path: &str) -> Option<Vec<u8>> {
    let rest = path.strip_prefix("room/")?;
    let file = rest.rsplit('/').next()?;
    let name = file.strip_suffix(".png")?;
    if !NAMES.contains(&name) {
        return None;
    }
    std::fs::read(dir().join(format!("{name}.png"))).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_known_names_are_served() {
        assert!(super::bytes("room/abc/../../settings.json").is_none());
        assert!(super::bytes("room/abc/secret.png").is_none());
        assert!(super::bytes("other/room_day.png").is_none());
    }
}
