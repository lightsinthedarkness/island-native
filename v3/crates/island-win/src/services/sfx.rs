use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

static CLICK_WAV: OnceLock<Vec<u8>> = OnceLock::new();
static CHIME_WAV: OnceLock<Vec<u8>> = OnceLock::new();

/// Build a 22050 Hz, 16-bit mono PCM WAV matching v2 `SfxService.BuildWav`.
pub fn build_wav(notes: &[(f64, u32)], gain: f64) -> Vec<u8> {
    let sample_rate: u32 = 22050;
    let total_samples: usize = notes
        .iter()
        .map(|(_, ms)| (sample_rate as usize * *ms as usize) / 1000)
        .sum();
    let data_bytes = (total_samples * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);

    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    buf.extend_from_slice(&1u16.to_le_bytes()); // Mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    buf.extend_from_slice(&2u16.to_le_bytes()); // Block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for &(freq, ms) in notes {
        let count = (sample_rate as usize * ms as usize) / 1000;
        if count == 0 {
            continue;
        }
        for i in 0..count {
            let env = (std::f64::consts::PI * i as f64 / count as f64).sin();
            let val =
                (std::f64::consts::TAU * freq * i as f64 / sample_rate as f64).sin() * env * gain;
            let sample = (val * 32767.0).clamp(-32768.0, 32767.0) as i16;
            buf.extend_from_slice(&sample.to_le_bytes());
        }
    }
    buf
}

pub fn play_click(enabled: bool) {
    if !enabled {
        return;
    }
    let wav = CLICK_WAV.get_or_init(|| build_wav(&[(660.0, 42)], 0.14));
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

pub fn play_alert_chime(enabled: bool) {
    if !enabled {
        return;
    }
    let wav = CHIME_WAV.get_or_init(|| build_wav(&[(587.33, 75), (880.0, 105)], 0.18));
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
