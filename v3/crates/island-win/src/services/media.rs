use crate::services::http::{url_encode, winhttp_get_text};
use crate::system::now_unix_ms;
use island_core::fft::compute_fft_bands;
use island_core::parsers::{current_lyric_line, parse_lrc, LyricLine};
use island_core::MediaSnapshot;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

pub struct MediaController {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
    pub snapshot: MediaSnapshot,
    pub accent_hex: String,
    last_track_key: String,
    lyrics_shared: Arc<Mutex<(String, Vec<LyricLine>)>>,
    fft_stop: Option<Arc<AtomicBool>>,
    fft_shared: Arc<Mutex<([f32; 12], f32)>>,
}

impl MediaController {
    pub fn new() -> Self {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()
            .and_then(|op| op.get().ok());
        Self {
            manager,
            snapshot: MediaSnapshot::default(),
            accent_hex: "#0A84FF".into(),
            last_track_key: String::new(),
            lyrics_shared: Arc::new(Mutex::new((String::new(), Vec::new()))),
            fft_stop: None,
            fft_shared: Arc::new(Mutex::new(([0.0; 12], 0.0))),
        }
    }

    /// Poll current SMTC session. Returns `true` if track changed (so lyrics/art updated).
    pub fn poll_smtc(&mut self) -> bool {
        if self.manager.is_none() {
            self.manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.get().ok());
        }
        let Some(mgr) = &self.manager else {
            return false;
        };
        let Ok(session) = mgr.GetCurrentSession() else {
            let was_active = self.snapshot.is_active;
            if was_active {
                self.snapshot = MediaSnapshot::default();
                self.last_track_key.clear();
                if let Ok(mut g) = self.lyrics_shared.lock() {
                    g.0.clear();
                    g.1.clear();
                }
            }
            return was_active;
        };

