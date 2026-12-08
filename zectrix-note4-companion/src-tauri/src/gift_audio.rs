//! Built-in 15-second luxury unboxing audio library (embedded inside the Mac app ONLY)
//! plus optional custom local audio import/normalization.
//!
//! Only the SINGLE chosen audio track is transferred to LX04 internal flash when sealing
//! or rehearsing a Gift Card, keeping the Android companion APK ultra-lightweight (~60 KB).

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::models::GiftCardConfig;

pub const DEFAULT_GIFT_MUSIC_ID: &str = crate::edition::GIFT_MUSIC_ID;
pub const DEFAULT_GIFT_MUSIC_VOLUME: u8 = 55;
pub const MAX_INPUT_AUDIO_BYTES: usize = 18 * 1024 * 1024;
pub const MAX_SEALED_AUDIO_BYTES: usize = 5 * 1024 * 1024;

static MP3_NEBULA: &[u8] = include_bytes!("../assets/audio/nebula_15s.mp3");
static MP3_VISION_DAWN: &[u8] = include_bytes!("../assets/audio/vision_dawn_15s.mp3");
static MP3_WINTER_AURORA: &[u8] = include_bytes!("../assets/audio/winter_aurora_15s.mp3");
static MP3_SILK_HORIZON: &[u8] = include_bytes!("../assets/audio/silk_horizon_15s.mp3");
static MP3_ZEN_MIST: &[u8] = include_bytes!("../assets/audio/zen_mist_15s.mp3");
static MP3_GLASS_GARDEN: &[u8] = include_bytes!("../assets/audio/glass_garden_15s.mp3");
/// A gift edition's own opening music (see edition.rs); never in the general build.
#[cfg(feature = "gift-edition")]
static MP3_EDITION: &[u8] = include_bytes!(env!("GIFT_EDITION_MUSIC_FILE"));

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GiftMusicTrackInfo {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub tag: String,
    pub duration_secs: f32,
    pub size_bytes: usize,
}

#[derive(Clone, Debug)]
pub struct ResolvedGiftAudio {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub ext: String,
    pub volume: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PreparedCustomAudio {
    pub name: String,
    pub mime: String,
    pub ext: String,
    pub size_bytes: usize,
    pub data_url: String,
    pub trimmed_to_15s: bool,
}

pub fn builtin_tracks() -> Vec<GiftMusicTrackInfo> {
    #[allow(unused_mut)] // only the gift edition adds its own track first
    let mut tracks = Vec::new();
    #[cfg(feature = "gift-edition")]
    tracks.push(GiftMusicTrackInfo {
        id: "edition_15s".into(),
        title: env!("GIFT_EDITION_MUSIC_TITLE").into(),
        subtitle: env!("GIFT_EDITION_MUSIC_SUBTITLE").into(),
        tag: "专属 · 15s".into(),
        duration_secs: 15.0,
        size_bytes: MP3_EDITION.len(),
    });
    tracks.extend(vec![
        GiftMusicTrackInfo {
            id: "nebula_15s".into(),
            title: "星云苏醒".into(),
            subtitle: "深邃星云铺底 + 玻璃泛音 + 慢速电钢呼吸".into(),
            tag: "推荐 · 15s".into(),
            duration_secs: 15.0,
            size_bytes: MP3_NEBULA.len(),
        },
        GiftMusicTrackInfo {
            id: "vision_dawn_15s".into(),
            title: "晨光视界".into(),
            subtitle: "三音水晶微光 + 清透毛毡钢琴，百搭浅色礼卡".into(),
            tag: "清透 · 15s".into(),
            duration_secs: 15.0,
            size_bytes: MP3_VISION_DAWN.len(),
        },
        GiftMusicTrackInfo {
            id: "winter_aurora_15s".into(),
            title: "冬夜极光".into(),
            subtitle: "雪夜星光泛音 + 慢竖琴涟漪，圣诞树缎带礼卡绝配".into(),
            tag: "冬夜 · 15s".into(),
            duration_secs: 15.0,
            size_bytes: MP3_WINTER_AURORA.len(),
        },
        GiftMusicTrackInfo {
            id: "silk_horizon_15s".into(),
            title: "深海微光".into(),
            subtitle: "天鹅绒低暖电钢 + 柔和脉搏，黑金/博朗/极客桌面".into(),
            tag: "深沉 · 15s".into(),
            duration_secs: 15.0,
            size_bytes: MP3_SILK_HORIZON.len(),
        },
        GiftMusicTrackInfo {
            id: "zen_mist_15s".into(),
            title: "空山浮雾".into(),
            subtitle: "颂钵苏醒 + 毡音钢琴 + 孤弦吉他与气声长笛".into(),
            tag: "禅意 · 15s".into(),
            duration_secs: 15.0,
            size_bytes: MP3_ZEN_MIST.len(),
        },
        GiftMusicTrackInfo {
            id: "glass_garden_15s".into(),
            title: "琉璃星海".into(),
            subtitle: "晶莹玻璃琶音 + 交响竖琴水波 + 丝绒慢弦".into(),
            tag: "浪漫 · 15s".into(),
            duration_secs: 15.0,
            size_bytes: MP3_GLASS_GARDEN.len(),
        },
    ]);
    tracks
}

pub fn builtin_track_bytes(id: &str) -> Option<&'static [u8]> {
    match id {
        "nebula_15s" => Some(MP3_NEBULA),
        "vision_dawn_15s" => Some(MP3_VISION_DAWN),
        "winter_aurora_15s" => Some(MP3_WINTER_AURORA),
        "silk_horizon_15s" => Some(MP3_SILK_HORIZON),
        "zen_mist_15s" => Some(MP3_ZEN_MIST),
        "glass_garden_15s" => Some(MP3_GLASS_GARDEN),
        #[cfg(feature = "gift-edition")]
        "edition_15s" => Some(MP3_EDITION),
        _ => None,
    }
}

