pub mod agent_pipe;
pub mod audio_hud;
pub mod hardware;
pub mod http;
pub mod launcher;
pub mod media;
pub mod privacy;
pub mod sfx;
pub mod shelf_share;
pub mod sqlite_notif;
pub mod td_ipc;
pub mod tg_uia;
pub mod tiling_wm;
pub mod toast_notify;
pub mod tray_panel;
pub mod wallpaper;
pub mod weather_todo;

use crate::notch_draw::{AgentApprovalView, LocalQrView, TrayIconView};
use crate::services::agent_pipe::{AgentDecision, AgentPipeEvent, AgentPipeServer};
use crate::services::audio_hud::AudioHudController;
use crate::services::hardware::HardwareMonitor;
use crate::services::launcher::{focus_or_launch_notification_app, launch_app};
use crate::services::media::MediaController;
use crate::services::privacy::{poll_privacy_consent, PrivacySnapshot};
use crate::services::shelf_share::{LocalShareServer, ShelfClipboardStore};
use crate::services::sqlite_notif::UniversalNotifWatcher;
use crate::services::td_ipc::{TdIpcClient, TdIpcEvent, TdStatusSnapshot};
use crate::services::tg_uia::{try_send_telegram_reply_uia, TelegramUiaScanner};
use crate::services::tray_panel::scan_real_tray_icons;
use crate::services::weather_todo::WeatherTodoStore;
use crate::system::{now_unix_ms, read_clipboard_text, write_clipboard_text};
use island_core::state_machine::{DeviceAlertEvent, HudEvent, NotificationItem};
use island_core::{ClipboardEntry, HardwareSnapshot, MediaSnapshot, ShelfFileItem, TodoItem, WeatherSnapshot};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_SERVICE_UPDATE: u32 = WM_APP + 20;

#[derive(Debug, Clone)]
pub enum ServiceCommand {
    MediaTogglePlay,
    MediaNext,
    MediaPrev,
    MediaSeekSec(f64),
    SetFftNeeded(bool),
    SetHardwarePanelOpen(bool),
    SetVolume(i32),
    ToggleMute,
    SetBrightness(i32),
    ToggleMicMute,
    AddShelfFiles(Vec<String>),
    ClearShelfFiles,
    ClearUnpinnedClipboard,
    TogglePinClipboard(usize),
    StartQrShare(String),
    StopQrShare,
    AddTodo(String),
    ToggleTodo(String),
    ClearDoneTodos,
    RefreshWeather,
    ScanTrayIcons,
    SendQuickReply {
        app_name: String,
        primary_app_id: String,
        sender: String,
        chat_id: i64,
        text: String,
    },
    TdLoginPhone {
        api_id: i32,
        api_hash: String,
        phone: String,
    },
    TdLoginQr {
        api_id: i32,
        api_hash: String,
    },
    TdSubmitCode(String),
    TdSubmitPassword(String),
    TdResetSession,
    TdRestartHelper,
    ResolveAgentApproval(AgentDecision),
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct PendingApproval {
    pub view: AgentApprovalView,
    pub started_ms: i64,
    pub responder: Arc<Mutex<Option<Sender<AgentDecision>>>>,
}

#[derive(Debug, Clone, Default)]
pub struct ServiceSharedState {
    pub media: MediaSnapshot,
    pub media_accent_hex: String,
    pub current_lyric: String,
    pub fft_bands: [f32; 12],
    pub audio_energy: f32,
    pub volume_percent: i32,
    pub volume_muted: bool,
    pub brightness_percent: i32,
    pub mic_muted: bool,
    pub privacy: PrivacySnapshot,
    pub hardware: HardwareSnapshot,
    pub wifi_online: bool,
    pub weather: WeatherSnapshot,
    pub todos: Vec<TodoItem>,
    pub shelf_files: Vec<ShelfFileItem>,
    pub clipboard_items: Vec<ClipboardEntry>,
    pub active_qr: Option<LocalQrView>,
    pub tray_icons: Vec<TrayIconView>,
    pub tray_status: String,
    pub notif_history: Vec<NotificationItem>,
    pub is_agent_active: bool,
    pub agent_summary: String,
    pub td_status: TdStatusSnapshot,
    // Queued one-shot events consumed by UI thread
    pub pending_notifs: Vec<NotificationItem>,
    pub pending_huds: Vec<HudEvent>,
    pub pending_alerts: Vec<DeviceAlertEvent>,
    pub active_approval: Option<PendingApproval>,
}

pub struct ServiceRuntime {
    pub shared: Arc<Mutex<ServiceSharedState>>,
    cmd_tx: Sender<ServiceCommand>,
    stop: Arc<AtomicBool>,
    _pipe: AgentPipeServer,
}

impl ServiceRuntime {
    pub fn start(
        notify_hwnd: HWND,
        data_dir: PathBuf,
        benchmark_mode: bool,
        enable_tdlib: bool,
    ) -> Self {
        let shared = Arc::new(Mutex::new(ServiceSharedState {
            media_accent_hex: "#0A84FF".into(),
            volume_percent: 50,
            brightness_percent: 80,
            wifi_online: true,
            tray_status: "Siap memindai ikon tray".into(),
            ..Default::default()
        }));
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (pipe_tx, pipe_rx) = mpsc::channel();
        let (td_tx, td_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));

