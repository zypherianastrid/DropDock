use std::f32::consts::TAU;
use std::sync::OnceLock;

static CHIME_WAV: OnceLock<Vec<u8>> = OnceLock::new();

/// Synthesizes a short harmonic PCM 16-bit mono WAV completion chime in memory (no external audio assets).
pub fn synthesize_completion_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44_100;
    const DURATION_MS: u32 = 440;
    let total_samples = ((SAMPLE_RATE * DURATION_MS) / 1000) as usize;
    let data_len = (total_samples * 2) as u32;
    let riff_size = 36_u32 + data_len;

    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    // fmt chunk (PCM mono 16-bit)
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16_u32.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    buf.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    buf.extend_from_slice(&2_u16.to_le_bytes());
    buf.extend_from_slice(&16_u16.to_le_bytes());

    // data chunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());

    // Clean two-note rising fifth chime (C6 1046.5 Hz -> G6 1567.98 Hz -> C7 shimmer) with smooth envelope.
    for idx in 0..total_samples {
        let t = idx as f32 / SAMPLE_RATE as f32;
        let note1_env = if t < 0.16 {
            (t / 0.010).min(1.0) * (-((t - 0.010).max(0.0)) * 12.0).exp()
        } else {
            0.0
        };
        let note2_t = (t - 0.11).max(0.0);
        let note2_env = if t >= 0.11 {
            (note2_t / 0.010).min(1.0) * (-(note2_t * 9.0)).exp()
        } else {
            0.0
        };

        let tone1 = (TAU * 1046.5 * t).sin() + 0.25 * (TAU * 2093.0 * t).sin();
        let tone2 = (TAU * 1567.98 * t).sin() + 0.2 * (TAU * 3135.96 * t).sin();

        let mixed = (tone1 * note1_env * 0.42 + tone2 * note2_env * 0.48).clamp(-0.95, 0.95);
        let sample = (mixed * f32::from(i16::MAX)) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
    }

    buf
}

/// Plays the in-memory completion chime asynchronously via Win32 `PlaySoundW`.
#[cfg(windows)]
pub fn play_completion_chime() {
    use windows::Win32::Media::Audio::{
        PlaySoundW, SND_ALIAS, SND_MEMORY, SND_NODEFAULT, SND_SYNC,
    };
    use windows::core::{PCWSTR, w};

    let wav = CHIME_WAV.get_or_init(synthesize_completion_wav);
    let _ = std::thread::Builder::new()
        .name("dropdock-chime".to_owned())
        .spawn(move || {
            let ptr = PCWSTR::from_raw(wav.as_ptr().cast::<u16>());
            // Safety: `CHIME_WAV` holds a `'static` synthesized RIFF WAVE buffer aligned for process lifetime.
            let ok =
                unsafe { PlaySoundW(ptr, None, SND_MEMORY | SND_SYNC | SND_NODEFAULT).as_bool() };
            if !ok {
                let _ =
                    unsafe { PlaySoundW(w!("Notification.Default"), None, SND_ALIAS | SND_SYNC) };
            }
        });
}

#[cfg(not(windows))]
pub fn play_completion_chime() {
    let _ = CHIME_WAV.get_or_init(synthesize_completion_wav);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesized_wav_has_valid_riff_pcm_header_and_audible_samples() {
        let wav = synthesize_completion_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert!(
            wav.len() > 30_000,
            "chime should contain ~440ms PCM samples"
        );

        let max_amp = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(max_amp > 2_000, "synthesized chime must be non-silent");
    }
}