pub fn builtin_track_data_url(id: &str) -> Option<String> {
    let bytes = builtin_track_bytes(id)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:audio/mpeg;base64,{b64}"))
}

/// Resolves the single selected audio payload (built-in or custom) for sealing/rehearsing on LX04.
pub fn resolve_gift_audio_payload(cfg: &GiftCardConfig) -> Option<ResolvedGiftAudio> {
    let volume = cfg.music_volume.min(100);
    if volume == 0 {
        return None;
    }
    let id = cfg.music_id.trim();
    if id.is_empty() || id == "none" {
        return None;
    }
    if id == "custom" {
        let raw_b64 = cfg.custom_audio_base64.as_deref()?.trim();
        if raw_b64.is_empty() {
            return None;
        }
        let (mime, ext, bytes) = decode_audio_data_url(raw_b64).ok()?;
        if bytes.is_empty() || bytes.len() > MAX_SEALED_AUDIO_BYTES {
            return None;
        }
        return Some(ResolvedGiftAudio {
            bytes,
            mime,
            ext,
            volume,
        });
    }
    let bytes = builtin_track_bytes(id)?;
    Some(ResolvedGiftAudio {
        bytes: bytes.to_vec(),
        mime: "audio/mpeg".into(),
        ext: "mp3".into(),
        volume,
    })
}

fn decode_audio_data_url(input: &str) -> Result<(String, String, Vec<u8>)> {
    let trimmed = input.trim();
    let (mime, b64_part) = if let Some(rest) = trimmed.strip_prefix("data:") {
        let (header, data) = rest
            .split_once(',')
            .ok_or_else(|| anyhow!("音频数据格式无效（缺少逗号分隔）"))?;
        let mime = header
            .split(';')
            .next()
            .unwrap_or("audio/mpeg")
            .trim()
            .to_ascii_lowercase();
        (mime, data)
    } else {
        ("audio/mpeg".to_string(), trimmed)
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64_part.trim())
        .context("音频 Base64 解码失败")?;
    let ext = mime_to_ext(&mime).to_string();
    Ok((mime, ext, bytes))
}

fn mime_to_ext(mime: &str) -> &'static str {
    let m = mime.to_ascii_lowercase();
    if m.contains("mp4") || m.contains("m4a") || m.contains("aac") {
        "m4a"
    } else if m.contains("ogg") {
        "ogg"
    } else if m.contains("wav") {
        "wav"
    } else {
        "mp3"
    }
}

