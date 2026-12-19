pub mod agent_pipe;
pub mod audio_hud;
pub mod file_index_svc;
pub mod hardware;
pub mod http;
pub mod launcher;
pub mod media;
pub mod nt_sampler;
pub mod ocr_obsidian;
pub mod ops_diag;
pub mod ops_guard;
pub mod ops_worker;
pub mod privacy;
pub mod services_mgr;
pub mod sfx;
pub mod shelf_share;
pub mod sqlite_notif;
pub mod startup_tasks;
pub mod svc_ipc;
pub mod td_ipc;
pub mod tg_uia;
pub mod tiling_wm;
pub mod toast_notify;
pub mod tray_panel;
pub mod wallpaper;
pub mod weather_todo;
pub mod workspace_ops;

use crate::notch_draw::{AgentApprovalView, LocalQrView, TrayIconView};
use crate::services::agent_pipe::{AgentDecision, AgentPipeEvent, AgentPipeServer};
use crate::services::audio_hud::{
    sample_app_audio_sessions, set_app_audio_volume_percent, toggle_app_audio_mute,
    AudioHudController,
};
use crate::services::hardware::HardwareMonitor;
use crate::services::launcher::{focus_or_launch_notification_app, launch_app};
use crate::services::media::MediaController;
use crate::services::ocr_obsidian::{
    append_obsidian_quick_note, capture_screen_region_bgra, recognize_bgra_with_winrt_ocr,
};
use crate::services::ops_guard::terminate_process_group;
use crate::services::ops_worker::OpsController;
use crate::services::privacy::{poll_privacy_consent, PrivacySnapshot};
use crate::services::shelf_share::{LocalShareServer, ShelfClipboardStore};
use crate::services::sqlite_notif::UniversalNotifWatcher;
use crate::services::td_ipc::{TdIpcClient, TdIpcEvent, TdStatusSnapshot};
use crate::services::tg_uia::{try_send_telegram_reply_uia, TelegramUiaScanner};
use crate::services::tray_panel::scan_real_tray_icons;
use crate::services::weather_todo::WeatherTodoStore;
use crate::services::workspace_ops::{
    create_virtual_desktop, detect_running_ai_agent_windows, poll_virtual_desktops,
    switch_virtual_desktop_delta,
};
use crate::system::{
    now_unix_ms, read_clipboard_image_png, read_clipboard_text, write_clipboard_image_from_png,
    write_clipboard_plain_text, write_clipboard_text,
};
use island_core::ops_opt::{
    compute_hw_poll_ticks, should_auto_trim, FileLockItem, OpsRuntimeStatus, PortConnItem,
    RollbackEntry, ServiceItem, StartupItem,
};
use island_core::state_machine::{DeviceAlertEvent, HudEvent, NotificationItem};
use island_core::{
    AgentRunState, AgentSessionItem, AppAudioSession, ClipboardEntry, HardwareSnapshot,
    MediaSnapshot, ShelfFileItem, TodoItem, VirtualDesktopSnapshot, WeatherSnapshot,
};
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
    SetHwSubTab(u8),
    ToggleAppAudioMute(String),
    SetAppAudioVolume {
        app_name: String,
        percent: i32,
    },
    SwitchVirtualDesktop(i32),
    SwitchVirtualDesktopTo(usize),
    CreateVirtualDesktop,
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
    RemoveNotifHistoryItem(NotificationItem),
    ClearNotifHistory,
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
    KillProcessGroup(String),
    CleanTempCache,
    RunScreenOcr {
        x_px: i32,
        y_px: i32,
        w_px: i32,
        h_px: i32,
    },
    SaveObsidianNote(String),
    StripClipboardToPlainText,
    RestoreClipboardEntry(usize),
    SetOpsWindowOpen(bool),
    UpdateOpsSettings {
        auto_trim_enabled: bool,
        threshold_pct: u8,
        cooldown_sec: u32,
    },
    TrimRamNow {
        automatic: bool,
    },
    RefreshOpsLists,
    ToggleStartupItem(String),
    ToggleServiceRun(String),
    CycleServiceStart(String),
    RestoreRollbackEntry(String),
    QueryFileLocks(String),
    RefreshPorts(String),
    CloseTcpPort {
        local_ip: String,
        local_port: u16,
        remote_ip: String,
        remote_port: u16,
    },
    InstallIslandService,
    UninstallIslandService,
    SetHiddenLowPower(bool),
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct PendingApproval {
    pub session_id: String,
    pub view: AgentApprovalView,
    pub started_ms: i64,
    pub responder: Arc<Mutex<Option<Sender<AgentDecision>>>>,
}