        let playback = match session.GetPlaybackInfo() {
            Ok(p) => p,
            Err(_) => return false,
        };
        let status = playback
            .PlaybackStatus()
            .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped);
        let is_playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        let is_active =
            is_playing || status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused;

        let props = session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| op.get().ok());
        let title = props
            .as_ref()
            .and_then(|p| p.Title().ok())
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let artist = props
            .as_ref()
            .and_then(|p| p.Artist().ok())
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();

        let source_aumid = session
            .SourceAppUserModelId()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let source_app = friendly_media_source(&source_aumid);

        let mut pos_sec = 0.0f64;
        let mut dur_sec = 0.0f64;
        let mut updated_ms = now_unix_ms();
        if let Ok(tl) = session.GetTimelineProperties() {
            if let Ok(p) = tl.Position() {
                pos_sec = (p.Duration as f64 / 10_000_000.0).max(0.0);
            }
            if let (Ok(st), Ok(en)) = (tl.StartTime(), tl.EndTime()) {
                if en.Duration > st.Duration {
                    dur_sec = (en.Duration - st.Duration) as f64 / 10_000_000.0;
                }
            }
            if let Ok(lu) = tl.LastUpdatedTime() {
                // UniversalTime is 100ns ticks since 1601-01-01
                const DIFF: i64 = 116_444_736_000_000_000;
                if lu.UniversalTime > DIFF {
                    updated_ms = (lu.UniversalTime - DIFF) / 10_000;
                }
            }
        }

        let track_key = format!("{}|{}", title, artist);
        let track_changed = track_key != self.last_track_key;
        let mut thumb_bytes = if track_changed {
            None
        } else {
            self.snapshot.thumbnail_bytes.clone()
        };

        if track_changed {
            self.last_track_key = track_key.clone();
            if let Ok(mut g) = self.lyrics_shared.lock() {
                g.0 = track_key.clone();
                g.1.clear();
            }
            if let Some(p) = &props {
                if let Ok(thumb_ref) = p.Thumbnail() {
                    if let Some(bytes) = read_thumbnail_bytes(&thumb_ref) {
                        self.accent_hex = accent_from_track_hash(&title, &artist);
                        thumb_bytes = Some(bytes);
                    }
                }
            }
            if thumb_bytes.is_none() {
                self.accent_hex = accent_from_track_hash(&title, &artist);
            }
            if !title.trim().is_empty() {
                self.spawn_lyrics_fetch(track_key, title.clone(), artist.clone());
            }
        }

        let active_now = is_active && !title.trim().is_empty();
        self.snapshot = MediaSnapshot {
            is_active: active_now,
            is_playing: active_now && is_playing,
            title,
            artist,
            source_app,
            position_sec: pos_sec,
            duration_sec: dur_sec,
            thumbnail_bytes: thumb_bytes,
            timeline_updated_ms: updated_ms,
        };
        track_changed
    }

    pub fn current_lyric(&self, now_ms: i64) -> String {
        let pos = self.snapshot.live_position_sec(now_ms);
        if let Ok(g) = self.lyrics_shared.lock() {
            if g.0 == self.last_track_key {
                return current_lyric_line(&g.1, pos).to_string();
            }
        }
        String::new()
    }

    pub fn toggle_play_pause(&self) {
        if let Some(s) = self.current_session() {
            let _ = s.TryTogglePlayPauseAsync().and_then(|op| op.get());
        }
    }

    pub fn next_track(&self) {
        if let Some(s) = self.current_session() {
            let _ = s.TrySkipNextAsync().and_then(|op| op.get());
        }
    }

    pub fn prev_track(&self) {
        if let Some(s) = self.current_session() {
            let _ = s.TrySkipPreviousAsync().and_then(|op| op.get());
        }
    }

    pub fn seek_to_sec(&mut self, sec: f64) {
        if self.snapshot.duration_sec <= 0.0 {
            return;
        }
        let clamped = sec.clamp(0.0, self.snapshot.duration_sec);
        self.snapshot.position_sec = clamped;
        self.snapshot.timeline_updated_ms = now_unix_ms();
        if let Some(s) = self.current_session() {
            let ticks = (clamped * 10_000_000.0) as i64;
            let _ = s.TryChangePlaybackPositionAsync(ticks).and_then(|op| op.get());
        }
    }

    /// Lazy WASAPI loopback FFT: runs ONLY when audio is playing AND a media surface is visible!
    /// Stops immediately and frees `IAudioClient` when paused or tucked -> 0 KB idle cost.
    pub fn set_fft_active(&mut self, want_active: bool) {
        let running = self.fft_stop.is_some();
        if want_active && !running {
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = stop.clone();
            let shared = self.fft_shared.clone();
            let _ = std::thread::Builder::new()
                .name("island-wasapi-fft".into())
                .spawn(move || {
                    run_wasapi_loopback_fft(stop_bg, shared);
                });
            self.fft_stop = Some(stop);
        } else if !want_active && running {
            if let Some(stop) = self.fft_stop.take() {
                stop.store(true, Ordering::Relaxed);
            }
            if let Ok(mut g) = self.fft_shared.lock() {
                *g = ([0.0; 12], 0.0);
            }
        }
    }

    pub fn fft_state(&self) -> ([f32; 12], f32) {
        if self.fft_stop.is_none() {
            return ([0.0; 12], 0.0);
        }
        self.fft_shared
            .lock()
            .map(|g| *g)
            .unwrap_or(([0.0; 12], 0.0))
    }

    fn current_session(&self) -> Option<GlobalSystemMediaTransportControlsSession> {
        self.manager.as_ref()?.GetCurrentSession().ok()
    }

    fn spawn_lyrics_fetch(&self, track_key: String, title: String, artist: String) {
        let shared = self.lyrics_shared.clone();
        let _ = std::thread::Builder::new()
            .name("island-lyrics".into())
            .spawn(move || {
                let url = format!(
                    "https://lrclib.net/api/get?track_name={}&artist_name={}",
                    url_encode(&title),
                    url_encode(&artist)
                );
                if let Some(body) = winhttp_get_text(&url, "IslandNativeV3/3.0", 3000) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                        if let Some(lrc) = v.get("syncedLyrics").and_then(|x| x.as_str()) {
                            let parsed = parse_lrc(lrc);
                            if let Ok(mut g) = shared.lock() {
                                if g.0 == track_key {
                                    g.1 = parsed;
                                }
                            }
                        }
                    }
                }
            });
    }
}

impl Drop for MediaController {
    fn drop(&mut self) {
        self.set_fft_active(false);
    }
}