fn filename_ext(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn find_ffmpeg() -> Option<PathBuf> {
    for p in [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/usr/bin/ffmpeg",
    ] {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    if let Ok(out) = Command::new("/usr/bin/which").arg("ffmpeg").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() && Path::new(&s).is_file() {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}

/// Imports a user-chosen local audio file, optionally trimming to a smooth 15-second
/// opening with fade-in/fade-out (via ffmpeg if installed, or macOS native afconvert for WAV).
pub fn prepare_custom_audio(
    filename: &str,
    data_base64: &str,
    trim_to_15s: bool,
) -> Result<PreparedCustomAudio> {
    let clean_name = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("自定义开箱音乐")
        .trim()
        .to_string();

    let (detected_mime, detected_ext, raw_bytes) = decode_audio_data_url(data_base64)?;
    if raw_bytes.is_empty() {
        bail!("音频文件为空");
    }
    if raw_bytes.len() > MAX_INPUT_AUDIO_BYTES {
        bail!("音频文件超过 18 MB，请先选一首较短的音频或 MP3/M4A 文件");
    }

    let file_ext = {
        let e = filename_ext(&clean_name);
        if e.is_empty() {
            detected_ext.clone()
        } else {
            e
        }
    };

    // 1. Prefer ffmpeg when trimming to 15s or normalizing large/uncompressed audio
    if let Some(ffmpeg) = find_ffmpeg() {
        let needs_ffmpeg = trim_to_15s
            || raw_bytes.len() > 2 * 1024 * 1024
            || !matches!(file_ext.as_str(), "mp3" | "m4a" | "aac");
        if needs_ffmpeg {
            if let Ok((out_bytes, trimmed)) =
                transcode_with_ffmpeg(&ffmpeg, &raw_bytes, &file_ext, trim_to_15s)
            {
                if !out_bytes.is_empty() && out_bytes.len() <= MAX_SEALED_AUDIO_BYTES {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&out_bytes);
                    return Ok(PreparedCustomAudio {
                        name: clean_name,
                        mime: "audio/mpeg".into(),
                        ext: "mp3".into(),
                        size_bytes: out_bytes.len(),
                        data_url: format!("data:audio/mpeg;base64,{b64}"),
                        trimmed_to_15s: trimmed,
                    });
                }
            }
        }
    }

    // 2. Fallback on macOS without ffmpeg: convert WAV/AIFF/FLAC via built-in /usr/bin/afconvert
    if matches!(file_ext.as_str(), "wav" | "aif" | "aiff" | "flac" | "caf")
        && Path::new("/usr/bin/afconvert").is_file()
    {
        if let Ok(m4a_bytes) = transcode_with_afconvert(&raw_bytes, &file_ext) {
            if !m4a_bytes.is_empty() && m4a_bytes.len() <= MAX_SEALED_AUDIO_BYTES {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&m4a_bytes);
                return Ok(PreparedCustomAudio {
                    name: clean_name,
                    mime: "audio/mp4".into(),
                    ext: "m4a".into(),
                    size_bytes: m4a_bytes.len(),
                    data_url: format!("data:audio/mp4;base64,{b64}"),
                    trimmed_to_15s: false,
                });
            }
        }
    }

    // 3. Direct pass-through for Android-native formats (MP3/M4A/AAC/OGG) within size limit
    let (final_mime, final_ext) = match file_ext.as_str() {
        "mp3" => ("audio/mpeg".to_string(), "mp3".to_string()),
        "m4a" | "mp4" | "aac" => ("audio/mp4".to_string(), "m4a".to_string()),
        "ogg" => ("audio/ogg".to_string(), "ogg".to_string()),
        _ => (detected_mime, detected_ext),
    };
    if raw_bytes.len() > MAX_SEALED_AUDIO_BYTES {
        bail!(
            "音频体积为 {:.1} MB（超过 5 MB 限制），请勾选「自动裁剪为 15 秒渐入渐出」或换用更轻量的 MP3/M4A",
            raw_bytes.len() as f64 / (1024.0 * 1024.0)
        );
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(&raw_bytes);
    Ok(PreparedCustomAudio {
        name: clean_name,
        mime: final_mime.clone(),
        ext: final_ext,
        size_bytes: raw_bytes.len(),
        data_url: format!("data:{final_mime};base64,{b64}"),
        trimmed_to_15s: false,
    })
}

fn transcode_with_ffmpeg(
    ffmpeg: &Path,
    raw_bytes: &[u8],
    in_ext: &str,
    trim_to_15s: bool,
) -> Result<(Vec<u8>, bool)> {
    let tmp_dir = std::env::temp_dir().join(format!("lx04_audio_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)?;
    let safe_ext = if in_ext.chars().all(|c| c.is_ascii_alphanumeric()) && !in_ext.is_empty() {
        in_ext
    } else {
        "bin"
    };
    let in_path = tmp_dir.join(format!("input.{safe_ext}"));
    let out_path = tmp_dir.join("output.mp3");
    std::fs::write(&in_path, raw_bytes)?;

    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-loglevel", "error", "-i"])
        .arg(&in_path);
    if trim_to_15s {
        cmd.args([
            "-t",
            "15.0",
            "-af",
            "afade=t=in:st=0:d=0.35,afade=t=out:st=12.6:d=2.4",
        ]);
    } else {
        cmd.args(["-t", "45.0", "-af", "afade=t=in:st=0:d=0.25"]);
    }
    cmd.args(["-ac", "2", "-ar", "44100", "-codec:a", "libmp3lame", "-b:a", "160k"])
        .arg(&out_path);

    let status = cmd.status();
    let result = match status {
        Ok(st) if st.success() => std::fs::read(&out_path)
            .map(|b| (b, trim_to_15s))
            .context("读取转码后的 MP3 失败"),
        Ok(st) => Err(anyhow!("ffmpeg 转码失败 (exit {st})")),
        Err(e) => Err(anyhow!("调用 ffmpeg 失败: {e}")),
    };
    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

fn transcode_with_afconvert(raw_bytes: &[u8], in_ext: &str) -> Result<Vec<u8>> {
    let tmp_dir = std::env::temp_dir().join(format!("lx04_afconv_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)?;
    let in_path = tmp_dir.join(format!("input.{in_ext}"));
    let out_path = tmp_dir.join("output.m4a");
    std::fs::write(&in_path, raw_bytes)?;

    let status = Command::new("/usr/bin/afconvert")
        .args(["-f", "m4af", "-d", "aac", "-b", "160000"])
        .arg(&in_path)
        .arg(&out_path)
        .status();

    let result = match status {
        Ok(st) if st.success() => std::fs::read(&out_path).context("读取 afconvert 输出失败"),
        Ok(st) => Err(anyhow!("afconvert 失败 (exit {st})")),
        Err(e) => Err(anyhow!("调用 afconvert 失败: {e}")),
    };
    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_has_every_track_with_the_edition_default_first() {
        let tracks = builtin_tracks();
        assert_eq!(tracks.len(), if cfg!(feature = "gift-edition") { 7 } else { 6 });
        assert_eq!(tracks[0].id, DEFAULT_GIFT_MUSIC_ID);
        for t in &tracks {
            let bytes = builtin_track_bytes(&t.id).expect("embedded bytes");
            assert!(bytes.len() > 100_000, "{} unexpectedly small", t.id);
            assert_eq!(bytes.len(), t.size_bytes);
        }
    }

    #[test]
    fn resolve_payload_respects_mute_and_builtin_selection() {
        let mut cfg = GiftCardConfig::default();
        let resolved = resolve_gift_audio_payload(&cfg).expect("default track");
        assert_eq!(resolved.ext, "mp3");
        assert_eq!(resolved.volume, DEFAULT_GIFT_MUSIC_VOLUME);
        assert_eq!(resolved.bytes.len(), builtin_track_bytes(DEFAULT_GIFT_MUSIC_ID).unwrap().len());

        cfg.music_id = "none".into();
        assert!(resolve_gift_audio_payload(&cfg).is_none());

        cfg.music_id = "winter_aurora_15s".into();
        cfg.music_volume = 0;
        assert!(resolve_gift_audio_payload(&cfg).is_none());

        cfg.music_volume = 72;
        let aurora = resolve_gift_audio_payload(&cfg).expect("aurora track");
        assert_eq!(aurora.bytes.len(), MP3_WINTER_AURORA.len());
        assert_eq!(aurora.volume, 72);
    }

    #[test]
    fn resolve_custom_audio_data_url_works() {
        let sample = b"ID3fake_mp3_payload_for_test";
        let b64 = base64::engine::general_purpose::STANDARD.encode(sample);
        let cfg = GiftCardConfig {
            music_id: "custom".into(),
            music_volume: 60,
            custom_audio_name: Some("my_song.mp3".into()),
            custom_audio_base64: Some(format!("data:audio/mpeg;base64,{b64}")),
            ..GiftCardConfig::default()
        };
        let resolved = resolve_gift_audio_payload(&cfg).expect("custom payload");
        assert_eq!(resolved.ext, "mp3");
        assert_eq!(resolved.mime, "audio/mpeg");
        assert_eq!(resolved.bytes, sample);
        assert_eq!(resolved.volume, 60);
    }
}