#[derive(Debug, Clone)]
pub enum PendingNotifEvent {
    Live(NotificationItem),
    UnreadSync {
        item: NotificationItem,
        unread_count: u32,
    },
    ChatRead(i64),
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
    pub ops_status: OpsRuntimeStatus,
    pub ops_startup_items: Vec<StartupItem>,
    pub ops_service_items: Vec<ServiceItem>,
    pub ops_file_locks: Vec<FileLockItem>,
    pub ops_lock_error: String,
    pub ops_ports: Vec<PortConnItem>,
    pub ops_rollback_entries: Vec<RollbackEntry>,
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
    pub agent_sessions: Vec<AgentSessionItem>,
    pub app_audio_sessions: Vec<AppAudioSession>,
    pub virtual_desktops: VirtualDesktopSnapshot,
    pub td_status: TdStatusSnapshot,
    // Chronological one-shot notification events consumed by UI thread in exact arrival order
    pub pending_notif_events: Vec<PendingNotifEvent>,
    pub pending_huds: Vec<HudEvent>,
    pub pending_alerts: Vec<DeviceAlertEvent>,
    pub pending_reply_errors: Vec<String>,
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
                let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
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
                if com_ok {
                    unsafe {
                        CoUninitialize();
                    }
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
    let mut ops = OpsController::load(&data_dir);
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
    let mut hw_sub_tab: u8 = 0; // 0=RAM, 1=Audio App, 2=AI Agents
    let mut pipe_agents: Vec<AgentSessionItem> = Vec::new();

    // Initial sync into shared state
    {
        let initial_hw = hw.poll_hardware(false);
        let initial_priv = poll_privacy_consent();
        let initial_vd = poll_virtual_desktops();
        let _ = notif_watcher.poll_once();
        if let Ok(mut st) = shared.lock() {
            st.volume_percent = audio_hud.volume_percent;
            st.volume_muted = audio_hud.volume_muted;
            st.brightness_percent = audio_hud.brightness_percent;
            st.mic_muted = audio_hud.mic_muted;
            st.hardware = initial_hw;
            st.ops_status = ops.status.clone();
            st.ops_rollback_entries = ops.rollback_entries();
            st.wifi_online = hw.wifi_online;
            st.privacy = initial_priv;
            st.virtual_desktops = initial_vd;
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
    let clean_temp_busy = Arc::new(AtomicBool::new(false));
    let ocr_busy = Arc::new(AtomicBool::new(false));
    let vd_busy = Arc::new(AtomicBool::new(false));
    let mut last_pushed_lyric = String::new();
    let mut last_tg_reply_text = String::new();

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
                        let h = hw.poll_hardware(hw_sub_tab == 0);
                        let vd = poll_virtual_desktops();
                        let app_audio = if hw_sub_tab == 1 {
                            sample_app_audio_sessions(5)
                        } else {
                            Vec::new()
                        };
                        let merged_agents = if hw_sub_tab == 2 {
                            merge_agent_sessions(&pipe_agents, detect_running_ai_agent_windows())
                        } else {
                            pipe_agents.clone()
                        };
                        if let Ok(mut st) = shared.lock() {
                            st.hardware = h;
                            st.virtual_desktops = vd;
                            st.brightness_percent = audio_hud.brightness_percent;
                            if hw_sub_tab == 1 {
                                st.app_audio_sessions = app_audio;
                            }
                            if hw_sub_tab == 2 {
                                st.agent_sessions = merged_agents;
                            }
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::SetHwSubTab(tab) => {
                    hw_sub_tab = tab.min(2);
                    if hw_panel_open {
                        let h = hw.poll_hardware(hw_sub_tab == 0);
                        let app_audio = if hw_sub_tab == 1 {
                            Some(sample_app_audio_sessions(5))
                        } else {
                            None
                        };
                        let agents = if hw_sub_tab == 2 {
                            Some(merge_agent_sessions(
                                &pipe_agents,
                                detect_running_ai_agent_windows(),
                            ))
                        } else {
                            None
                        };
                        if let Ok(mut st) = shared.lock() {
                            st.hardware = h;
                            if let Some(a) = app_audio {
                                st.app_audio_sessions = a;
                            }
                            if let Some(ag) = agents {
                                st.agent_sessions = ag;
                            }
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::ToggleAppAudioMute(app_name) => {
                    if toggle_app_audio_mute(&app_name) {
                        let sessions = sample_app_audio_sessions(5);
                        if let Ok(mut st) = shared.lock() {
                            st.app_audio_sessions = sessions;
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::SetAppAudioVolume { app_name, percent } => {
                    if set_app_audio_volume_percent(&app_name, percent) {
                        let sessions = sample_app_audio_sessions(5);
                        if let Ok(mut st) = shared.lock() {
                            st.app_audio_sessions = sessions;
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::SwitchVirtualDesktop(delta) => {
                    if delta != 0 {
                        spawn_virtual_desktop_op(
                            &shared,
                            &vd_busy,
                            hwnd_raw,
                            VdOp::Delta(delta),
                        );
                    }
                }
                ServiceCommand::SwitchVirtualDesktopTo(target_idx) => {
                    spawn_virtual_desktop_op(
                        &shared,
                        &vd_busy,
                        hwnd_raw,
                        VdOp::ToIndex(target_idx),
                    );
                }
                ServiceCommand::CreateVirtualDesktop => {
                    spawn_virtual_desktop_op(&shared, &vd_busy, hwnd_raw, VdOp::Create);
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
                ServiceCommand::RemoveNotifHistoryItem(item) => {
                    notif_watcher.remove_history_item(&item);
                    if let Ok(mut st) = shared.lock() {
                        st.notif_history = notif_watcher.history.clone();
                    }
                    dirty = true;
                }
                ServiceCommand::ClearNotifHistory => {
                    notif_watcher.clear_history();
                    if let Ok(mut st) = shared.lock() {
                        st.notif_history.clear();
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
                        let td_ready = td_client.as_ref().map(|t| t.is_ready()).unwrap_or(false);
                        let mut sent = false;
                        if is_tg && td_ready && (chat_id != 0 || !sender.trim().is_empty()) {
                            if let Some(td) = &td_client {
                                sent = td.send_text(chat_id, &sender, trimmed);
                                if sent {
                                    last_tg_reply_text = trimmed.to_string();
                                }
                            }
                            crate::log_info(&format!(
                                "QuickReply TDLib dispatch chat_id={} has_sender={} ok={}",
                                chat_id,
                                !sender.trim().is_empty(),
                                sent
                            ));
                        } else if is_tg {
                            crate::log_info(&format!(
                                "QuickReply TDLib skipped td_ready={} chat_id={}",
                                td_ready, chat_id
                            ));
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
                                let launched_appdata = std::env::var_os("APPDATA")
                                    .map(|a| {
                                        std::path::PathBuf::from(a)
                                            .join("Telegram Desktop")
                                            .join("Telegram.exe")
                                    })
                                    .filter(|p| p.is_file())
                                    .map(|p| launch_app(&p.to_string_lossy()))
                                    .unwrap_or(false);
                                if !launched_appdata {
                                    let _ = launch_app("Telegram.exe");
                                }
                            }
                            if is_tg {
                                let ts = now_unix_ms();
                                if let Ok(mut st) = shared.lock() {
                                    st.pending_alerts.push(DeviceAlertEvent {
                                        kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                                        title: "Balasan Disalin ke Clipboard".into(),
                                        subtitle: "Login Telegram di Pengaturan → Telegram untuk balas langsung".into(),
                                        battery_percent: None,
                                        accent_hex: "#38BDF8".into(),
                                        duration_seconds: 3.6,
                                        timestamp_ms: ts,
                                    });
                                }
                                dirty = true;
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
                        let ts = now_unix_ms();
                        let (next_state, next_summary) = if dec == AgentDecision::Deny {
                            (AgentRunState::Done, format!("Ditolak: {}", p.view.tool_name))
                        } else {
                            (AgentRunState::Running, p.view.tool_name.clone())
                        };
                        upsert_pipe_agent(
                            &mut pipe_agents,
                            p.session_id,
                            p.view.agent_name,
                            next_summary,
                            next_state,
                            ts,
                        );
                        let (any_active, headline) = summarize_pipe_agents(&pipe_agents);
                        let merged = if hw_panel_open && hw_sub_tab == 2 {
                            merge_agent_sessions(&pipe_agents, detect_running_ai_agent_windows())
                        } else {
                            pipe_agents.clone()
                        };
                        if let Ok(mut st) = shared.lock() {
                            st.is_agent_active = any_active;
                            st.agent_summary = headline;
                            st.agent_sessions = merged;
                        }
                    }
                    dirty = true;
                }
                ServiceCommand::KillProcessGroup(name) => {
                    let killed = terminate_process_group(&name);
                    let h = hw.poll_hardware(hw_panel_open);
                    let ts = now_unix_ms();
                    if let Ok(mut st) = shared.lock() {
                        st.hardware = h;
                        st.pending_alerts.push(DeviceAlertEvent {
                            kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                            title: if killed > 0 {
                                format!("Proses {} dihentikan", name)
                            } else {
                                format!("Gagal hentikan {}", name)
                            },
                            subtitle: if killed > 0 {
                                format!("{} instance ditutup · RAM dilegakan", killed)
                            } else {
                                "Proses sistem terlindungi atau butuh hak admin".into()
                            },
                            battery_percent: None,
                            accent_hex: if killed > 0 {
                                "#30D158".into()
                            } else {
                                "#FF9F0A".into()
                            },
                            duration_seconds: 3.2,
                            timestamp_ms: ts,
                        });
                    }
                    dirty = true;
                }
                ServiceCommand::CleanTempCache => {
                    spawn_clean_temp(&shared, &clean_temp_busy, hwnd_raw);
                }
                ServiceCommand::RunScreenOcr {
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                } => {
                    spawn_screen_ocr(&shared, &ocr_busy, hwnd_raw, x_px, y_px, w_px, h_px);
                }
                ServiceCommand::SaveObsidianNote(note_text) => {
                    let ts = now_unix_ms();
                    let alert = match append_obsidian_quick_note(&data_dir, &note_text) {
                        Ok((vault, path)) => {
                            let fname = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Quick-Notes.md");
                            DeviceAlertEvent {
                                kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                                title: format!("Tersimpan di {}", vault),
                                subtitle: format!("Inbox/{}", fname),
                                battery_percent: None,
                                accent_hex: "#BF5AF2".into(),
                                duration_seconds: 3.4,
                                timestamp_ms: ts,
                            }
                        }
                        Err(err) => DeviceAlertEvent {
                            kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                            title: "Obsidian Quick Note Gagal".into(),
                            subtitle: err,
                            battery_percent: None,
                            accent_hex: "#FF9F0A".into(),
                            duration_seconds: 3.2,
                            timestamp_ms: ts,
                        },
                    };
                    if let Ok(mut st) = shared.lock() {
                        st.pending_alerts.push(alert);
                    }
                    dirty = true;
                }
                ServiceCommand::StripClipboardToPlainText => {
                    let ts = now_unix_ms();
                    let alert = if let Some(raw) = read_clipboard_text() {
                        let plain = island_core::normalize_plain_text(&raw);
                        if !plain.is_empty() && write_clipboard_plain_text(&plain) {
                            let chars = plain.chars().count();
                            DeviceAlertEvent {
                                kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                                title: "Clipboard → Plain Text".into(),
                                subtitle: format!("{} karakter bersih siap Ctrl+V", chars),
                                battery_percent: None,
                                accent_hex: "#30D158".into(),
                                duration_seconds: 2.8,
                                timestamp_ms: ts,
                            }
                        } else {
                            DeviceAlertEvent {
                                kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                                title: "Clipboard Kosong".into(),
                                subtitle: "Tidak ada teks untuk dibersihkan".into(),
                                battery_percent: None,
                                accent_hex: "#FF9F0A".into(),
                                duration_seconds: 2.6,
                                timestamp_ms: ts,
                            }
                        }
                    } else {
                        DeviceAlertEvent {
                            kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                            title: "Bukan Teks".into(),
                            subtitle: "Isi clipboard saat ini bukan teks".into(),
                            battery_percent: None,
                            accent_hex: "#FF9F0A".into(),
                            duration_seconds: 2.6,
                            timestamp_ms: ts,
                        }
                    };
                    if let Ok(mut st) = shared.lock() {
                        st.pending_alerts.push(alert);
                    }
                    dirty = true;
                }
                ServiceCommand::RestoreClipboardEntry(idx) => {
                    if let Some(entry) = shelf.clipboard.get(idx).cloned() {
                        let ok = if entry.is_image {
                            entry
                                .image_path
                                .as_deref()
                                .map(|p| write_clipboard_image_from_png(std::path::Path::new(p)))
                                .unwrap_or(false)
                        } else {
                            write_clipboard_plain_text(&entry.text)
                        };
                        if ok {
                            last_clip_seq = unsafe { GetClipboardSequenceNumber() };
                            let ts = now_unix_ms();
                            if let Ok(mut st) = shared.lock() {
                                st.pending_alerts.push(DeviceAlertEvent {
                                    kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                                    title: if entry.is_image {
                                        "Gambar Disalin".into()
                                    } else {
                                        "Plain Text Disalin".into()
                                    },
                                    subtitle: entry.text.replace('\n', " ").chars().take(48).collect(),
                                    battery_percent: None,
                                    accent_hex: "#38BDF8".into(),
                                    duration_seconds: 2.4,
                                    timestamp_ms: ts,
                                });
                            }
                            dirty = true;
                        }
                    }
                }
                ServiceCommand::SetOpsWindowOpen(open) => {
                    ops.ops_win_open = open;
                    if open {
                        ops.refresh_lists();
                        let ports = ops.query_ports("");
                        let rb = ops.rollback_entries();
                        if let Ok(mut st) = shared.lock() {
                            st.ops_status = ops.status.clone();
                            st.ops_startup_items = ops.startup_items.clone();
                            st.ops_service_items = ops.service_items.clone();
                            st.ops_ports = ports;
                            st.ops_rollback_entries = rb;
                        }
                        dirty = true;
                    }
                }
                ServiceCommand::UpdateOpsSettings {
                    auto_trim_enabled,
                    threshold_pct,
                    cooldown_sec,
                } => {
                    ops.auto_trim_enabled = auto_trim_enabled;
                    ops.trim_threshold_pct = island_core::ops_opt::clamp_trim_threshold_pct(threshold_pct);
                    ops.trim_cooldown_sec = island_core::ops_opt::clamp_trim_cooldown_sec(cooldown_sec);
                }
                ServiceCommand::TrimRamNow { automatic } => {
                    let report = ops.run_trim(automatic);
                    let h = hw.poll_hardware(hw_panel_open && hw_sub_tab == 0);
                    let ts = report.timestamp_ms;
                    if let Ok(mut st) = shared.lock() {
                        st.hardware = h;
                        st.ops_status = ops.status.clone();
                        st.pending_alerts.push(DeviceAlertEvent {
                            kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                            title: format!("RAM Trim: {} MB dilegakan", report.freed_mb),
                            subtitle: format!(
                                "{} proses dirampingkan · skip {}",
                                report.processes_trimmed, report.processes_skipped
                            ),
                            battery_percent: None,
                            accent_hex: "#BF5AF2".into(),
                            duration_seconds: 3.2,
                            timestamp_ms: ts,
                        });
                    }
                    dirty = true;
                }
                ServiceCommand::RefreshOpsLists => {
                    ops.refresh_lists();
                    let rb = ops.rollback_entries();
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_startup_items = ops.startup_items.clone();
                        st.ops_service_items = ops.service_items.clone();
                        st.ops_rollback_entries = rb;
                    }
                    dirty = true;
                }
                ServiceCommand::ToggleStartupItem(id) => {
                    ops.toggle_startup(&id);
                    let rb = ops.rollback_entries();
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_startup_items = ops.startup_items.clone();
                        st.ops_rollback_entries = rb;
                    }
                    dirty = true;
                }
                ServiceCommand::ToggleServiceRun(name) => {
                    ops.toggle_service_run(&name);
                    let rb = ops.rollback_entries();
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_service_items = ops.service_items.clone();
                        st.ops_rollback_entries = rb;
                    }
                    dirty = true;
                }
                ServiceCommand::CycleServiceStart(name) => {
                    ops.cycle_service_start(&name);
                    let rb = ops.rollback_entries();
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_service_items = ops.service_items.clone();
                        st.ops_rollback_entries = rb;
                    }
                    dirty = true;
                }
                ServiceCommand::RestoreRollbackEntry(entry_id) => {
                    ops.restore_entry(&entry_id);
                    let rb = ops.rollback_entries();
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_startup_items = ops.startup_items.clone();
                        st.ops_service_items = ops.service_items.clone();
                        st.ops_rollback_entries = rb;
                    }
                    dirty = true;
                }
                ServiceCommand::QueryFileLocks(path) => {
                    let (locks, err) = ops.query_locks(&path);
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_file_locks = locks;
                        st.ops_lock_error = err;
                    }
                    dirty = true;
                }
                ServiceCommand::RefreshPorts(filter) => {
                    let ports = ops.query_ports(&filter);
                    if let Ok(mut st) = shared.lock() {
                        st.ops_ports = ports;
                    }
                    dirty = true;
                }
                ServiceCommand::CloseTcpPort {
                    local_ip,
                    local_port,
                    remote_ip,
                    remote_port,
                } => {
                    ops.close_tcp(local_ip, local_port, remote_ip, remote_port);
                    let ports = ops.query_ports("");
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                        st.ops_ports = ports;
                    }
                    dirty = true;
                }
                ServiceCommand::InstallIslandService => {
                    ops.trigger_svc_install(true);
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                    }
                    dirty = true;
                }
                ServiceCommand::UninstallIslandService => {
                    ops.trigger_svc_install(false);
                    if let Ok(mut st) = shared.lock() {
                        st.ops_status = ops.status.clone();
                    }
                    dirty = true;
                }
                ServiceCommand::SetHiddenLowPower(hidden) => {
                    ops.hidden_low_power = hidden;
                }
            }
        }

        // 2. Drain Agent Named Pipe events (Multi-Session Hub)
        while let Ok(ev) = pipe_rx.try_recv() {
            let ts = now_unix_ms();
            match ev {
                AgentPipeEvent::Activity {
                    session_id,
                    agent_name,
                    is_active,
                    summary,
                } => {
                    upsert_pipe_agent(
                        &mut pipe_agents,
                        session_id,
                        agent_name,
                        summary,
                        if is_active {
                            AgentRunState::Running
                        } else {
                            AgentRunState::Done
                        },
                        ts,
                    );
                    let (any_active, headline) = summarize_pipe_agents(&pipe_agents);
                    let merged = if hw_panel_open && hw_sub_tab == 2 {
                        merge_agent_sessions(&pipe_agents, detect_running_ai_agent_windows())
                    } else {
                        pipe_agents.clone()
                    };
                    if let Ok(mut st) = shared.lock() {
                        st.is_agent_active = any_active;
                        st.agent_summary = headline;
                        st.agent_sessions = merged;
                    }
                    dirty = true;
                }
                AgentPipeEvent::ApprovalRequest {
                    session_id,
                    view,
                    started_ms,
                    responder,
                } => {
                    upsert_pipe_agent(
                        &mut pipe_agents,
                        session_id.clone(),
                        view.agent_name.clone(),
                        format!("Izin: {}", view.tool_name),
                        AgentRunState::WaitingApproval,
                        started_ms,
                    );
                    let (_, headline) = summarize_pipe_agents(&pipe_agents);
                    let merged = if hw_panel_open && hw_sub_tab == 2 {
                        merge_agent_sessions(&pipe_agents, detect_running_ai_agent_windows())
                    } else {
                        pipe_agents.clone()
                    };
                    if let Ok(mut st) = shared.lock() {
                        st.is_agent_active = true;
                        st.agent_summary = headline;
                        st.agent_sessions = merged;
                        st.active_approval = Some(PendingApproval {
                            session_id,
                            view,
                            started_ms,
                            responder,
                        });
                    }
                    dirty = true;
                }
                AgentPipeEvent::ApprovalExpired {
                    session_id,
                    started_ms,
                } => {
                    if let Some(existing) = pipe_agents.iter_mut().find(|a| a.id == session_id) {
                        if existing.state == AgentRunState::WaitingApproval {
                            existing.state = AgentRunState::Done;
                            existing.summary = "Timeout izin".into();
                            existing.updated_ms = ts;
                        }
                    }
                    let (any_active, headline) = summarize_pipe_agents(&pipe_agents);
                    let merged = if hw_panel_open && hw_sub_tab == 2 {
                        merge_agent_sessions(&pipe_agents, detect_running_ai_agent_windows())
                    } else {
                        pipe_agents.clone()
                    };
                    if let Ok(mut st) = shared.lock() {
                        if st
                            .active_approval
                            .as_ref()
                            .map(|p| p.session_id == session_id && p.started_ms == started_ms)
                            .unwrap_or(false)
                        {
                            st.active_approval = None;
                        }
                        st.is_agent_active = any_active;
                        st.agent_summary = headline;
                        st.agent_sessions = merged;
                    }
                    dirty = true;
                }
            }
        }

        // 2b. Drain TDLib helper IPC events
        while let Ok(ev) = td_rx.try_recv() {
            match ev {
                TdIpcEvent::Status(snap) => {
                    let changed = shared
                        .lock()
                        .ok()
                        .map(|st| st.td_status.state != snap.state || st.td_status.ready != snap.ready)
                        .unwrap_or(true);
                    if changed {
                        crate::log_info(&format!(
                            "TDLib status state={} ready={}",
                            snap.state, snap.ready
                        ));
                    }
                    if let Ok(mut st) = shared.lock() {
                        st.td_status = snap;
                    }
                    dirty = true;
                }
                TdIpcEvent::Message(item) => {
                    crate::log_info(&format!(
                        "TDLib live msg chat_id={} id={}",
                        item.chat_id, item.id
                    ));
                    notif_watcher.record_history(item.clone());
                    if let Ok(mut st) = shared.lock() {
                        st.notif_history = notif_watcher.history.clone();
                        st.pending_notif_events.push(PendingNotifEvent::Live(item));
                    }
                    dirty = true;
                }
                TdIpcEvent::UnreadSync { item, unread_count } => {
                    notif_watcher.record_history(item.clone());
                    if let Ok(mut st) = shared.lock() {
                        st.notif_history = notif_watcher.history.clone();
                        st.pending_notif_events.push(PendingNotifEvent::UnreadSync {
                            item,
                            unread_count,
                        });
                    }
                    dirty = true;
                }
                TdIpcEvent::ChatRead { chat_id } => {
                    if let Ok(mut st) = shared.lock() {
                        st.pending_notif_events.push(PendingNotifEvent::ChatRead(chat_id));
                    }
                    dirty = true;
                }
                TdIpcEvent::Diag(msg) => {
                    crate::log_info(&msg);
                }
                TdIpcEvent::SendResult { chat_id, ok, error } => {
                    if ok {
                        last_tg_reply_text.clear();
                    } else {
                        crate::log_err(&format!(
                            "QuickReply TDLib failed chat_id={} err={}",
                            chat_id, error
                        ));
                        // Preserve user's reply text on clipboard so nothing is ever lost on send error
                        if !last_tg_reply_text.is_empty() {
                            let _ = write_clipboard_text(&last_tg_reply_text);
                            last_tg_reply_text.clear();
                        }
                        let sub = if error.trim().is_empty() {
                            "Cek status login Telegram di Pengaturan".into()
                        } else {
                            error
                        };
                        if let Ok(mut st) = shared.lock() {
                            st.pending_reply_errors.push(sub);
                        }
                        dirty = true;
                    }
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
                if let Some(txt) = read_clipboard_text() {
                    last_clip_seq = seq;
                    if shelf.record_clipboard_text(&txt) {
                        if let Ok(mut st) = shared.lock() {
                            st.clipboard_items = shelf.clipboard.clone();
                        }
                        dirty = true;
                    }
                } else if let Some((w, h, png)) = read_clipboard_image_png() {
                    last_clip_seq = seq;
                    if shelf.record_clipboard_image(w, h, &png) {
                        if let Ok(mut st) = shared.lock() {
                            st.clipboard_items = shelf.clipboard.clone();
                        }
                        dirty = true;
                    }
                } else if unsafe {
                    windows::Win32::System::DataExchange::IsClipboardFormatAvailable(13).is_err()
                        && windows::Win32::System::DataExchange::IsClipboardFormatAvailable(8)
                            .is_err()
                } {
                    // Non-text/non-DIB clipboard update (e.g. file drop list): advance seq cleanly
                    last_clip_seq = seq;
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
                    st.pending_notif_events
                        .extend(arrived.into_iter().map(PendingNotifEvent::Live));
                    dirty = true;
                }
            }
        }

        // Privacy Consent + Power/BT/VPN alerts + Virtual Desktops (~2.4s)
        if tick % 16 == 0 {
            let priv_snap = poll_privacy_consent();
            let alerts = hw.poll_device_alerts();
            let vpn_snap = hw.snapshot.vpn.clone();
            let vd_snap = poll_virtual_desktops();

            if let Ok(mut st) = shared.lock() {
                if st.privacy != priv_snap {
                    st.privacy = priv_snap;
                    dirty = true;
                }
                if st.hardware.vpn != vpn_snap {
                    st.hardware.vpn = vpn_snap;
                    dirty = true;
                }
                if st.virtual_desktops != vd_snap {
                    st.virtual_desktops = vd_snap;
                    dirty = true;
                }
                if !alerts.is_empty() {
                    st.pending_alerts.extend(alerts);
                    dirty = true;
                }
            }
        }

        // Dynamic hardware poll cadence (1.5s active UI, 3s nearing auto-trim threshold, 6s idle, 12s hidden)
        let hw_interval = compute_hw_poll_ticks(
            hw_panel_open,
            ops.ops_win_open,
            ops.auto_trim_enabled,
            hw.snapshot.ram_percent(),
            ops.trim_threshold_pct,
            ops.hidden_low_power,
        );
        ops.status.poll_interval_ms = hw_interval * 150;
        if tick % hw_interval == 0 {
            let snap = hw.poll_hardware(hw_panel_open && hw_sub_tab == 0);
            let now_ms = now_unix_ms();
            let auto_trim_report = if !benchmark_mode
                && should_auto_trim(
                    snap.ram_percent(),
                    ops.trim_threshold_pct,
                    ops.auto_trim_enabled,
                    now_ms,
                    ops.last_auto_trim_ms,
                    ops.trim_cooldown_sec,
                )
            {
                Some(ops.run_trim(true))
            } else {
                None
            };
            let app_audio = if hw_panel_open && hw_sub_tab == 1 {
                Some(sample_app_audio_sessions(5))
            } else {
                None
            };
            let agents = if hw_panel_open && hw_sub_tab == 2 {
                Some(merge_agent_sessions(
                    &pipe_agents,
                    detect_running_ai_agent_windows(),
                ))
            } else {
                None
            };
            let vpn_changed = shared
                .lock()
                .ok()
                .map(|st| st.hardware.vpn != snap.vpn)
                .unwrap_or(false);
            if let Ok(mut st) = shared.lock() {
                st.hardware = snap;
                st.ops_status = ops.status.clone();
                st.wifi_online = hw.wifi_online;
                if let Some(ref report) = auto_trim_report {
                    st.pending_alerts.push(DeviceAlertEvent {
                        kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                        title: format!("Auto-Trim: {} MB dilegakan", report.freed_mb),
                        subtitle: format!(
                            "RAM melewati {}% · {} proses dirampingkan",
                            ops.trim_threshold_pct, report.processes_trimmed
                        ),
                        battery_percent: None,
                        accent_hex: "#BF5AF2".into(),
                        duration_seconds: 3.4,
                        timestamp_ms: report.timestamp_ms,
                    });
                }
                if let Some(a) = app_audio {
                    st.app_audio_sessions = a;
                }
                if let Some(ag) = agents {
                    st.agent_sessions = ag;
                }
            }
            if hw_panel_open || ops.ops_win_open || vpn_changed || auto_trim_report.is_some() {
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
                        st.pending_notif_events
                            .extend(items.into_iter().map(PendingNotifEvent::Live));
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

fn spawn_clean_temp(
    shared: &Arc<Mutex<ServiceSharedState>>,
    busy: &Arc<AtomicBool>,
    hwnd_raw: isize,
) {
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let sh = shared.clone();
    let busy_bg = busy.clone();
    let _ = std::thread::Builder::new()
        .name("island-clean-temp".into())
        .spawn(move || {
            let (removed, freed) = crate::services::ops_guard::clean_user_temp_dir();
            let (disk_free_gb, disk_total_gb) = crate::services::ops_guard::poll_system_disk_gb();
            let freed_mb = freed as f64 / (1024.0 * 1024.0);
            let ts = now_unix_ms();
            if let Ok(mut st) = sh.lock() {
                if disk_total_gb > 0.1 {
                    st.hardware.disk_free_gb = disk_free_gb;
                    st.hardware.disk_total_gb = disk_total_gb;
                }
                st.pending_alerts.push(DeviceAlertEvent {
                    kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                    title: "Cache Temp Dibersihkan".into(),
                    subtitle: format!(
                        "{} item dihapus · {:.1} MB lega (C: {:.1} GB)",
                        removed, freed_mb, disk_free_gb
                    ),
                    battery_percent: None,
                    accent_hex: "#30D158".into(),
                    duration_seconds: 3.8,
                    timestamp_ms: ts,
                });
            }
            busy_bg.store(false, Ordering::Release);
            post_ui_wake(hwnd_raw);
        });
}

fn spawn_screen_ocr(
    shared: &Arc<Mutex<ServiceSharedState>>,
    busy: &Arc<AtomicBool>,
    hwnd_raw: isize,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
) {
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let sh = shared.clone();
    let busy_bg = busy.clone();
    if std::thread::Builder::new()
        .name("island-ocr".into())
        .spawn(move || {
            let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let ts = now_unix_ms();
            let alert = match capture_screen_region_bgra(x_px, y_px, w_px, h_px) {
                Some((w, h, bgra)) => match recognize_bgra_with_winrt_ocr(w, h, &bgra) {
                    Ok(txt) if !txt.trim().is_empty() => {
                        let _ = write_clipboard_plain_text(&txt);
                        let lines = txt.lines().count();
                        let preview: String = txt.replace('\n', " ").chars().take(52).collect();
                        DeviceAlertEvent {
                            kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                            title: format!("OCR Tersalin ({} baris)", lines),
                            subtitle: preview,
                            battery_percent: None,
                            accent_hex: "#30D158".into(),
                            duration_seconds: 4.0,
                            timestamp_ms: ts,
                        }
                    }
                    Ok(_) => DeviceAlertEvent {
                        kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                        title: "OCR: Teks Tidak Terdeteksi".into(),
                        subtitle: "Pilih area lebih besar atau kontras lebih jelas".into(),
                        battery_percent: None,
                        accent_hex: "#FF9F0A".into(),
                        duration_seconds: 3.2,
                        timestamp_ms: ts,
                    },
                    Err(e) => DeviceAlertEvent {
                        kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                        title: "Screen OCR Gagal".into(),
                        subtitle: e,
                        battery_percent: None,
                        accent_hex: "#FF453A".into(),
                        duration_seconds: 3.6,
                        timestamp_ms: ts,
                    },
                },
                None => DeviceAlertEvent {
                    kind: island_core::state_machine::DeviceAlertKind::SystemGuard,
                    title: "Area OCR Terlalu Kecil".into(),
                    subtitle: "Tarik kotak minimal 8×8 piksel di sekitar teks".into(),
                    battery_percent: None,
                    accent_hex: "#FF9F0A".into(),
                    duration_seconds: 2.8,
                    timestamp_ms: ts,
                },
            };
            if let Ok(mut st) = sh.lock() {
                st.pending_alerts.push(alert);
            }
            busy_bg.store(false, Ordering::Release);
            post_ui_wake(hwnd_raw);
            if com_ok {
                unsafe {
                    CoUninitialize();
                }
            }
        })
        .is_err()
    {
        busy.store(false, Ordering::Release);
    }
}

fn upsert_pipe_agent(
    list: &mut Vec<AgentSessionItem>,
    session_id: String,
    agent_name: String,
    summary: String,
    state: AgentRunState,
    now_ms: i64,
) {
    if let Some(existing) = list.iter_mut().find(|a| a.id == session_id) {
        existing.name = agent_name;
        existing.summary = summary;
        existing.state = state;
        existing.updated_ms = now_ms;
    } else {
        list.insert(
            0,
            AgentSessionItem {
                id: session_id,
                name: agent_name,
                summary,
                state,
                hwnd: 0,
                updated_ms: now_ms,
            },
        );
    }
    list.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
    list.truncate(8);
}

fn summarize_pipe_agents(list: &[AgentSessionItem]) -> (bool, String) {
    let active: Vec<&AgentSessionItem> = list
        .iter()
        .filter(|a| matches!(a.state, AgentRunState::Running | AgentRunState::WaitingApproval))
        .collect();
    if active.is_empty() {
        return (false, String::new());
    }
    let lead = active[0];
    let headline = if active.len() > 1 {
        if lead.summary.is_empty() {
            format!("{} Agents aktif · {}", active.len(), lead.name)
        } else {
            format!("{} Agents · {}", active.len(), lead.summary)
        }
    } else if lead.summary.is_empty() {
        lead.name.clone()
    } else {
        format!("{} · {}", lead.name, lead.summary)
    };
    (true, headline)
}

fn merge_agent_sessions(
    pipe_agents: &[AgentSessionItem],
    win_agents: Vec<AgentSessionItem>,
) -> Vec<AgentSessionItem> {
    let mut out = pipe_agents.to_vec();
    for w in win_agents {
        if let Some(existing) = out
            .iter_mut()
            .find(|a| a.hwnd == 0 && a.name.eq_ignore_ascii_case(&w.name))
        {
            existing.hwnd = w.hwnd;
            if existing.summary.is_empty() {
                existing.summary = w.summary;
            }
        } else if !out.iter().any(|a| a.hwnd == w.hwnd && w.hwnd != 0) {
            out.push(w);
        }
    }
    out.sort_by(|a, b| {
        let rank = |s: AgentRunState| match s {
            AgentRunState::WaitingApproval => 0,
            AgentRunState::Running => 1,
            AgentRunState::Done => 2,
            AgentRunState::Idle => 3,
        };
        rank(a.state)
            .cmp(&rank(b.state))
            .then_with(|| b.updated_ms.cmp(&a.updated_ms))
    });
    out.truncate(8);
    out
}

#[derive(Clone, Copy)]
enum VdOp {
    Delta(i32),
    ToIndex(usize),
    Create,
}

fn spawn_virtual_desktop_op(
    shared: &Arc<Mutex<ServiceSharedState>>,
    busy: &Arc<AtomicBool>,
    hwnd_raw: isize,
    op: VdOp,
) {
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let sh = shared.clone();
    let b = busy.clone();
    if std::thread::Builder::new()
        .name("island-vd-switch".into())
        .spawn(move || {
            let cur = poll_virtual_desktops();
            let wait_ms = match op {
                VdOp::Delta(delta) => {
                    let target = (cur.current_idx as i32 + delta)
                        .clamp(0, cur.count.saturating_sub(1) as i32);
                    let clamped_delta = target - cur.current_idx as i32;
                    if clamped_delta != 0 {
                        switch_virtual_desktop_delta(clamped_delta);
                        90
                    } else {
                        0
                    }
                }
                VdOp::ToIndex(target_idx) => {
                    let target = target_idx.min(cur.count.saturating_sub(1)) as i32;
                    let delta = target - cur.current_idx as i32;
                    if delta != 0 {
                        switch_virtual_desktop_delta(delta);
                        90
                    } else {
                        0
                    }
                }
                VdOp::Create => {
                    create_virtual_desktop();
                    130
                }
            };
            if wait_ms > 0 {
                std::thread::sleep(Duration::from_millis(wait_ms));
            }
            let vd = poll_virtual_desktops();
            if let Ok(mut st) = sh.lock() {
                st.virtual_desktops = vd;
            }
            post_ui_wake(hwnd_raw);
            b.store(false, Ordering::Release);
        })
        .is_err()
    {
        busy.store(false, Ordering::Release);
    }
}
