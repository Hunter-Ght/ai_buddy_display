use chrono::{Local, Timelike};
use zectrix_sdk::AudioClip;

use crate::models::{AgentStatus, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChimeKind {
    Done,
    Waiting,
    Error,
}

impl ChimeKind {
    pub fn from_transition(before: Option<AgentStatus>, after: AgentStatus) -> Option<Self> {
        if before == Some(after) {
            return None;
        }
        match after {
            AgentStatus::Done => Some(ChimeKind::Done),
            AgentStatus::Waiting => Some(ChimeKind::Waiting),
            AgentStatus::Error => Some(ChimeKind::Error),
            _ => None,
        }
    }
}

/// Checks whether current local hour falls inside the configured Do-Not-Disturb window.
pub fn is_in_dnd(settings: &Settings) -> bool {
    if !settings.dnd_enabled {
        return false;
    }
    let hour = Local::now().hour() as u8;
    let start = settings.dnd_start_hour % 24;
    let end = settings.dnd_end_hour % 24;
    if start == end {
        return false;
    }
    if start < end {
        hour >= start && hour < end
    } else {
        hour >= start || hour < end
    }
}

/// Synthesizes a clean, soft 16 kHz mono signed 16-bit PCM clip for NOTE4's built-in speaker.
/// Uses gentle harmonic overtones and smooth cosine attack/release envelopes to avoid clicks.
pub fn synthesize_chime(kind: ChimeKind) -> AudioClip {
    const SAMPLE_RATE: f32 = 16_000.0;

    // (frequency_hz, duration_ms)
    let notes: &[(f32, usize)] = match kind {
        // Warm ascending C5 -> E5 -> G5 major triad (gentle completion chime)
        ChimeKind::Done => &[(523.25, 115), (659.25, 115), (783.99, 280)],
        // Crisp double chime E5 -> pause -> E5 (needs attention)
        ChimeKind::Waiting => &[(659.25, 150), (0.0, 95), (659.25, 220)],
        // Soft descending two-note G4 -> D4 (error notice)
        ChimeKind::Error => &[(392.00, 150), (0.0, 60), (293.66, 260)],
    };

    let total_samples: usize = notes.iter().map(|(_, ms)| ms * 16).sum();
    let mut samples = Vec::with_capacity(total_samples);

    for &(freq, ms) in notes {
        let count = ms * 16;
        let attack_len = 200.0f32.min(count as f32 * 0.25);
        let release_len = 640.0f32.min(count as f32 * 0.55);

        for i in 0..count {
            if freq <= 0.0 {
                samples.push(0);
                continue;
            }
            let t = i as f32;
            let attack = (t / attack_len).min(1.0);
            let release = ((count - i) as f32 / release_len).min(1.0);
            let env = attack * release;

            let phase = std::f32::consts::TAU * freq * t / SAMPLE_RATE;
            // Warm bell-like timber: fundamental + soft 2nd & 3rd harmonics
            let wave = phase.sin() + 0.18 * (2.0 * phase).sin() + 0.05 * (3.0 * phase).sin();
            let sample = (wave * env * 12_500.0).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            samples.push(sample);
        }
    }

    AudioClip { samples }
}

/// Encodes the exact 16 kHz mono PCM16 chime into a standard WAV byte buffer
/// so the macOS UI can preview the identical chime locally even before NOTE4 is paired.
pub fn synthesize_wav(kind: ChimeKind) -> Vec<u8> {
    let clip = synthesize_chime(kind);
    let data_len = (clip.samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&16_000u32.to_le_bytes()); // 16 kHz
    out.extend_from_slice(&32_000u32.to_le_bytes()); // Byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16u16.to_le_bytes()); // 16-bit
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in clip.samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chimes_are_non_empty_valid_16khz_pcm() {
        for kind in [ChimeKind::Done, ChimeKind::Waiting, ChimeKind::Error] {
            let clip = synthesize_chime(kind);
            assert!(clip.samples.len() >= 4_000);
            assert!(clip.samples.len() <= 16_000);
            assert!(clip.samples.iter().any(|&s| s != 0));
            let wav = synthesize_wav(kind);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            assert_eq!(&wav[24..28], &16_000u32.to_le_bytes());
            assert_eq!(wav.len(), 44 + clip.samples.len() * 2);
        }
        assert_ne!(
            synthesize_chime(ChimeKind::Done).samples,
            synthesize_chime(ChimeKind::Waiting).samples
        );
    }

    #[test]
    fn transitions_trigger_only_on_status_change() {
        assert_eq!(
            ChimeKind::from_transition(Some(AgentStatus::Working), AgentStatus::Done),
            Some(ChimeKind::Done)
        );
        assert_eq!(
            ChimeKind::from_transition(Some(AgentStatus::Done), AgentStatus::Done),
            None
        );
        assert_eq!(
            ChimeKind::from_transition(Some(AgentStatus::Working), AgentStatus::Waiting),
            Some(ChimeKind::Waiting)
        );
        assert_eq!(
            ChimeKind::from_transition(Some(AgentStatus::Idle), AgentStatus::Working),
            None
        );
    }
}