fn read_thumbnail_bytes(
    thumb_ref: &windows::Storage::Streams::IRandomAccessStreamReference,
) -> Option<Vec<u8>> {
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as usize;
    if size == 0 || size > 2 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.SetInputStreamOptions(InputStreamOptions::ReadAhead).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.get().ok()? as usize;
    if loaded == 0 {
        return None;
    }
    let mut buf = vec![0u8; loaded];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

fn friendly_media_source(aumid: &str) -> String {
    if aumid.trim().is_empty() {
        return "Media".into();
    }
    let l = aumid.to_ascii_lowercase();
    if l.contains("spotify") {
        return "Spotify".into();
    }
    if l.contains("brave") {
        return "Brave".into();
    }
    if l.contains("chrome") {
        return "Chrome".into();
    }
    if l.contains("msedge") {
        return "Edge".into();
    }
    if l.contains("firefox") {
        return "Firefox".into();
    }
    if l.contains("vlc") {
        return "VLC".into();
    }
    if l.contains("applemusic") {
        return "Apple Music".into();
    }
    let base = aumid.split('!').next().unwrap_or(aumid);
    base.rsplit('.').next().unwrap_or(base).to_string()
}

fn accent_from_track_hash(title: &str, artist: &str) -> String {
    const PALETTE: &[&str] = &[
        "#FF2D55", "#0A84FF", "#30D158", "#BF5AF2", "#FF9F0A", "#64D2FF", "#FF375F",
    ];
    let mut h: usize = 5381;
    for b in title.bytes().chain(artist.bytes()) {
        h = h.wrapping_mul(33).wrapping_add(b as usize);
    }
    PALETTE[h % PALETTE.len()].to_string()
}

/// Real WASAPI Loopback capture feeding our pure-Rust 12-band FFT!
fn run_wasapi_loopback_fft(stop: Arc<AtomicBool>, shared: Arc<Mutex<([f32; 12], f32)>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res = (|| -> windows::core::Result<()> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let fmt_ptr = client.GetMixFormat()?;
            let init_res = (|| -> windows::core::Result<()> {
                let fmt = *fmt_ptr;
                let channels = fmt.nChannels.max(1) as usize;
                let _sample_rate = fmt.nSamplesPerSec.max(8000);
                let is_float = fmt.wFormatTag == 3
                    || (fmt.wFormatTag == 0xFFFE
                        && (*(fmt_ptr as *const WAVEFORMATEXTENSIBLE)).SubFormat.data1 == 3);
                let bits = fmt.wBitsPerSample;

                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    1_000_000, // 100 ms buffer
                    0,
                    fmt_ptr,
                    None,
                )?;
                let capture: IAudioCaptureClient = client.GetService()?;
                client.Start()?;

                let mut ring = [0.0f64; 1024];
                let mut ring_pos = 0usize;
                let mut smooth_bands = [0.0f32; 12];

                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(24));
                    let mut pkt_frames = capture.GetNextPacketSize().unwrap_or(0);
                    while pkt_frames > 0 && !stop.load(Ordering::Relaxed) {
                        let mut data_ptr = std::ptr::null_mut();
                        let mut num_frames = 0u32;
                        let mut flags = 0u32;
                        if capture
                            .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                            .is_err()
                        {
                            break;
                        }
                        let mut got_samples = false;
                        if !data_ptr.is_null() && num_frames > 0 && (flags & 0x2) == 0 {
                            let nf = num_frames as usize;
                            if is_float && bits == 32 {
                                let samples = std::slice::from_raw_parts(
                                    data_ptr as *const f32,
                                    nf * channels,
                                );
                                for f in 0..nf {
                                    let mut s = 0.0f64;
                                    for c in 0..channels {
                                        s += samples[f * channels + c] as f64;
                                    }
                                    ring[ring_pos] = s / channels as f64;
                                    ring_pos = (ring_pos + 1) & 1023;
                                }
                                got_samples = true;
                            } else if bits == 16 {
                                let samples = std::slice::from_raw_parts(
                                    data_ptr as *const i16,
                                    nf * channels,
                                );
                                for f in 0..nf {
                                    let mut s = 0.0f64;
                                    for c in 0..channels {
                                        s += samples[f * channels + c] as f64 / 32768.0;
                                    }
                                    ring[ring_pos] = s / channels as f64;
                                    ring_pos = (ring_pos + 1) & 1023;
                                }
                                got_samples = true;
                            }
                        }
                        let _ = capture.ReleaseBuffer(num_frames);

                        if got_samples {
                            let mut linear = [0.0f64; 1024];
                            let tail = 1024 - ring_pos;
                            linear[..tail].copy_from_slice(&ring[ring_pos..]);
                            linear[tail..].copy_from_slice(&ring[..ring_pos]);
                            let raw_bands = compute_fft_bands(&linear, 12);
                            let mut sum = 0.0f32;
                            for i in 0..12 {
                                let target = raw_bands.get(i).copied().unwrap_or(0.0);
                                smooth_bands[i] = smooth_bands[i] * 0.45 + target * 0.55;
                                sum += smooth_bands[i];
                            }
                            let energy = (sum / 12.0).clamp(0.0, 1.0);
                            if let Ok(mut g) = shared.lock() {
                                *g = (smooth_bands, energy);
                            }
                        }
                        pkt_frames = capture.GetNextPacketSize().unwrap_or(0);
                    }
                }

                let _ = client.Stop();
                let _ = fmt_ptr as *const WAVEFORMATEX;
                Ok(())
            })();
            CoTaskMemFree(Some(fmt_ptr as *const std::ffi::c_void));
            init_res
        })();
        let _ = res;
        CoUninitialize();
    }
}