        let pipe = AgentPipeServer::start(pipe_tx);

        let sh_bg = shared.clone();
        let stop_bg = stop.clone();
        let hwnd_raw = notify_hwnd.0 as isize;

        let _ = std::thread::Builder::new()
            .name("island-services".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                services_worker_loop(
                    hwnd_raw,
                    data_dir,
                    benchmark_mode,
                    enable_tdlib,
                    sh_bg,
                    cmd_rx,
                    pipe_rx,
                    td_tx,
                    td_rx,
                    stop_bg,
                );
                unsafe {
                    CoUninitialize();
                }
            });

        Self {
            shared,
            cmd_tx,
            stop,
            _pipe: pipe,
        }
    }

    pub fn send(&self, cmd: ServiceCommand) {
        let _ = self.cmd_tx.send(cmd);
    }
}

impl Drop for ServiceRuntime {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(ServiceCommand::Shutdown);
    }
}

fn post_ui_wake(hwnd_raw: isize) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut c_void),
                WM_SERVICE_UPDATE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

fn services_worker_loop(
    hwnd_raw: isize,
    data_dir: PathBuf,
    benchmark_mode: bool,
    enable_tdlib: bool,
    shared: Arc<Mutex<ServiceSharedState>>,
    cmd_rx: mpsc::Receiver<ServiceCommand>,
    pipe_rx: mpsc::Receiver<AgentPipeEvent>,
    td_tx: Sender<TdIpcEvent>,
    td_rx: mpsc::Receiver<TdIpcEvent>,
    stop: Arc<AtomicBool>,
) {
    let mut media = MediaController::new();
    let mut audio_hud = AudioHudController::new();
    let mut hw = HardwareMonitor::new();
    let mut notif_watcher = UniversalNotifWatcher::new();
    let mut tg_uia = TelegramUiaScanner::new();
    let mut shelf = ShelfClipboardStore::load(&data_dir);
    let mut share = LocalShareServer::default();
    let mut wt = WeatherTodoStore::load(&data_dir);
    let mut td_client: Option<TdIpcClient> = if enable_tdlib && !benchmark_mode {
        Some(TdIpcClient::start(td_tx.clone()))
    } else {
        None
    };

    let mut last_clip_seq = unsafe { GetClipboardSequenceNumber() };
    let mut fft_needed = false;
    let mut hw_panel_open = false;

    // Initial sync into shared state
    {
        let initial_hw = hw.poll_hardware();
        let initial_priv = poll_privacy_consent();
        let _ = notif_watcher.poll_once();
        if let Ok(mut st) = shared.lock() {
            st.volume_percent = audio_hud.volume_percent;
            st.volume_muted = audio_hud.volume_muted;
            st.brightness_percent = audio_hud.brightness_percent;
            st.mic_muted = audio_hud.mic_muted;
            st.hardware = initial_hw;
            st.wifi_online = hw.wifi_online;
            st.privacy = initial_priv;
            st.weather = wt.weather.clone();
            st.todos = wt.todos.clone();
            st.shelf_files = shelf.files.clone();
            st.clipboard_items = shelf.clipboard.clone();
            st.notif_history = notif_watcher.history.clone();
        }
        post_ui_wake(hwnd_raw);
    }

    let mut tick: u64 = 0;
    let mut weather_boot_done = benchmark_mode; // skip external HTTP during offline benchmark unless forced
    let weather_busy = Arc::new(AtomicBool::new(false));
    let mut last_pushed_lyric = String::new();

    while !stop.load(Ordering::Relaxed) {
        let mut dirty = false;

        // 1. Drain all UI commands immediately
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                ServiceCommand::Shutdown => return,
                ServiceCommand::MediaTogglePlay => {
                    media.toggle_play_pause();
                    media.poll_smtc();
                    dirty = true;
                }
                ServiceCommand::MediaNext => {
                    media.next_track();
                    media.poll_smtc();
                    dirty = true;
                }
                ServiceCommand::MediaPrev => {
                    media.prev_track();
                    media.poll_smtc();
                    dirty = true;
                }
                ServiceCommand::MediaSeekSec(sec) => {
                    media.seek_to_sec(sec);
                    dirty = true;
                }
                ServiceCommand::SetFftNeeded(need) => {
                    fft_needed = need;
                    media.set_fft_active(fft_needed && media.snapshot.is_playing);
                }
                ServiceCommand::SetHardwarePanelOpen(open) => {
                    hw_panel_open = open;
                    hw.set_gpu_sampling_active(open);
                    if open {
                        audio_hud.read_brightness();
                        let h = hw.poll_hardware();
                        if let Ok(mut st) = shared.lock() {
                            st.hardware = h;
                            st.brightness_percent = audio_hud.brightness_percent;
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::SetVolume(pct) => {
                    let ev = audio_hud.set_volume_percent(pct);
                    if let Ok(mut st) = shared.lock() {
                        st.volume_percent = audio_hud.volume_percent;
                        st.volume_muted = audio_hud.volume_muted;
                        st.pending_huds.push(ev);
                    }
                    dirty = true;
                }
                ServiceCommand::ToggleMute => {
                    let ev = audio_hud.toggle_mute();
                    if let Ok(mut st) = shared.lock() {
                        st.volume_muted = audio_hud.volume_muted;
                        st.pending_huds.push(ev);
                    }
                    dirty = true;
                }
                ServiceCommand::SetBrightness(pct) => {
                    let ev = audio_hud.set_brightness_percent(pct);
                    if let Ok(mut st) = shared.lock() {
                        st.brightness_percent = audio_hud.brightness_percent;
                        st.pending_huds.push(ev);
                    }
                    dirty = true;
                }
                ServiceCommand::ToggleMicMute => {
                    let m = audio_hud.toggle_mic_mute();
                    if let Ok(mut st) = shared.lock() {
                        st.mic_muted = m;
                    }
                    dirty = true;
                }
                ServiceCommand::AddShelfFiles(paths) => {
                    if shelf.add_files(&paths) {
                        if let Ok(mut st) = shared.lock() {
                            st.shelf_files = shelf.files.clone();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::ClearShelfFiles => {
                    if shelf.clear_files() {
                        if let Ok(mut st) = shared.lock() {
                            st.shelf_files.clear();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::ClearUnpinnedClipboard => {
                    if shelf.clear_unpinned_clipboard() {
                        if let Ok(mut st) = shared.lock() {
                            st.clipboard_items = shelf.clipboard.clone();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::TogglePinClipboard(idx) => {
                    if shelf.toggle_pin_at(idx) {
                        if let Ok(mut st) = shared.lock() {
                            st.clipboard_items = shelf.clipboard.clone();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::StartQrShare(path) => {
                    let qr = share.start(&path, false);
                    if let Ok(mut st) = shared.lock() {
                        st.active_qr = qr;
                    }
                    dirty = true;
                }
                ServiceCommand::StopQrShare => {
                    share.stop();
                    if let Ok(mut st) = shared.lock() {
                        st.active_qr = None;
                    }
                    dirty = true;
                }
                ServiceCommand::AddTodo(text) => {
                    if wt.add_todo(&text) {
                        if let Ok(mut st) = shared.lock() {
                            st.todos = wt.todos.clone();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::ToggleTodo(id) => {
                    if wt.toggle_todo(&id) {
                        if let Ok(mut st) = shared.lock() {
                            st.todos = wt.todos.clone();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::ClearDoneTodos => {
                    if wt.clear_done() {
                        if let Ok(mut st) = shared.lock() {
                            st.todos = wt.todos.clone();
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::RefreshWeather => {
                    spawn_weather_fetch(
                        &data_dir,
                        &shared,
                        &weather_busy,
                        hwnd_raw,
                    );
                }
                ServiceCommand::ScanTrayIcons => {
                    if let Ok(mut st) = shared.lock() {
                        st.tray_status = "Memindai ikon tray…".into();
                    }
                    post_ui_wake(hwnd_raw);
                    let icons = scan_real_tray_icons();
                    let status = if icons.is_empty() {
                        "Tidak ada ikon tray latar aktif".into()
                    } else {
                        format!("{} ikon tray aktif · klik kiri buka, klik kanan menu", icons.len())
                    };
                    if let Ok(mut st) = shared.lock() {
                        st.tray_icons = icons;
                        st.tray_status = status;
                    }
                    dirty = true;
                }
                ServiceCommand::SendQuickReply {
                    app_name,
                    primary_app_id,
                    sender,
                    chat_id,
                    text,
                } => {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        let is_tg = app_name.eq_ignore_ascii_case("Telegram");
                        let mut sent = false;
                        if is_tg && chat_id != 0 {
                            if let Some(td) = &td_client {
                                sent = td.send_text(chat_id, trimmed);
                            }
                        }
                        if is_tg && !sent {
                            sent = try_send_telegram_reply_uia(&sender, trimmed);
                        }
                        if !sent {
                            // Universal Quick Reply fallback: copy reply to clipboard & focus/launch source app!
                            let _ = write_clipboard_text(trimmed);
                            if !focus_or_launch_notification_app(&app_name, &primary_app_id)
                                && is_tg
                            {
                                let _ = launch_app("Telegram.exe");
                            }
                        }
                    }
                }
                ServiceCommand::TdLoginPhone {
                    api_id,
                    api_hash,
                    phone,
                } => {
                    if td_client.is_none() {
                        td_client = Some(TdIpcClient::start(td_tx.clone()));
                    }
                    if let Some(td) = &td_client {
                        td.send_login_phone(api_id, &api_hash, &phone);
                    }
                }
                ServiceCommand::TdLoginQr { api_id, api_hash } => {
                    if td_client.is_none() {
                        td_client = Some(TdIpcClient::start(td_tx.clone()));
                    }
                    if let Some(td) = &td_client {
                        td.send_login_qr(api_id, &api_hash);
                    }
                }
                ServiceCommand::TdSubmitCode(code) => {
                    if let Some(td) = &td_client {
                        td.send_code(&code);
                    }
                }
                ServiceCommand::TdSubmitPassword(pw) => {
                    if let Some(td) = &td_client {
                        td.send_password(&pw);
                    }
                }
                ServiceCommand::TdResetSession => {
                    if let Some(td) = &td_client {
                        td.reset_session();
                    }
                }
                ServiceCommand::TdRestartHelper => {
                    if let Some(td) = &td_client {
                        td.restart_helper();
                    } else {
                        td_client = Some(TdIpcClient::start(td_tx.clone()));
                    }
                }
                ServiceCommand::ResolveAgentApproval(dec) => {
                    let pending = shared
                        .lock()
                        .ok()
                        .and_then(|mut st| st.active_approval.take());
                    if let Some(p) = pending {
                        if let Ok(mut r) = p.responder.lock() {
                            if let Some(tx) = r.take() {
                                let _ = tx.send(dec);
                            }
                        }
                    }
                    dirty = true;
                }
            }
        }

        // 2. Drain Agent Named Pipe events
        while let Ok(ev) = pipe_rx.try_recv() {
            match ev {
                AgentPipeEvent::Activity { is_active, summary } => {
                    if let Ok(mut st) = shared.lock() {
                        st.is_agent_active = is_active;
                        st.agent_summary = summary;
                    }
                    dirty = true;
                }
                AgentPipeEvent::ApprovalRequest {
                    view,
                    started_ms,
                    responder,
                } => {
                    if let Ok(mut st) = shared.lock() {
                        st.active_approval = Some(PendingApproval {
                            view,
                            started_ms,
                            responder,
                        });
                    }
                    dirty = true;
                }
            }
        }

        // 2b. Drain TDLib helper IPC events
        while let Ok(ev) = td_rx.try_recv() {
            match ev {
                TdIpcEvent::Status(snap) => {
                    if let Ok(mut st) = shared.lock() {
                        st.td_status = snap;
                    }
                    dirty = true;
                }
                TdIpcEvent::Message(item) => {
                    notif_watcher.record_history(item.clone());
                    if let Ok(mut st) = shared.lock() {
                        st.notif_history = notif_watcher.history.clone();
                        st.pending_notifs.push(item);
                    }
                    dirty = true;
                }
            }
        }

        // 3. Periodic polling schedules (tick = 150ms)
        // FFT sync every 150ms only while active
        if fft_needed && media.snapshot.is_playing {
            let (bands, energy) = media.fft_state();
            if let Ok(mut st) = shared.lock() {
                st.fft_bands = bands;
                st.audio_energy = energy;
                st.current_lyric = media.current_lyric(now_unix_ms());
            }
            dirty = true;
        }

        // Audio external volume key poll + clipboard seq check (~450ms)
        if tick % 3 == 0 {
            if let Some(ev) = audio_hud.poll_audio() {
                if let Ok(mut st) = shared.lock() {
                    st.volume_percent = audio_hud.volume_percent;
                    st.volume_muted = audio_hud.volume_muted;
                    st.mic_muted = audio_hud.mic_muted;
                    st.pending_huds.push(ev);
                }
                dirty = true;
            }
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq != last_clip_seq {
                last_clip_seq = seq;
                if let Some(txt) = read_clipboard_text() {
                    if shelf.record_clipboard_text(&txt) {
                        if let Ok(mut st) = shared.lock() {
                            st.clipboard_items = shelf.clipboard.clone();
                        }
                        dirty = true;
                    }
                }
            }
        }

        // SMTC poll (~750ms) — avoid redundant thumbnail clones & wakes when state unchanged
        if tick % 5 == 0 {
            let prev_playing = media.snapshot.is_playing;
            let prev_active = media.snapshot.is_active;
            let prev_title = media.snapshot.title.clone();
            let changed = media.poll_smtc();
            media.set_fft_active(fft_needed && media.snapshot.is_playing);
            let lyric = media.current_lyric(now_unix_ms());
            let lyric_changed = lyric != last_pushed_lyric;
            if changed
                || prev_playing != media.snapshot.is_playing
                || prev_active != media.snapshot.is_active
                || prev_title != media.snapshot.title
                || (media.snapshot.is_playing && (fft_needed || lyric_changed))
            {
                last_pushed_lyric = lyric.clone();
                if let Ok(mut st) = shared.lock() {
                    if changed || prev_title != media.snapshot.title {
                        st.media = media.snapshot.clone();
                        st.media_accent_hex = media.accent_hex.clone();
                    } else {
                        st.media.is_active = media.snapshot.is_active;
                        st.media.is_playing = media.snapshot.is_playing;
                        st.media.position_sec = media.snapshot.position_sec;
                        st.media.duration_sec = media.snapshot.duration_sec;
                        st.media.timeline_updated_ms = media.snapshot.timeline_updated_ms;
                    }
                    st.current_lyric = lyric;
                }
                dirty = true;
            }
        }

        // Universal Windows Notifications fast poll (~1.05s) so consecutive chats arrive immediately
        if tick % 7 == 0 {
            let arrived = notif_watcher.poll_once();
            if !arrived.is_empty() {
                if let Ok(mut st) = shared.lock() {
                    st.notif_history = notif_watcher.history.clone();
                    st.pending_notifs.extend(arrived);
                    dirty = true;
                }
            }
        }

        // Privacy Consent + Power/BT alerts (~2.4s)
        if tick % 16 == 0 {
            let priv_snap = poll_privacy_consent();
            let alerts = hw.poll_device_alerts();

            if let Ok(mut st) = shared.lock() {
                if st.privacy != priv_snap {
                    st.privacy = priv_snap;
                    dirty = true;
                }
                if !alerts.is_empty() {
                    st.pending_alerts.extend(alerts);
                    dirty = true;
                }
            }
        }

        // Hardware poll: fast (1.5s) when Hardware panel is open, lazy (6s) when idle
        let hw_interval = if hw_panel_open { 10 } else { 40 };
        if tick % hw_interval == 0 {
            let snap = hw.poll_hardware();
            if let Ok(mut st) = shared.lock() {
                st.hardware = snap;
                st.wifi_online = hw.wifi_online;
            }
            if hw_panel_open {
                dirty = true;
            }
        }

        // Telegram UIA fallback scan (~1.8s) — ONLY runs when TDLib helper is NOT connected/ready,
        // avoiding unnecessary UIAutomationCore COM overhead and threadpool churn when TDLib is active!
        if !benchmark_mode && tick % 12 == 6 {
            let td_ready = td_client.as_ref().map(|t| t.is_ready()).unwrap_or(false);
            if !td_ready {
                let items = tg_uia.poll_once(false);
                if !items.is_empty() {
                    for item in &items {
                        notif_watcher.record_history(item.clone());
                    }
                    if let Ok(mut st) = shared.lock() {
                        st.notif_history = notif_watcher.history.clone();
                        st.pending_notifs.extend(items);
                    }
                    dirty = true;
                }
            }
        }

        // Weather initial fetch (2s after start) and every 30 min (off-thread so WinHTTP never stalls services!)
        if (!weather_boot_done && tick >= 14) || (tick > 0 && tick % 200 == 0) {
            let now = now_unix_ms();
            if !weather_boot_done || wt.should_refresh_weather(now) {
                weather_boot_done = true;
                wt.mark_weather_requested(now);
                spawn_weather_fetch(&data_dir, &shared, &weather_busy, hwnd_raw);
            }
        }

        if dirty {
            post_ui_wake(hwnd_raw);
        }

        tick = tick.wrapping_add(1);
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn spawn_weather_fetch(
    data_dir: &PathBuf,
    shared: &Arc<Mutex<ServiceSharedState>>,
    busy: &Arc<AtomicBool>,
    hwnd_raw: isize,
) {
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let dir = data_dir.clone();
    let sh = shared.clone();
    let busy_bg = busy.clone();
    let _ = std::thread::Builder::new()
        .name("island-weather".into())
        .spawn(move || {
            let mut store = WeatherTodoStore::load(&dir);
            let w = store.fetch_weather_blocking(now_unix_ms());
            if let Ok(mut st) = sh.lock() {
                st.weather = w;
            }
            busy_bg.store(false, Ordering::Release);
            post_ui_wake(hwnd_raw);
        });
}
