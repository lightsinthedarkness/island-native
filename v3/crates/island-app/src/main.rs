#![windows_subsystem = "windows"]

mod desktop_anim;
mod desktop_notes;
mod desktop_widget;
mod dock;
mod launcher_ui;
mod lock_screen;
mod ocr_overlay;
mod ops_ui;
mod render_test;
mod settings_ui;
mod smoke_test;
mod snap_overlay;

use desktop_anim::DesktopAnimHost;
use desktop_notes::{DesktopNotesAction, DesktopNotesHost};
use desktop_widget::{DesktopWidgetAction, DesktopWidgetHost};
use dock::{DockAction, DockController};
use launcher_ui::{LauncherAction, LauncherWindowHost};
use lock_screen::{LockScreenAction, LockScreenController};
use ocr_overlay::OcrOverlayHost;
use ops_ui::{OpsDataBundle, OpsManagerWindowHost, OpsWindowEvent};
use settings_ui::{
    SettingsWindowEvent, SettingsWindowHost, TgLoginWindowEvent, TgLoginWindowHost,
};
use snap_overlay::SnapPreviewOverlay;

use island_core::bot::BotCompanionState;
use island_core::command_palette::{evaluate_commands, CommandKind, DockAppItem as CmdDockApp};
use island_core::file_index::{FrecencyKind, FrecencyStore};
use island_core::geometry::{
    compute_notch_top_y, effective_auto_tuck_pill, is_point_inside_island,
    should_auto_tuck_on_cursor_away, should_wake_from_top_edge,
};
use island_core::launcher_index::{IndexedApp, IndexedWindow};
use island_core::parsers::{compute_seek_position_sec, create_wellness_reminder};
use island_core::settings::AppSettings;
use island_core::spring::{AnimatedNotchGeometry, NotchSpring};
use island_core::state_machine::{DynamicIslandStateMachine, IslandSurface, NotificationItem};
use island_core::theme::CustomTheme;
use island_core::tiling::TileLayout;
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::notch_draw::{draw_notch_frame, NotchHitMap, NotchViewState};
use island_win::services::agent_pipe::AgentDecision;
use island_win::services::file_index_svc::{reveal_path_in_file_manager, FileIndexHandle};
use island_win::services::http::url_encode;
use island_win::services::launcher::{
    enumerate_visible_windows, focus_hwnd, focus_or_launch_notification_app, launch_app,
    open_shell_uri, set_startup_enabled, snapshot_dock_apps,
};
use island_win::services::ops_guard::{launch_remote_target, scan_remote_targets};
use island_win::services::sfx::{play_alert_chime, play_click};
use island_win::services::shelf_share::pick_file_dialog;
use island_win::services::td_ipc::{
    import_tdjson_bundle, pick_tdjson_dll_dialog, tdlib_install_dir, TdStatusSnapshot,
};
use island_win::services::tiling_wm::TilingManager;
use island_win::services::toast_notify::spawn_native_windows_toast;
use island_win::services::tray_panel::{activate_tray_entry, show_tray_tile_context_menu};
use island_win::services::wallpaper::{
    apply_atelier_wallpaper, execute_power_action, get_active_wallpaper_path,
    pick_color_under_cursor_hex, pick_wallpaper_image_dialog, prepare_custom_wallpaper_png,
    run_shell_command, scan_start_menu_apps, set_desktop_icons_hidden, set_keep_awake,
    set_windows_lockscreen_wallpaper, set_windows_wallpaper, stylize_ghibli_painterly_png,
    toggle_foreground_always_on_top, WallpaperAccentWatcher,
};
use island_win::services::workspace_ops::{
    apply_snap_zone_to_hwnd, focus_agent_session_window, get_monitor_work_rect_for_point,
    is_snappable_user_window,
};
use island_win::services::{PendingNotifEvent, ServiceCommand, ServiceRuntime, WM_SERVICE_UPDATE};
use island_win::system::{
    activate_window_for_typing, ensure_window_topmost, get_cursor_pos_px, get_local_date_ymd,
    get_local_time_hhmm, get_power_snapshot, get_primary_screen_info, get_system_idle_seconds,
    get_window_dpi_scale, init_ui_thread_environment, is_foreground_fullscreen,
    is_left_mouse_button_down, is_v2_running, is_window_demoted_or_occluded, now_unix_ms,
    read_clipboard_text, set_window_click_through, set_window_no_activate, show_warning_box,
    to_wide, write_clipboard_text, SingleInstanceGuard,
};
use island_win::taskbar::TaskbarManager;
use island_win::tray::{
    AppTrayIcon, CMD_LOCK_SCREEN, CMD_OPEN_SETTINGS, CMD_PREVIEW_LOGIN_INTRO, CMD_QUIT,
    CMD_TEST_BURST, CMD_TEST_CHAT, CMD_TEST_GENERAL, CMD_TOGGLE_NOTCH, CMD_TOGGLE_TASKBAR,
    WM_TRAY_ICON,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_SHIFT, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessagePos, GetMessageW, GetWindowLongPtrW, IsWindowVisible, KillTimer, LoadCursorW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetTimer, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, CREATESTRUCTW, GWLP_USERDATA, IDC_ARROW, MA_ACTIVATE, MA_NOACTIVATE, MSG,
    SW_HIDE, SW_SHOWNOACTIVATE, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_CREATE,
    WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_ENDSESSION, WM_HOTKEY, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_MOVE, WM_NCCALCSIZE,
    WM_NCCREATE, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SHOWWINDOW, WM_SIZE, WM_STYLECHANGED,
    WM_STYLECHANGING, WM_TIMER, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WM_WTSSESSION_CHANGE,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WTS_SESSION_LOGON, WTS_SESSION_UNLOCK,
};

const CANVAS_W_DIP: u32 = 540;
const CANVAS_H_DIP: u32 = 392;

const TIMER_LOGIC_ID: usize = 1;
const TIMER_ANIM_ID: usize = 2;

const HK_TOGGLE_TASKBAR: i32 = 9001;
const HK_QUIT: i32 = 9003;
const HK_COMMAND_BAR: i32 = 9004;
const HK_ATELIER_LENS: i32 = 9005;
const HK_TILE_TOGGLE: i32 = 9006;
const HK_TILE_CYCLE: i32 = 9007;
const HK_TILE_FLOAT: i32 = 9008;
const HK_TILE_SWAP_PREV: i32 = 9009;
const HK_TILE_SWAP_NEXT: i32 = 9010;
const HK_PIN_TOP: i32 = 9011;
const HK_KEEP_AWAKE: i32 = 9012;
const HK_COLOR_PICK: i32 = 9013;
const HK_LOCK_SCREEN: i32 = 9014;
const HK_SCREEN_OCR: i32 = 9015;

const WM_ACTIVATE_FOR_TYPING: u32 = WM_APP + 21;
const WM_CLI_COMMAND: u32 = WM_APP + 88;
const CLI_TILE_TOGGLE: usize = 1;
const CLI_TILE_BSP: usize = 2;
const CLI_TILE_TALL: usize = 3;
const CLI_TILE_GRID: usize = 4;
const CLI_TILE_MONOCLE: usize = 5;
const CLI_WIDGETS_TOGGLE: usize = 6;
const CLI_SYNC_ACCENT: usize = 7;
const CLI_CYCLE_THEME: usize = 8;
const CLI_LAUNCHER: usize = 9;
const CLI_QUIT: usize = 10;
const CLI_PIN_TOP: usize = 11;
const CLI_AWAKE: usize = 12;
const CLI_COLOR_PICK: usize = 13;
const CLI_LOCK_SCREEN: usize = 14;
const CLI_LOGIN_INTRO: usize = 15;
const CLI_LANG_ID: usize = 16;
const CLI_LANG_EN: usize = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveField {
    None,
    Reply,
    Command,
    Todo,
    ClipSearch,
}

struct AppState {
    hwnd: HWND,
    benchmark_mode: bool,
    enable_tdlib: bool,
    data_dir: PathBuf,
    settings: AppSettings,
    settings_path: PathBuf,
    d2d: D2dContext,
    surface: LayeredSurface,
    taskbar: TaskbarManager,
    tray: Option<AppTrayIcon>,
    services: Option<ServiceRuntime>,
    dock: Option<DockController>,
    desktop_widget: Option<DesktopWidgetHost>,
    desktop_notes: Option<DesktopNotesHost>,
    desktop_anim: Option<DesktopAnimHost>,
    lock_screen: LockScreenController,
    launcher_win: Option<LauncherWindowHost>,
    ocr_overlay: Option<OcrOverlayHost>,
    pending_ocr_rect: Option<((i32, i32, i32, i32), i64)>,
    snap_overlay: Option<SnapPreviewOverlay>,
    drag_track_hwnd: isize,
    drag_start_rect: Option<(i32, i32, i32, i32)>,
    drag_started_zoomed: bool,
    drag_confirmed_move: bool,
    drag_active_zone: Option<island_core::SnapZoneKind>,
    drag_active_work: Option<island_core::ScreenRectI>,
    settings_win: Option<SettingsWindowHost>,
    ops_win: Option<OpsManagerWindowHost>,
    ops_status: island_core::ops_opt::OpsRuntimeStatus,
    ops_startup_items: Vec<island_core::ops_opt::StartupItem>,
    ops_service_items: Vec<island_core::ops_opt::ServiceItem>,
    ops_file_locks: Vec<island_core::ops_opt::FileLockItem>,
    ops_lock_error: String,
    ops_ports: Vec<island_core::ops_opt::PortConnItem>,
    ops_rollback_entries: Vec<island_core::ops_opt::RollbackEntry>,
    tg_login_win: Option<TgLoginWindowHost>,
    tiling: TilingManager,
    wallpaper_watcher: WallpaperAccentWatcher,
    themes: Vec<CustomTheme>,
    launcher_apps_cache: Vec<IndexedApp>,
    file_index: FileIndexHandle,
    frecency: FrecencyStore,
    frecency_save_gen: std::sync::Arc<std::sync::atomic::AtomicU64>,
    frecency_save_lock: std::sync::Arc<std::sync::Mutex<()>>,
    last_file_index_ms: i64,
    last_wallpaper_check_ms: i64,
    last_tiling_tick_ms: i64,
    keep_awake_active: bool,
    td_status: TdStatusSnapshot,
    wifi_online: bool,
    sm: DynamicIslandStateMachine,
    geom: AnimatedNotchGeometry,
    bot_companion: BotCompanionState,
    view: NotchViewState,
    hits: NotchHitMap,
    win_left_dip: f64,
    dpi_scale: f32,
    anim_timer_running: bool,
    click_through_active: bool,
    visible_on_screen: bool,
    modal_open: bool,
    fullscreen_hidden: bool,
    dirty: bool,
    start_instant: Instant,
    last_anim_instant: Instant,
    last_slow_tick_ms: i64,
    last_zorder_check_ms: i64,
    last_focus_tick_ms: i64,
    last_clock: String,
    last_fft_needed: bool,
    last_hw_open: bool,
    confirm_kill_until_ms: i64,
    approval_started_ms: i64,
    last_login_intro_ms: i64,
    idle_lock_triggered: bool,
    cmd_apps_cache: Vec<CmdDockApp>,
    active_reply_conv: Option<(String, String, i64)>,
    wp_apply_gen: Arc<AtomicU64>,
    pending_wp_pick: Option<mpsc::Receiver<Option<Result<(String, String), ()>>>>,
    pending_td_dll_pick: Option<mpsc::Receiver<Option<Result<usize, String>>>>,
}

impl AppState {
    fn sync_target_shape(&mut self) {
        // Defensively blur hidden inline inputs when leaving their owning surface
        let surf = self.sm.current_surface;
        if (self.view.clip_search_input.focused
            && (surf != IslandSurface::ShelfPanel || !self.view.shelf_show_clipboard))
            || (self.view.todo_input.focused && surf != IslandSurface::CalendarPanel)
            || (self.view.cmd_input.focused && surf != IslandSurface::CommandBar)
            || (self.view.reply_input.focused && surf != IslandSurface::NotifExpanded)
        {
            self.set_active_field(ActiveField::None);
        }
        let shape = self.sm.compute_shape(&self.settings);
        self.geom.set_target(
            shape.width,
            shape.height,
            shape.radius,
            self.sm.last_spring,
            false,
        );
        self.dirty = true;
        if self.visible_on_screen && surf != IslandSurface::Tucked && !self.is_modal_active() {
            ensure_window_topmost(self.hwnd);
        }
        self.ensure_anim_timer();
        self.sync_service_hints();
    }

    fn sync_service_hints(&mut self) {
        let lock_open = self.lock_screen.is_open();
        let fft_needed = self.settings.audio_fft_enabled
            && self.view.is_music_playing
            && (lock_open
                || matches!(
                    self.sm.current_surface,
                    IslandSurface::MediaPill | IslandSurface::MediaPanel | IslandSurface::HoverPeek
                ));
        let hw_open = self.sm.current_surface == IslandSurface::HardwarePanel;
        if let Some(svc) = &self.services {
            if fft_needed != self.last_fft_needed {
                self.last_fft_needed = fft_needed;
                svc.send(ServiceCommand::SetFftNeeded(fft_needed));
            }
            if hw_open != self.last_hw_open {
                self.last_hw_open = hw_open;
                svc.send(ServiceCommand::SetHardwarePanelOpen(hw_open));
            }
        }
    }

    fn ensure_anim_timer(&mut self) {
        let dock_anim = self.dock.as_ref().map(|d| d.is_animating()).unwrap_or(false);
        if (self.geom.is_animating() || dock_anim) && !self.anim_timer_running {
            unsafe {
                SetTimer(self.hwnd, TIMER_ANIM_ID, 16, None);
            }
            self.anim_timer_running = true;
            self.last_anim_instant = Instant::now();
        }
    }

    fn stop_anim_timer_if_settled(&mut self) {
        let dock_anim = self.dock.as_ref().map(|d| d.is_animating()).unwrap_or(false);
        if !self.geom.is_animating() && !dock_anim && self.anim_timer_running {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ANIM_ID);
            }
            self.anim_timer_running = false;
        }
    }

    fn pull_service_state(&mut self) {
        let Some(svc) = &self.services else {
            return;
        };
        let now_ms = now_unix_ms();
        let (
            pending_notif_events,
            pending_huds,
            pending_alerts,
            pending_reply_errors,
        ) = {
            let Ok(mut st) = svc.shared.lock() else {
                return;
            };
            self.view.media = st.media.clone();
            self.view.is_music_playing = st.media.is_playing;
            self.view.media_accent_hex = st.media_accent_hex.clone();
            self.view.current_lyric = st.current_lyric.clone();
            self.view.fft_bands = st.fft_bands;
            self.view.audio_energy = st.audio_energy;
            self.view.volume_percent = st.volume_percent;
            self.view.volume_muted = st.volume_muted;
            self.view.brightness_percent = st.brightness_percent;
            self.view.is_mic_muted = st.mic_muted;
            self.view.is_mic_active = st.privacy.is_mic_active;
            self.view.is_cam_active = st.privacy.is_cam_active;
            self.view.hardware = st.hardware.clone();
            self.ops_status = st.ops_status.clone();
            self.view.ops_svc_running = self.ops_status.svc_running;
            self.ops_startup_items = st.ops_startup_items.clone();
            self.ops_service_items = st.ops_service_items.clone();
            self.ops_file_locks = st.ops_file_locks.clone();
            self.ops_lock_error = st.ops_lock_error.clone();
            self.ops_ports = st.ops_ports.clone();
            self.ops_rollback_entries = st.ops_rollback_entries.clone();
            self.wifi_online = st.wifi_online;
            self.view.weather = st.weather.clone();
            if st.weather.available {
                self.view.weather_temp_text = format!("{:.0}°", st.weather.temp_c);
            }
            self.view.todos = st.todos.clone();
            self.view.shelf_files = st.shelf_files.clone();
            self.view.clipboard_items = st.clipboard_items.clone();
            self.view.active_qr = st.active_qr.clone();
            self.view.tray_icons = st.tray_icons.clone();
            self.view.tray_status = st.tray_status.clone();
            self.view.notif_history = st.notif_history.clone();
            self.view.is_agent_active = st.is_agent_active;
            self.view.agent_summary = st.agent_summary.clone();
            self.view.agent_sessions = st.agent_sessions.clone();
            self.view.app_audio_sessions = st.app_audio_sessions.clone();
            self.view.virtual_desktops = st.virtual_desktops;
            self.td_status = st.td_status.clone();

            if let Some(ap) = &st.active_approval {
                self.view.active_approval = Some(ap.view.clone());
                self.approval_started_ms = ap.started_ms;
            } else {
                self.view.active_approval = None;
                self.approval_started_ms = 0;
            }

            (
                std::mem::take(&mut st.pending_notif_events),
                std::mem::take(&mut st.pending_huds),
                std::mem::take(&mut st.pending_alerts),
                std::mem::take(&mut st.pending_reply_errors),
            )
        };

        // Sync media/agent/approval flags into state machine
        let prev_surface = self.sm.current_surface;
        let prev_notif_is_chat = self.sm.active_notification.as_ref().map(|n| n.is_chat);
        let prev_chat_hist_len = self.sm.active_chat_history().len();
        self.sm.set_media_active(self.view.media.is_active && self.view.media.is_playing);
        self.sm.set_agent_active(self.view.is_agent_active);
        self.sm.set_approval_pending_at(self.view.active_approval.is_some(), now_ms);

        let mut notif_changed = false;
        for ev in pending_notif_events {
            match ev {
                PendingNotifEvent::Live(n) => {
                    if self.sm.push_notification(n, now_ms) {
                        notif_changed = true;
                        play_alert_chime(self.settings.sfx_enabled);
                    }
                }
                PendingNotifEvent::UnreadSync { item, unread_count } => {
                    if self.sm.sync_unread_chat(item, unread_count) {
                        notif_changed = true;
                    }
                }
                PendingNotifEvent::ChatRead(read_cid) => {
                    if self.sm.mark_chat_id_read(read_cid, now_ms) {
                        notif_changed = true;
                    }
                }
            }
        }
        for h in pending_huds {
            self.sm.push_hud(h, now_ms);
        }
        for a in pending_alerts {
            if self.settings.device_alerts_enabled && self.sm.push_device_alert(a, now_ms) {
                play_alert_chime(self.settings.sfx_enabled);
            }
        }
        for err in pending_reply_errors {
            if self.sm.mark_last_outgoing_reply_failed(&err, now_ms) {
                notif_changed = true;
                play_alert_chime(self.settings.sfx_enabled);
            } else {
                self.push_quick_toast_accent("Gagal Kirim Telegram", &err, "#FF453A");
                play_alert_chime(self.settings.sfx_enabled);
            }
        }
        self.sync_reply_draft_for_active_notif();

        if let Some(sw) = &mut self.settings_win {
            sw.sync_td_status(&self.d2d, &self.settings, &self.td_status);
        }
        if let Some(tw) = &mut self.tg_login_win {
            tw.sync_td_status(&self.d2d, &self.settings.palette().accent_hex, &self.td_status);
        }

        let cur_notif_is_chat = self.sm.active_notification.as_ref().map(|n| n.is_chat);
        let cur_chat_hist_len = self.sm.active_chat_history().len();
        if self.sm.current_surface != prev_surface
            || cur_notif_is_chat != prev_notif_is_chat
            || cur_chat_hist_len != prev_chat_hist_len
        {
            self.sync_target_shape();
        } else {
            self.sync_service_hints();
            if notif_changed
                || self.sm.unread_chat_count() != self.view.unread_chat_count
                || self.sm.current_surface != IslandSurface::Tucked
                || self.view.is_mic_active
                || self.view.is_cam_active
            {
                self.dirty = true;
            }
        }
    }

    fn render_now(&mut self) {
        if !self.settings.notch_visible || self.fullscreen_hidden || self.lock_screen.is_open() {
            if self.visible_on_screen {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible_on_screen = false;
                island_win::log_info(&format!(
                    "Notch hidden (notch_visible={} fullscreen={} lock_screen={})",
                    self.settings.notch_visible,
                    self.fullscreen_hidden,
                    self.lock_screen.is_open()
                ));
            }
            self.dirty = false;
            return;
        }

        let screen = get_primary_screen_info();
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { screen.dpi_scale };
        let _ = self
            .surface
            .ensure_size(CANVAS_W_DIP, CANVAS_H_DIP, self.dpi_scale);

        self.win_left_dip =
            screen.left_dip() + (screen.width_dip() - CANVAS_W_DIP as f64) * 0.5;
        let win_x_px = (self.win_left_dip * self.dpi_scale as f64).round() as i32;
        let win_y_px = screen.top_px;

        let prog = self.geom.progress();
        let content_alpha = if self.sm.current_surface == IslandSurface::Tucked {
            1.0
        } else if prog >= 0.70 {
            ((prog - 0.70) / 0.30).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let now_ms = now_unix_ms();
        if let Some(ap) = &mut self.view.active_approval {
            if self.approval_started_ms > 0 {
                let elapsed = (now_ms - self.approval_started_ms).max(0) as f32 / 60_000.0;
                ap.progress = (1.0 - elapsed).clamp(0.0, 1.0);
            }
        }

        self.view.surface = self.sm.current_surface;
        self.view.width = self.geom.width;
        self.view.height = self.geom.height;
        self.view.radius = self.geom.radius;
        self.view.show_split_pill = self.sm.has_split_activity(&self.settings);
        self.view.content_alpha = content_alpha;
        self.view.time_sec = self.start_instant.elapsed().as_secs_f32();
        self.view.is_sleeping = self.bot_companion.is_sleeping;
        self.view.now_ms = now_ms;
        self.view.is_celebrating = self.bot_companion.is_celebrating(now_ms);
        self.view.is_waving = self.bot_companion.is_wake_waving(now_ms);
        self.view.active_notification = self.sm.active_notification.clone();
        self.view.notif_chat_history = self.sm.active_chat_history().to_vec();
        self.view.notif_chat_scroll = self.sm.chat_scroll_offset();
        self.view.notif_progress = self.sm.notification_progress as f32;
        self.view.notif_queue_pos = self.sm.notif_queue_pos();
        self.view.notif_queue_total = self.sm.notif_queue_len();
        self.view.notif_burst_count = self.sm.active_notif_burst_count();
        self.view.unread_inbox = self.sm.unread_inbox().to_vec();
        self.view.unread_chat_count = self.sm.unread_chat_count();
        self.view.active_hud = self.sm.active_hud.clone();
        self.view.active_device_alert = self.sm.active_device_alert.clone();

        let settings = &self.settings;
        let view = &self.view;
        let mut new_hits = NotchHitMap::default();

        let present_res = self.surface.render_and_present(
            self.hwnd,
            win_x_px,
            win_y_px,
            255,
            &self.d2d,
            |rt, ctx| {
                new_hits = draw_notch_frame(rt, ctx, CANVAS_W_DIP as f32, settings, view);
            },
        );
        if let Err(err) = present_res {
            island_win::log_err(&format!("Notch render_and_present failed: {err:?}; recreating surface"));
            if let Ok(rebuilt) =
                LayeredSurface::new(&self.d2d, CANVAS_W_DIP, CANVAS_H_DIP, self.dpi_scale)
            {
                self.surface = rebuilt;
                let _ = self.surface.render_and_present(
                    self.hwnd,
                    win_x_px,
                    win_y_px,
                    255,
                    &self.d2d,
                    |rt, ctx| {
                        new_hits = draw_notch_frame(rt, ctx, CANVAS_W_DIP as f32, settings, view);
                    },
                );
            }
        }

        self.hits = new_hits;
        // Toggle WS_EX_TRANSPARENT so tucked 76x3 hairline is 100% click-through!
        let want_click_through = self.hits.main_pill.height() <= 5.5;
        if want_click_through != self.click_through_active {
            self.click_through_active = want_click_through;
            set_window_click_through(self.hwnd, want_click_through);
        }

        if !self.visible_on_screen {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            ensure_window_topmost(self.hwnd);
            self.visible_on_screen = true;
            island_win::log_info(&format!(
                "Notch shown (surface={:?} x={} y={} dpi={:.2})",
                self.sm.current_surface, win_x_px, win_y_px, self.dpi_scale
            ));
        }
        self.dirty = false;
    }

    fn sync_reply_draft_for_active_notif(&mut self) {
        let on_notif_surface = matches!(
            self.sm.current_surface,
            IslandSurface::NotifExpanded | IslandSurface::NotifCompact
        );
        let next_conv = if on_notif_surface {
            self.sm.active_notification.as_ref().map(|n| {
                (
                    n.app_name.trim().to_ascii_lowercase(),
                    n.sender.trim().to_ascii_lowercase(),
                    n.chat_id,
                )
            })
        } else {
            None
        };
        let same_conv = match (&self.active_reply_conv, &next_conv) {
            (None, None) => true,
            (Some((a1, s1, c1)), Some((a2, s2, c2))) => {
                a1 == a2
                    && if *c1 != 0 && *c2 != 0 {
                        c1 == c2
                    } else {
                        s1 == s2
                    }
            }
            _ => false,
        };
        self.active_reply_conv = next_conv;
        if !same_conv {
            if !self.view.reply_input.text.is_empty() {
                self.view.reply_input.clear();
            }
            if self.view.reply_input.focused {
                self.set_active_field(ActiveField::None);
            }
        }
    }

    fn is_typing(&self) -> bool {
        self.view.reply_input.focused
            || self.view.cmd_input.focused
            || self.view.todo_input.focused
            || self.view.clip_search_input.focused
    }

    fn is_point_on_text_input(&self, x_dip: f32, y_dip: f32) -> bool {
        let send_activatable = !self.view.reply_input.text.trim().is_empty() || self.is_typing();
        (!self.hits.notif_reply_box.is_empty() && self.hits.notif_reply_box.contains(x_dip, y_dip))
            || (send_activatable
                && !self.hits.notif_send_btn.is_empty()
                && self.hits.notif_send_btn.contains(x_dip, y_dip))
            || (!self.hits.cmd_input_box.is_empty()
                && self.hits.cmd_input_box.contains(x_dip, y_dip))
            || (!self.hits.todo_input_box.is_empty()
                && self.hits.todo_input_box.contains(x_dip, y_dip))
            || (!self.hits.clip_search_box.is_empty()
                && self.hits.clip_search_box.contains(x_dip, y_dip))
            || self
                .hits
                .tray_unread_reply_btns
                .iter()
                .any(|(_, r)| r.contains(x_dip, y_dip))
            || self
                .hits
                .tray_notif_reply_btns
                .iter()
                .any(|(_, r)| r.contains(x_dip, y_dip))
    }

    fn set_active_field(&mut self, field: ActiveField) {
        let now = now_unix_ms();
        self.view.reply_input.blur();
        self.view.cmd_input.blur();
        self.view.todo_input.blur();
        self.view.clip_search_input.blur();
        match field {
            ActiveField::Reply => self.view.reply_input.focus(now),
            ActiveField::Command => self.view.cmd_input.focus(now),
            ActiveField::Todo => self.view.todo_input.focus(now),
            ActiveField::ClipSearch => self.view.clip_search_input.focus(now),
            ActiveField::None => {}
        }
        // Defer SetWindowPos/SetForegroundWindow/SetFocus via WM_ACTIVATE_FOR_TYPING so wnd_proc
        // never re-enters synchronously while &mut AppState is borrowed.
        unsafe {
            let _ = PostMessageW(self.hwnd, WM_ACTIVATE_FOR_TYPING, WPARAM(0), LPARAM(0));
        }
        self.dirty = true;
    }

    fn send_svc(&self, cmd: ServiceCommand) {
        if let Some(svc) = &self.services {
            svc.send(cmd);
        }
    }

    fn submit_quick_reply(&mut self) {
        let txt = self.view.reply_input.text.trim().to_string();
        if txt.is_empty() {
            return;
        }
        let now_ms = now_unix_ms();
        let mut keep_open_telegram = false;
        if let Some(n) = self.sm.active_notification.clone() {
            keep_open_telegram = n.app_name.eq_ignore_ascii_case("Telegram");
            self.send_svc(ServiceCommand::SendQuickReply {
                app_name: n.app_name,
                primary_app_id: n.primary_app_id,
                sender: n.sender,
                chat_id: n.chat_id,
                text: txt.clone(),
            });
            play_click(self.settings.sfx_enabled);
        }
        self.view.reply_input.clear();
        if keep_open_telegram && self.td_status.ready && self.sm.append_outgoing_reply(txt, now_ms) {
            // Stay open inside the Notch with the new outgoing bubble visible & input focused
            // so the user can keep chatting back-and-forth without opening Telegram!
            self.set_active_field(ActiveField::Reply);
            self.sync_target_shape();
            self.render_now();
            return;
        }
        self.set_active_field(ActiveField::None);
        self.sm.dismiss_notification_at(now_ms);
        self.sync_reply_draft_for_active_notif();
        self.sync_target_shape();
        self.render_now();
    }

    fn submit_todo_input(&mut self) {
        let txt = self.view.todo_input.text.trim().to_string();
        if txt.is_empty() {
            return;
        }
        self.send_svc(ServiceCommand::AddTodo(txt));
        self.view.todo_input.clear();
        play_click(self.settings.sfx_enabled);
        self.render_now();
    }

    fn execute_command_result(&mut self, idx: usize) {
        let Some(res) = self.view.cmd_results.get(idx).cloned() else {
            return;
        };
        let now_ms = now_unix_ms();
        self.set_active_field(ActiveField::None);
        self.sm.close_command_bar(now_ms);
        play_click(self.settings.sfx_enabled);

        match res.kind {
            CommandKind::RunSystemAction => match res.payload.as_str() {
                "snip" => {
                    open_shell_uri("ms-screenclip:");
                }
                "mic" => self.send_svc(ServiceCommand::ToggleMicMute),
                "taskbar" => self.handle_tray_command(CMD_TOGGLE_TASKBAR),
                "settings" => self.handle_tray_command(CMD_OPEN_SETTINGS),
                _ => {}
            },
            CommandKind::ToggleMute => self.send_svc(ServiceCommand::ToggleMute),
            CommandKind::OpenPanel => {
                if let Ok(mode) = res.payload.parse::<i32>() {
                    self.open_panel_with_side_effects(mode, now_ms);
                }
            }
            CommandKind::LaunchApp => {
                launch_app(&res.payload);
            }
            CommandKind::AddTodo => {
                self.send_svc(ServiceCommand::AddTodo(res.payload));
                self.open_panel_with_side_effects(5, now_ms);
            }
            CommandKind::SetVolume => {
                if let Ok(v) = res.payload.parse::<i32>() {
                    self.send_svc(ServiceCommand::SetVolume(v));
                }
            }
            CommandKind::CopyMath => {
                let _ = write_clipboard_text(&res.payload);
            }
            CommandKind::WebSearch => {
                let url = format!("https://www.google.com/search?q={}", url_encode(&res.payload));
                open_shell_uri(&url);
            }
        }
        self.sync_target_shape();
        self.render_now();
    }

    fn open_panel_with_side_effects(&mut self, mode: i32, now_ms: i64) {
        self.sm.open_panel(mode, now_ms);
        if mode == 6 && self.view.tray_icons.is_empty() {
            self.send_svc(ServiceCommand::ScanTrayIcons);
        }
    }

    fn on_left_click(&mut self, x_dip: f32, y_dip: f32) {
        let now_ms = now_unix_ms();
        if !is_point_inside_island(x_dip, y_dip, self.hits.main_pill, self.hits.split_pill) {
            if self.is_typing() {
                self.set_active_field(ActiveField::None);
                self.render_now();
            }
            return;
        }

        // Split pill -> jump straight to Media Panel
        if !self.hits.split_pill.is_empty() && self.hits.split_pill.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.open_panel_with_side_effects(1, now_ms);
            self.sync_reply_draft_for_active_notif();
            self.sync_target_shape();
            self.render_now();
            return;
        }

        // Permanent Unread Chat Badge on Idle / HoverPeek / MediaPill -> open unread chat queue directly
        if !self.hits.unread_badge_btn.is_empty() && self.hits.unread_badge_btn.contains(x_dip, y_dip)
        {
            if self.sm.open_unread_inbox_queue(now_ms) {
                play_click(self.settings.sfx_enabled);
                self.sync_reply_draft_for_active_notif();
                self.sync_target_shape();
                self.render_now();
            }
            return;
        }

        // Close button (Shift+click clears all queued notifications; normal click advances to next chat)
        if !self.hits.close_btn.is_empty() && self.hits.close_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.view.reply_input.clear();
            self.set_active_field(ActiveField::None);
            if self.sm.active_notification.is_some() {
                let shift_held = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                if shift_held {
                    self.sm.dismiss_all_notifications();
                } else {
                    self.sm.dismiss_notification_at(now_ms);
                }
            } else {
                self.sm.open_panel(0, now_ms);
            }
            self.sync_reply_draft_for_active_notif();
            self.sync_target_shape();
            self.render_now();
            return;
        }

        // Notification queue navigation (`<` / `>`)
        if !self.hits.notif_prev_btn.is_empty() && self.hits.notif_prev_btn.contains(x_dip, y_dip) {
            if self.sm.prev_notification(now_ms) {
                play_click(self.settings.sfx_enabled);
                self.sync_reply_draft_for_active_notif();
                self.sync_target_shape();
                self.render_now();
            }
            return;
        }
        if !self.hits.notif_next_btn.is_empty() && self.hits.notif_next_btn.contains(x_dip, y_dip) {
            if self.sm.next_notification(now_ms) {
                play_click(self.settings.sfx_enabled);
                self.sync_reply_draft_for_active_notif();
                self.sync_target_shape();
                self.render_now();
            }
            return;
        }

        // Top panel tabs
        for &(mode, r) in &self.hits.panel_tabs {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                self.set_active_field(ActiveField::None);
                self.open_panel_with_side_effects(mode, now_ms);
                self.sync_target_shape();
                self.render_now();
                return;
            }
        }

        // Agent Approval buttons
        if !self.hits.approval_allow.is_empty() && self.hits.approval_allow.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ResolveAgentApproval(AgentDecision::AllowOnce));
            return;
        }
        if !self.hits.approval_always.is_empty() && self.hits.approval_always.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ResolveAgentApproval(
                AgentDecision::AllowAlwaysSession,
            ));
            return;
        }
        if !self.hits.approval_deny.is_empty() && self.hits.approval_deny.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ResolveAgentApproval(AgentDecision::Deny));
            return;
        }

        // Wellness Reminder buttons
        if !self.hits.wellness_done.is_empty() && self.hits.wellness_done.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.bot_companion.acknowledge_break(now_ms);
            self.sm.dismiss_device_alert(now_ms);
            self.sync_target_shape();
            self.render_now();
            return;
        }
        if !self.hits.wellness_snooze.is_empty() && self.hits.wellness_snooze.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.bot_companion.snooze_break(15, now_ms);
            self.sm.dismiss_device_alert(now_ms);
            self.sync_target_shape();
            self.render_now();
            return;
        }

        // Notifications: Reply box / Send / Open App
        if !self.hits.notif_reply_box.is_empty() && self.hits.notif_reply_box.contains(x_dip, y_dip)
        {
            self.set_active_field(ActiveField::Reply);
            self.render_now();
            return;
        }
        if !self.hits.notif_send_btn.is_empty() && self.hits.notif_send_btn.contains(x_dip, y_dip) {
            self.submit_quick_reply();
            return;
        }
        if !self.hits.notif_open_app_btn.is_empty()
            && self.hits.notif_open_app_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            if let Some(n) = self.sm.active_notification.clone() {
                focus_or_launch_notification_app(&n.app_name, &n.primary_app_id);
            }
            self.view.reply_input.clear();
            self.set_active_field(ActiveField::None);
            self.sm.dismiss_notification_at(now_ms);
            self.sync_reply_draft_for_active_notif();
            self.sync_target_shape();
            self.render_now();
            return;
        }

        // Command Bar: input & result rows
        if !self.hits.cmd_input_box.is_empty() && self.hits.cmd_input_box.contains(x_dip, y_dip) {
            self.set_active_field(ActiveField::Command);
            self.render_now();
            return;
        }
        for &(idx, r) in &self.hits.cmd_rows.clone() {
            if r.contains(x_dip, y_dip) {
                self.execute_command_result(idx);
                return;
            }
        }

        // Media Panel controls
        if !self.hits.media_prev.is_empty() && self.hits.media_prev.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::MediaPrev);
            return;
        }
        if !self.hits.media_play.is_empty() && self.hits.media_play.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::MediaTogglePlay);
            return;
        }
        if !self.hits.media_next.is_empty() && self.hits.media_next.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::MediaNext);
            return;
        }
        if !self.hits.media_seek_bar.is_empty() && self.hits.media_seek_bar.contains(x_dip, y_dip) {
            let bar = self.hits.media_seek_bar;
            let pos = compute_seek_position_sec(x_dip, bar.left, bar.width(), self.view.media.duration_sec);
            self.view.media.position_sec = pos;
            self.view.media.timeline_updated_ms = now_ms;
            self.send_svc(ServiceCommand::MediaSeekSec(pos));
            self.render_now();
            return;
        }

        // Hardware / Control Center controls
        if !self.hits.vol_bar.is_empty() && self.hits.vol_bar.contains(x_dip, y_dip) {
            let b = self.hits.vol_bar;
            let pct = (((x_dip - b.left) / b.width().max(1.0)) * 100.0)
                .round()
                .clamp(0.0, 100.0) as i32;
            self.view.volume_percent = pct;
            self.send_svc(ServiceCommand::SetVolume(pct));
            self.render_now();
            return;
        }
        if !self.hits.bright_bar.is_empty() && self.hits.bright_bar.contains(x_dip, y_dip) {
            let b = self.hits.bright_bar;
            let pct = (((x_dip - b.left) / b.width().max(1.0)) * 100.0)
                .round()
                .clamp(0.0, 100.0) as i32;
            self.view.brightness_percent = pct;
            self.send_svc(ServiceCommand::SetBrightness(pct));
            self.render_now();
            return;
        }
        if !self.hits.ctrl_mic_btn.is_empty() && self.hits.ctrl_mic_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ToggleMicMute);
            return;
        }
        if !self.hits.ctrl_mute_btn.is_empty() && self.hits.ctrl_mute_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ToggleMute);
            return;
        }
        if !self.hits.ctrl_snip_btn.is_empty() && self.hits.ctrl_snip_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            open_shell_uri("ms-screenclip:");
            return;
        }
        if !self.hits.ctrl_remote_btn.is_empty()
            && self.hits.ctrl_remote_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.sm.open_panel(0, now_ms);
            self.sync_target_shape();
            self.render_now();
            self.open_atelier_lens_with_filter(3);
            return;
        }
        if !self.hits.ctrl_clean_temp_btn.is_empty()
            && self.hits.ctrl_clean_temp_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::CleanTempCache);
            return;
        }
        if !self.hits.ctrl_trim_ram_btn.is_empty()
            && self.hits.ctrl_trim_ram_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::TrimRamNow { automatic: false });
            return;
        }
        if !self.hits.ctrl_open_ops_btn.is_empty()
            && self.hits.ctrl_open_ops_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.open_ops_window();
            return;
        }
        for &(tab_id, r) in &self.hits.hw_sub_tabs.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                self.view.hw_sub_tab = tab_id;
                self.view.confirm_kill_proc = None;
                self.send_svc(ServiceCommand::SetHwSubTab(tab_id));
                self.render_now();
                return;
            }
        }
        if !self.hits.vd_prev_btn.is_empty() && self.hits.vd_prev_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::SwitchVirtualDesktop(-1));
            return;
        }
        if !self.hits.vd_next_btn.is_empty() && self.hits.vd_next_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::SwitchVirtualDesktop(1));
            return;
        }
        if !self.hits.vd_new_btn.is_empty() && self.hits.vd_new_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::CreateVirtualDesktop);
            return;
        }
        for (app_name, r) in self.hits.app_audio_mute_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(s) = self
                    .view
                    .app_audio_sessions
                    .iter_mut()
                    .find(|a| a.name.eq_ignore_ascii_case(&app_name))
                {
                    s.is_muted = !s.is_muted;
                }
                self.send_svc(ServiceCommand::ToggleAppAudioMute(app_name));
                self.render_now();
                return;
            }
        }
        for (app_name, r) in self.hits.app_audio_vol_bars.clone() {
            if r.contains(x_dip, y_dip) {
                let pct = (((x_dip - r.left) / r.width().max(1.0)) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as i32;
                if let Some(s) = self
                    .view
                    .app_audio_sessions
                    .iter_mut()
                    .find(|a| a.name.eq_ignore_ascii_case(&app_name))
                {
                    s.volume_percent = pct;
                    if pct > 0 {
                        s.is_muted = false;
                    }
                }
                self.send_svc(ServiceCommand::SetAppAudioVolume {
                    app_name,
                    percent: pct,
                });
                self.render_now();
                return;
            }
        }
        for (hwnd_raw, name, r) in self.hits.agent_focus_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                focus_agent_session_window(hwnd_raw, &name);
                return;
            }
        }
        for (proc_name, r) in self.hits.hw_kill_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                let already_armed = self
                    .view
                    .confirm_kill_proc
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case(&proc_name))
                    .unwrap_or(false)
                    && now_ms <= self.confirm_kill_until_ms;
                if already_armed {
                    self.view.confirm_kill_proc = None;
                    self.confirm_kill_until_ms = 0;
                    self.send_svc(ServiceCommand::KillProcessGroup(proc_name));
                } else {
                    self.view.confirm_kill_proc = Some(proc_name);
                    self.confirm_kill_until_ms = now_ms + 3_500;
                }
                self.dirty = true;
                self.render_now();
                return;
            }
        }
        if !self.hits.ctrl_settings_btn.is_empty()
            && self.hits.ctrl_settings_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.handle_tray_command(CMD_OPEN_SETTINGS);
            return;
        }

        // Focus Timer controls
        for &(mins, r) in &self.hits.focus_presets.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                self.view.focus_total_sec = mins * 60;
                self.view.focus_remain_sec = mins * 60;
                self.view.is_focus_running = false;
                self.sm.set_timer_active(false);
                self.dirty = true;
                self.render_now();
                return;
            }
        }
        if !self.hits.focus_toggle.is_empty() && self.hits.focus_toggle.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            if self.view.focus_remain_sec <= 0 {
                self.view.focus_remain_sec = self.view.focus_total_sec;
            }
            self.view.is_focus_running = !self.view.is_focus_running;
            self.sm.set_timer_active(self.view.is_focus_running);
            self.last_focus_tick_ms = now_ms;
            self.dirty = true;
            self.render_now();
            return;
        }
        if !self.hits.focus_reset.is_empty() && self.hits.focus_reset.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.view.is_focus_running = false;
            self.sm.set_timer_active(false);
            self.view.focus_remain_sec = self.view.focus_total_sec;
            self.dirty = true;
            self.render_now();
            return;
        }

        // Shelf & AirDrop QR & Clipboard
        if !self.hits.shelf_qr_copy.is_empty() && self.hits.shelf_qr_copy.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            if let Some(qr) = &self.view.active_qr {
                let _ = write_clipboard_text(&qr.url);
            }
            return;
        }
        if !self.hits.shelf_qr_close.is_empty() && self.hits.shelf_qr_close.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::StopQrShare);
            return;
        }
        if !self.hits.shelf_tab_files.is_empty() && self.hits.shelf_tab_files.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.set_active_field(ActiveField::None);
            self.view.shelf_show_clipboard = false;
            self.render_now();
            return;
        }
        if !self.hits.shelf_tab_clip.is_empty() && self.hits.shelf_tab_clip.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.view.shelf_show_clipboard = true;
            self.render_now();
            return;
        }
        if !self.hits.shelf_pick_qr.is_empty() && self.hits.shelf_pick_qr.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.modal_open = true;
            let picked = pick_file_dialog(self.hwnd);
            self.modal_open = false;
            if let Some(path) = picked {
                self.send_svc(ServiceCommand::AddShelfFiles(vec![path.clone()]));
                self.send_svc(ServiceCommand::StartQrShare(path));
            }
            return;
        }
        if !self.hits.shelf_clear.is_empty() && self.hits.shelf_clear.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            if self.view.shelf_show_clipboard {
                self.send_svc(ServiceCommand::ClearUnpinnedClipboard);
            } else {
                self.send_svc(ServiceCommand::ClearShelfFiles);
            }
            return;
        }
        for &(idx, r) in &self.hits.shelf_qr_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(f) = self.view.shelf_files.get(idx) {
                    self.send_svc(ServiceCommand::StartQrShare(f.full_path.clone()));
                }
                return;
            }
        }
        for &(idx, r) in &self.hits.shelf_file_rows.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(f) = self.view.shelf_files.get(idx) {
                    launch_app(&f.full_path);
                }
                return;
            }
        }
        for &(idx, r) in &self.hits.clip_pin_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                self.send_svc(ServiceCommand::TogglePinClipboard(idx));
                return;
            }
        }
        if !self.hits.clip_search_box.is_empty()
            && self.hits.clip_search_box.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.set_active_field(ActiveField::ClipSearch);
            self.render_now();
            return;
        }
        if !self.hits.clip_ocr_btn.is_empty() && self.hits.clip_ocr_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.start_screen_ocr_overlay();
            return;
        }
        if !self.hits.clip_plain_btn.is_empty() && self.hits.clip_plain_btn.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::StripClipboardToPlainText);
            return;
        }
        for &(idx, r) in &self.hits.clip_obs_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(c) = self.view.clipboard_items.get(idx) {
                    if !c.is_image && !c.text.trim().is_empty() {
                        self.send_svc(ServiceCommand::SaveObsidianNote(c.text.clone()));
                    }
                }
                return;
            }
        }
        for &(idx, r) in &self.hits.clip_rows.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                self.send_svc(ServiceCommand::RestoreClipboardEntry(idx));
                return;
            }
        }

        // Calendar & Todo controls
        if !self.hits.cal_prev.is_empty() && self.hits.cal_prev.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            if self.view.cal_month <= 1 {
                self.view.cal_month = 12;
                self.view.cal_year -= 1;
            } else {
                self.view.cal_month -= 1;
            }
            self.render_now();
            return;
        }
        if !self.hits.cal_next.is_empty() && self.hits.cal_next.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            if self.view.cal_month >= 12 {
                self.view.cal_month = 1;
                self.view.cal_year += 1;
            } else {
                self.view.cal_month += 1;
            }
            self.render_now();
            return;
        }
        if !self.hits.todo_clear_done.is_empty() && self.hits.todo_clear_done.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ClearDoneTodos);
            return;
        }
        if !self.hits.todo_input_box.is_empty() && self.hits.todo_input_box.contains(x_dip, y_dip) {
            self.set_active_field(ActiveField::Todo);
            self.render_now();
            return;
        }
        if !self.hits.todo_add_btn.is_empty() && self.hits.todo_add_btn.contains(x_dip, y_dip) {
            self.submit_todo_input();
            return;
        }
        for (id, r) in self.hits.todo_rows.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                self.send_svc(ServiceCommand::ToggleTodo(id));
                return;
            }
        }

        // Tray & Notification History controls
        if !self.hits.tray_tab_notifs.is_empty() && self.hits.tray_tab_notifs.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.view.tray_show_icons = false;
            self.render_now();
            return;
        }
        if !self.hits.tray_tab_icons.is_empty() && self.hits.tray_tab_icons.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.view.tray_show_icons = true;
            if self.view.tray_icons.is_empty() {
                self.send_svc(ServiceCommand::ScanTrayIcons);
            }
            self.render_now();
            return;
        }
        if !self.hits.tray_clear_all.is_empty()
            && self.hits.tray_clear_all.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.sm.mark_all_read();
            self.view.notif_history.clear();
            if let Some(svc) = &self.services {
                if let Ok(mut st) = svc.shared.try_lock() {
                    st.notif_history.clear();
                }
            }
            self.send_svc(ServiceCommand::ClearNotifHistory);
            self.dirty = true;
            self.render_now();
            return;
        }
        if !self.hits.tray_refresh.is_empty() && self.hits.tray_refresh.contains(x_dip, y_dip) {
            play_click(self.settings.sfx_enabled);
            self.send_svc(ServiceCommand::ScanTrayIcons);
            return;
        }
        for &(idx, r) in &self.hits.tray_tile_rects.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(entry) = self.view.tray_icons.get(idx) {
                    activate_tray_entry(entry);
                }
                return;
            }
        }
        for &(u_idx, r) in &self.hits.tray_unread_delete_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(removed) = self.sm.remove_unread_at(u_idx, now_ms) {
                    self.view.notif_history.retain(|x| {
                        x.id != removed.id
                            && !(removed.is_chat
                                && x.is_chat
                                && island_core::state_machine::same_conversation(x, &removed))
                    });
                    if let Some(svc) = &self.services {
                        if let Ok(mut st) = svc.shared.try_lock() {
                            st.notif_history = self.view.notif_history.clone();
                        }
                    }
                    self.send_svc(ServiceCommand::RemoveNotifHistoryItem(removed));
                    self.dirty = true;
                    self.render_now();
                }
                return;
            }
        }
        for &(u_idx, r) in &self.hits.tray_unread_reply_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(entry) = self.view.unread_inbox.get(u_idx).cloned() {
                    self.sm.reopen_notification(entry.item, now_ms);
                    self.sync_reply_draft_for_active_notif();
                    if self.sm.current_surface == IslandSurface::NotifExpanded
                        && self.sm.active_notification.as_ref().map(|n| n.is_chat).unwrap_or(false)
                    {
                        self.set_active_field(ActiveField::Reply);
                    }
                    self.sync_target_shape();
                    self.render_now();
                }
                return;
            }
        }
        for &(u_idx, r) in &self.hits.tray_unread_rows.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(entry) = self.view.unread_inbox.get(u_idx).cloned() {
                    self.sm.reopen_notification(entry.item, now_ms);
                    self.sync_reply_draft_for_active_notif();
                    self.sync_target_shape();
                    self.render_now();
                }
                return;
            }
        }
        for &(idx, r) in &self.hits.tray_notif_delete_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if idx < self.view.notif_history.len() {
                    let removed = self.view.notif_history.remove(idx);
                    self.view.notif_history.retain(|x| {
                        x.id != removed.id
                            && !(removed.is_chat
                                && x.is_chat
                                && island_core::state_machine::same_conversation(x, &removed))
                    });
                    if let Some(svc) = &self.services {
                        if let Ok(mut st) = svc.shared.try_lock() {
                            st.notif_history = self.view.notif_history.clone();
                        }
                    }
                    self.send_svc(ServiceCommand::RemoveNotifHistoryItem(removed));
                    self.dirty = true;
                    self.render_now();
                }
                return;
            }
        }
        for &(idx, r) in &self.hits.tray_notif_reply_btns.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(n) = self.view.notif_history.get(idx).cloned() {
                    self.sm.reopen_notification(n, now_ms);
                    self.sync_reply_draft_for_active_notif();
                    if self.sm.current_surface == IslandSurface::NotifExpanded
                        && self.sm.active_notification.as_ref().map(|n| n.is_chat).unwrap_or(false)
                    {
                        self.set_active_field(ActiveField::Reply);
                    }
                    self.sync_target_shape();
                    self.render_now();
                }
                return;
            }
        }
        for &(idx, r) in &self.hits.tray_notif_rects.clone() {
            if r.contains(x_dip, y_dip) {
                play_click(self.settings.sfx_enabled);
                if let Some(n) = self.view.notif_history.get(idx).cloned() {
                    self.sm.reopen_notification(n, now_ms);
                    self.sync_reply_draft_for_active_notif();
                    self.sync_target_shape();
                    self.render_now();
                }
                return;
            }
        }

        // Clicking compact Idle/HoverPeek/MediaPill/AgentPill opens MediaPanel
        if matches!(
            self.sm.current_surface,
            IslandSurface::Idle
                | IslandSurface::HoverPeek
                | IslandSurface::MediaPill
                | IslandSurface::AgentPill
        ) {
            play_click(self.settings.sfx_enabled);
            self.open_panel_with_side_effects(1, now_ms);
            self.sync_target_shape();
            self.render_now();
        }
    }

    fn on_right_click(&mut self, x_dip: f32, y_dip: f32) {
        if self.sm.active_notification.is_some()
            && !self.hits.close_btn.is_empty()
            && self.hits.close_btn.contains(x_dip, y_dip)
        {
            play_click(self.settings.sfx_enabled);
            self.view.reply_input.clear();
            self.set_active_field(ActiveField::None);
            self.sm.dismiss_all_notifications();
            self.sync_reply_draft_for_active_notif();
            self.sync_target_shape();
            self.render_now();
            return;
        }
        for &(idx, r) in &self.hits.tray_tile_rects.clone() {
            if r.contains(x_dip, y_dip) {
                if let Some(entry) = self.view.tray_icons.get(idx).cloned() {
                    self.modal_open = true;
                    let refresh = show_tray_tile_context_menu(self.hwnd, &entry);
                    self.modal_open = false;
                    if refresh {
                        self.send_svc(ServiceCommand::ScanTrayIcons);
                    }
                }
                return;
            }
        }
    }

    fn on_key_down(&mut self, vk: u16) {
        let now_ms = now_unix_ms();
        let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };

        if vk == VK_ESCAPE.0 {
            if self.view.clip_search_input.focused && !self.view.clip_search_input.text.is_empty() {
                self.view.clip_search_input.clear();
                self.render_now();
                return;
            }
            self.set_active_field(ActiveField::None);
            if self.sm.current_surface == IslandSurface::CommandBar {
                self.sm.close_command_bar(now_ms);
                self.sync_target_shape();
            }
            self.render_now();
            return;
        }

        if self.view.cmd_input.focused {
            match vk {
                x if x == VK_UP.0 => {
                    if self.view.cmd_selected > 0 {
                        self.view.cmd_selected -= 1;
                    }
                }
                x if x == VK_DOWN.0 => {
                    if self.view.cmd_selected + 1 < self.view.cmd_results.len() {
                        self.view.cmd_selected += 1;
                    }
                }
                x if x == VK_RETURN.0 => {
                    let sel = self.view.cmd_selected;
                    self.execute_command_result(sel);
                    return;
                }
                x if x == VK_BACK.0 => self.view.cmd_input.backspace(now_ms),
                x if x == VK_DELETE.0 => self.view.cmd_input.delete(now_ms),
                x if x == VK_LEFT.0 => self.view.cmd_input.move_left(now_ms),
                x if x == VK_RIGHT.0 => self.view.cmd_input.move_right(now_ms),
                x if x == VK_HOME.0 => self.view.cmd_input.move_home(now_ms),
                x if x == VK_END.0 => self.view.cmd_input.move_end(now_ms),
                0x41 if ctrl => self.view.cmd_input.select_all(now_ms),
                0x56 if ctrl => {
                    if let Some(s) = read_clipboard_text() {
                        self.view.cmd_input.insert_str(&s, now_ms);
                    }
                }
                _ => return,
            }
            self.view.cmd_results = evaluate_commands(&self.view.cmd_input.text, &self.cmd_apps_cache);
            self.view.cmd_selected = self
                .view
                .cmd_selected
                .min(self.view.cmd_results.len().saturating_sub(1));
            self.render_now();
        } else if self.view.reply_input.focused {
            match vk {
                x if x == VK_RETURN.0 => {
                    self.submit_quick_reply();
                    return;
                }
                x if x == VK_BACK.0 => self.view.reply_input.backspace(now_ms),
                x if x == VK_DELETE.0 => self.view.reply_input.delete(now_ms),
                x if x == VK_LEFT.0 => self.view.reply_input.move_left(now_ms),
                x if x == VK_RIGHT.0 => self.view.reply_input.move_right(now_ms),
                x if x == VK_HOME.0 => self.view.reply_input.move_home(now_ms),
                x if x == VK_END.0 => self.view.reply_input.move_end(now_ms),
                0x41 if ctrl => self.view.reply_input.select_all(now_ms),
                0x56 if ctrl => {
                    if let Some(s) = read_clipboard_text() {
                        self.view.reply_input.insert_str(&s, now_ms);
                    }
                }
                _ => return,
            }
            self.render_now();
        } else if self.view.todo_input.focused {
            match vk {
                x if x == VK_RETURN.0 => {
                    self.submit_todo_input();
                    return;
                }
                x if x == VK_BACK.0 => self.view.todo_input.backspace(now_ms),
                x if x == VK_DELETE.0 => self.view.todo_input.delete(now_ms),
                x if x == VK_LEFT.0 => self.view.todo_input.move_left(now_ms),
                x if x == VK_RIGHT.0 => self.view.todo_input.move_right(now_ms),
                x if x == VK_HOME.0 => self.view.todo_input.move_home(now_ms),
                x if x == VK_END.0 => self.view.todo_input.move_end(now_ms),
                0x41 if ctrl => self.view.todo_input.select_all(now_ms),
                0x56 if ctrl => {
                    if let Some(s) = read_clipboard_text() {
                        self.view.todo_input.insert_str(&s, now_ms);
                    }
                }
                _ => return,
            }
            self.render_now();
        } else if self.view.clip_search_input.focused {
            match vk {
                x if x == VK_BACK.0 => self.view.clip_search_input.backspace(now_ms),
                x if x == VK_DELETE.0 => self.view.clip_search_input.delete(now_ms),
                x if x == VK_LEFT.0 => self.view.clip_search_input.move_left(now_ms),
                x if x == VK_RIGHT.0 => self.view.clip_search_input.move_right(now_ms),
                x if x == VK_HOME.0 => self.view.clip_search_input.move_home(now_ms),
                x if x == VK_END.0 => self.view.clip_search_input.move_end(now_ms),
                0x41 if ctrl => self.view.clip_search_input.select_all(now_ms),
                0x56 if ctrl => {
                    if let Some(s) = read_clipboard_text() {
                        self.view.clip_search_input.insert_str(&s, now_ms);
                    }
                }
                _ => return,
            }
            self.render_now();
        }
    }

    fn on_char(&mut self, ch: char) {
        let now_ms = now_unix_ms();
        if self.view.cmd_input.focused {
            self.view.cmd_input.insert_char(ch, now_ms);
            self.view.cmd_results = evaluate_commands(&self.view.cmd_input.text, &self.cmd_apps_cache);
            self.view.cmd_selected = 0;
            self.render_now();
        } else if self.view.reply_input.focused {
            self.view.reply_input.insert_char(ch, now_ms);
            self.render_now();
        } else if self.view.todo_input.focused {
            self.view.todo_input.insert_char(ch, now_ms);
            self.render_now();
        } else if self.view.clip_search_input.focused {
            self.view.clip_search_input.insert_char(ch, now_ms);
            self.render_now();
        }
    }

    fn on_drop_files(&mut self, hdrop: HDROP) {
        let now_ms = now_unix_ms();
        let mut paths = Vec::new();
        unsafe {
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            for i in 0..count.min(12) {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    DragQueryFileW(hdrop, i, Some(&mut buf));
                    let s = String::from_utf16_lossy(&buf[..len as usize]);
                    if !s.trim().is_empty() {
                        paths.push(s);
                    }
                }
            }
            DragFinish(hdrop);
        }
        if !paths.is_empty() {
            self.set_active_field(ActiveField::None);
            self.send_svc(ServiceCommand::AddShelfFiles(paths));
            self.view.shelf_show_clipboard = false;
            self.open_panel_with_side_effects(4, now_ms);
            self.sync_target_shape();
            self.render_now();
        }
    }

    fn on_logic_tick(&mut self) {
        let now_ms = now_unix_ms();
        let slow = now_ms - self.last_slow_tick_ms >= 250;
        if slow {
            self.last_slow_tick_ms = now_ms;

            // Update clock & battery without unnecessary redraws
            let clk = get_local_time_hhmm();
            if clk != self.last_clock {
                self.last_clock = clk.clone();
                self.view.clock_text = clk;
                let (y, m, d) = get_local_date_ymd();
                self.view.today_year = y;
                self.view.today_month = m;
                self.view.today_day = d;
                if self.sm.current_surface != IslandSurface::Tucked {
                    self.dirty = true;
                }
            }
            let (bat, chg, has_bat) = get_power_snapshot();
            if bat != self.view.battery_percent || chg != self.view.is_charging {
                self.view.battery_percent = bat;
                self.view.is_charging = chg;
                self.view.has_battery = has_bat;
                if self.sm.current_surface == IslandSurface::HoverPeek {
                    self.dirty = true;
                }
            }

            // Focus timer 1s tick
            if self.view.is_focus_running && now_ms - self.last_focus_tick_ms >= 1000 {
                self.last_focus_tick_ms = now_ms;
                if self.view.focus_remain_sec > 0 {
                    self.view.focus_remain_sec -= 1;
                    if self.view.focus_remain_sec == 0 {
                        self.view.is_focus_running = false;
                        self.sm.set_timer_active(false);
                        self.bot_companion.trigger_celebration(4.0, now_ms);
                        self.sm.push_notification(
                            NotificationItem {
                                id: format!("focus_done_{}", now_ms),
                                app_name: "Fokus".into(),
                                primary_app_id: "IslandNativeV3".into(),
                                sender: "Sesi Fokus Selesai!".into(),
                                message: "Kerja bagus! Istirahatkan mata sejenak sebelum lanjut."
                                    .into(),
                                timestamp_unix_ms: now_ms,
                                is_chat: false,
                                accent_hex: "#30D158".into(),
                                chat_id: 0,
                            },
                            now_ms,
                        );
                        play_alert_chime(self.settings.sfx_enabled);
                        spawn_native_windows_toast(
                            format!("focus_done_{}", now_ms),
                            "Sesi Fokus Selesai!".into(),
                            Some("Kerja bagus! Istirahatkan mata sejenak sebelum lanjut.".into()),
                            true,
                        );
                        self.sync_target_shape();
                    } else if self.sm.current_surface == IslandSurface::FocusTimerPanel {
                        self.dirty = true;
                    }
                }
            }

            // Bot companion, 45m wellness reminder & optional Pure Rust Auto Studio Lock on idle
            let idle_sec = get_system_idle_seconds();
            if idle_sec < 5.0 {
                self.idle_lock_triggered = false;
            }
            if !self.benchmark_mode
                && self.settings.auto_studio_lock_idle_sec > 0
                && !self.idle_lock_triggered
                && !self.keep_awake_active
                && !self.fullscreen_hidden
                && !self.is_modal_active()
                && !self.lock_screen.is_open()
                && !self.is_typing()
                && idle_sec >= self.settings.auto_studio_lock_idle_sec as f64
            {
                self.idle_lock_triggered = true;
                let custom_wp = self.custom_wallpaper_opt().map(|s| s.to_string());
                self.lock_screen.open(&self.data_dir, custom_wp.as_deref());
            }
            let wellness_due = self.bot_companion.update_tick(
                idle_sec,
                now_ms,
                self.settings.living_bot_enabled,
                self.settings.wellness_reminder_enabled,
            );
            if wellness_due && self.settings.device_alerts_enabled {
                self.sm.push_device_alert(create_wellness_reminder(now_ms), now_ms);
                play_alert_chime(self.settings.sfx_enabled);
                spawn_native_windows_toast(
                    format!("wellness_{}", now_ms),
                    "Pengingat Istirahat 45 Menit".into(),
                    Some("Lepaskan pandangan dari layar sejenak & minum air putih.".into()),
                    true,
                );
                self.sync_target_shape();
            }

            if self.settings.auto_hide_fullscreen {
                let fs = is_foreground_fullscreen(self.hwnd);
                if fs != self.fullscreen_hidden {
                    self.fullscreen_hidden = fs;
                    self.send_svc(ServiceCommand::SetHiddenLowPower(fs));
                    self.dirty = true;
                }
            } else if self.fullscreen_hidden {
                self.fullscreen_hidden = false;
                self.send_svc(ServiceCommand::SetHiddenLowPower(false));
                self.dirty = true;
            }

            if self.sm.current_surface == IslandSurface::AgentApproval {
                self.dirty = true;
            }
            if !self.benchmark_mode && self.settings.replace_taskbar {
                self.taskbar.enforce_hidden_if_needed();
            }
            // Self-heal Notch visibility & HWND_TOPMOST Z-order if externally hidden or occluded by another topmost window
            let should_be_visible_now =
                self.settings.notch_visible && !self.fullscreen_hidden && !self.lock_screen.is_open();
            if should_be_visible_now && !self.hwnd.0.is_null() {
                unsafe {
                    if !IsWindowVisible(self.hwnd).as_bool() {
                        self.visible_on_screen = false;
                        self.dirty = true;
                    } else if !self.is_modal_active()
                        && now_ms - self.last_zorder_check_ms >= 1_200
                    {
                        self.last_zorder_check_ms = now_ms;
                        if is_window_demoted_or_occluded(self.hwnd) {
                            ensure_window_topmost(self.hwnd);
                        }
                    }
                }
            }
            if !self.benchmark_mode
                && self.settings.tiling_enabled
                && now_ms - self.last_tiling_tick_ms >= 650
            {
                self.last_tiling_tick_ms = now_ms;
                self.tiling.tick_and_apply(&self.settings, false);
            }
            if !self.benchmark_mode
                && self.settings.dynamic_wallpaper_accent
                && now_ms - self.last_wallpaper_check_ms >= 5000
            {
                self.last_wallpaper_check_ms = now_ms;
                self.sync_wallpaper_accent(false);
            }
            // Lazy whole-drive non-admin compact file index: initial build 4s after startup, refresh every 15m
            if !self.benchmark_mode {
                let elapsed_boot = self.start_instant.elapsed().as_secs();
                let due_initial = self.last_file_index_ms == 0 && elapsed_boot >= 4;
                let due_refresh = self.last_file_index_ms > 0
                    && now_ms - self.last_file_index_ms >= 15 * 60 * 1000;
                if due_initial || due_refresh {
                    self.last_file_index_ms = now_ms;
                    self.file_index.trigger_rebuild();
                }
            }
        }

        // State machine tick
        let typing = self.is_typing();
        let prev_surface = self.sm.current_surface;
        let prev_notif_id = self.sm.active_notification.as_ref().map(|n| n.id.clone());
        let prev_notif_is_chat = self.sm.active_notification.as_ref().map(|n| n.is_chat);
        let prev_chat_hist_len = self.sm.active_chat_history().len();
        let prev_queue_state = (
            self.sm.notif_queue_pos(),
            self.sm.notif_queue_len(),
            self.sm.unread_chat_count(),
        );
        self.sm.tick(now_ms, &self.settings, typing || self.is_modal_active());
        self.sync_reply_draft_for_active_notif();
        if let Some(sw) = &mut self.settings_win {
            sw.sync_td_status(&self.d2d, &self.settings, &self.td_status);
        }
        if let Some(tw) = &mut self.tg_login_win {
            tw.sync_td_status(&self.d2d, &self.settings.palette().accent_hex, &self.td_status);
        }

        let cur_notif_id = self.sm.active_notification.as_ref().map(|n| n.id.clone());
        let cur_notif_is_chat = self.sm.active_notification.as_ref().map(|n| n.is_chat);
        let cur_chat_hist_len = self.sm.active_chat_history().len();
        let cur_queue_state = (
            self.sm.notif_queue_pos(),
            self.sm.notif_queue_len(),
            self.sm.unread_chat_count(),
        );
        if self.sm.current_surface != prev_surface
            || cur_notif_is_chat != prev_notif_is_chat
            || cur_chat_hist_len != prev_chat_hist_len
        {
            self.sync_target_shape();
        } else if cur_notif_id != prev_notif_id || cur_queue_state != prev_queue_state {
            self.dirty = true;
        }
        if matches!(
            self.sm.current_surface,
            IslandSurface::NotifExpanded | IslandSurface::NotifCompact
        ) && (self.sm.notification_progress as f32 - self.view.notif_progress).abs() > 0.015
        {
            self.dirty = true;
        }
        if typing && slow {
            self.dirty = true;
        }
        // Keep media panel progress bar / FFT buttery-smooth (~25 FPS) while visible
        if self.view.is_music_playing
            && matches!(
                self.sm.current_surface,
                IslandSurface::MediaPill | IslandSurface::MediaPanel
            )
        {
            self.dirty = true;
        }

        // Fast 40ms cursor edge-wake & instant cursor-away tuck
        if let Some((px, py)) = get_cursor_pos_px() {
            let screen = get_primary_screen_info();
            let scale = screen.dpi_scale.max(0.5) as f64;
            let cx_dip = px as f64 / scale;
            let cy_dip = py as f64 / scale;
            let local_y_dip = cy_dip - screen.top_px as f64 / scale;

            // Compute target-aware pill rect so opening spring animations never bounce-shut mid-glide
            let target_shape = self.sm.compute_shape(&self.settings);
            let effective_pill = if self.sm.current_surface == IslandSurface::Tucked {
                self.hits.main_pill
            } else {
                let target_top = compute_notch_top_y(target_shape.height, self.settings.notch_style);
                effective_auto_tuck_pill(
                    self.hits.main_pill,
                    CANVAS_W_DIP as f32,
                    target_shape.width,
                    target_shape.height,
                    target_top,
                )
            };

            if self.sm.current_surface == IslandSurface::Tucked
                && self.settings.notch_visible
                && !self.fullscreen_hidden
                && !self.lock_screen.is_open()
            {
                if should_wake_from_top_edge(
                    cx_dip,
                    local_y_dip,
                    screen.left_dip(),
                    screen.width_dip(),
                    is_left_mouse_button_down(),
                ) {
                    self.sm.untuck(now_ms);
                    ensure_window_topmost(self.hwnd);
                    self.sync_target_shape();
                }
            } else if should_auto_tuck_on_cursor_away(
                self.sm.current_surface,
                self.settings.notch_auto_hide,
                typing || self.is_modal_active() || self.sm.current_surface == IslandSurface::CommandBar,
                cx_dip,
                local_y_dip,
                self.win_left_dip,
                effective_pill,
                self.hits.split_pill,
            ) {
                self.sm.tuck();
                self.sync_target_shape();
            } else if self.sm.current_surface != IslandSurface::Tucked {
                let local_x = (cx_dip - self.win_left_dip) as f32;
                let local_y = local_y_dip as f32;
                let hovered = is_point_inside_island(
                    local_x,
                    local_y,
                    effective_pill,
                    self.hits.split_pill,
                );
                let prev = self.sm.current_surface;
                self.sm.set_hovered(hovered, now_ms);
                if self.sm.current_surface != prev {
                    self.sync_target_shape();
                }

                // Only track cursor eye-gaze & re-render on surfaces that actually draw the bot
                if self.settings.living_bot_enabled
                    && matches!(
                        self.sm.current_surface,
                        IslandSurface::Idle
                            | IslandSurface::HoverPeek
                            | IslandSurface::AgentPill
                            | IslandSurface::DeviceAlert
                    )
                {
                    let center_x = self.win_left_dip + CANVAS_W_DIP as f64 * 0.5;
                    let next_lx = ((cx_dip - center_x) / 280.0).clamp(-1.0, 1.0) as f32;
                    let next_ly = ((local_y_dip - 24.0) / 240.0).clamp(-1.0, 1.0) as f32;
                    if (next_lx - self.view.look_x).abs() > 0.05
                        || (next_ly - self.view.look_y).abs() > 0.05
                    {
                        self.view.look_x = next_lx;
                        self.view.look_y = next_ly;
                        self.dirty = true;
                    }
                }
            }
        }

        let should_be_visible =
            self.settings.notch_visible && !self.fullscreen_hidden && !self.lock_screen.is_open();
        if self.dirty || (should_be_visible && !self.visible_on_screen) {
            self.render_now();
        }

        self.tick_dock();
        self.tick_aux_windows();
        // Re-check immediately after tick_aux_windows in case Lock Screen / Boot Intro just closed!
        let should_be_visible_after =
            self.settings.notch_visible && !self.fullscreen_hidden && !self.lock_screen.is_open();
        if self.dirty || (should_be_visible_after && !self.visible_on_screen) {
            self.render_now();
        }
        self.ensure_anim_timer();
    }

    fn active_theme(&self) -> CustomTheme {
        self.themes
            .iter()
            .find(|t| t.id.eq_ignore_ascii_case(&self.settings.active_theme_id))
            .cloned()
            .unwrap_or_else(CustomTheme::obsidian_atelier)
    }

    fn push_quick_toast(&mut self, title: &str, msg: &str) {
        let accent = self.settings.accent_hex.clone();
        self.push_quick_toast_accent(title, msg, &accent);
    }

    fn push_quick_toast_accent(&mut self, title: &str, msg: &str, accent_hex: &str) {
        let now = now_unix_ms();
        self.sm.push_notification(
            NotificationItem {
                id: format!("atelier_{}", now),
                app_name: "Atelier".into(),
                primary_app_id: "IslandNativeV3".into(),
                sender: title.into(),
                message: msg.into(),
                timestamp_unix_ms: now,
                is_chat: false,
                accent_hex: accent_hex.to_string(),
                chat_id: 0,
            },
            now,
        );
        self.sync_target_shape();
        self.render_now();
    }

    fn action_pin_foreground_window(&mut self) {
        if let Some((title, pinned)) = toggle_foreground_always_on_top() {
            play_click(self.settings.sfx_enabled);
            self.push_quick_toast(
                if pinned { "Always On Top Aktif" } else { "Always On Top Dilepas" },
                &title,
            );
        }
    }

    fn action_toggle_keep_awake(&mut self) {
        self.keep_awake_active = !self.keep_awake_active;
        set_keep_awake(self.keep_awake_active);
        play_click(self.settings.sfx_enabled);
        self.push_quick_toast(
            if self.keep_awake_active { "Mode Anti-Tidur Aktif" } else { "Mode Anti-Tidur Nonaktif" },
            if self.keep_awake_active {
                "Layar & PC tetap menyala (Caffeine ON)"
            } else {
                "Pengaturan sleep Windows kembali normal"
            },
        );
    }

    fn action_pick_color_hex(&mut self) {
        if let Some(hex) = pick_color_under_cursor_hex() {
            let _ = write_clipboard_text(&hex);
            play_click(self.settings.sfx_enabled);
            self.push_quick_toast_accent(
                &format!("Color Picker: {}", hex),
                "Kode warna #HEX disalin ke clipboard",
                &hex,
            );
        }
    }

    fn sync_wallpaper_accent(&mut self, force: bool) {
        if let Some(hex) = self.wallpaper_watcher.poll_changed_accent(force) {
            if !self.settings.accent_hex.eq_ignore_ascii_case(&hex) {
                self.settings.accent_hex = hex.clone();
                let _ = self.settings.save_to(&self.settings_path);
                self.apply_live_settings();
                if force {
                    self.push_quick_toast("Aksen Wallpaper Tersinkron", &format!("Warna aksen diperbarui ke {}", hex));
                }
            }
        }
    }

    fn cycle_json_theme(&mut self) {
        let themes_dir = self.data_dir.join("themes");
        self.themes = CustomTheme::load_all_from_dir(&themes_dir);
        if self.themes.is_empty() {
            return;
        }
        let cur = self
            .themes
            .iter()
            .position(|t| t.id.eq_ignore_ascii_case(&self.settings.active_theme_id))
            .unwrap_or(0);
        let next = &self.themes[(cur + 1) % self.themes.len()];
        self.settings.active_theme_id = next.id.clone();
        if !self.settings.dynamic_wallpaper_accent {
            self.settings.accent_hex = next.accent_hex.clone();
        }
        let name = next.name.clone();
        let _ = self.settings.save_to(&self.settings_path);
        self.apply_atelier_wallpaper_state();
        self.apply_live_settings();
        if let Some(sw) = &mut self.settings_win {
            sw.repaint(&self.d2d, &self.settings, &self.td_status);
        }
        self.push_quick_toast("Tema JSON Aktif", &name);
    }

    fn is_modal_active(&self) -> bool {
        self.modal_open || self.pending_wp_pick.is_some() || self.pending_td_dll_pick.is_some()
    }

    fn custom_wallpaper_opt(&self) -> Option<&str> {
        if !self.settings.atelier_wallpaper_enabled {
            return None;
        }
        let p = self.settings.custom_wallpaper_path.trim();
        if !p.is_empty() && std::path::Path::new(p).is_file() {
            Some(p)
        } else {
            None
        }
    }

    fn prune_stale_custom_wallpapers(&self, keep_path: &str) {
        let wp_dir = self.data_dir.join("themes");
        let keep_name = std::path::Path::new(keep_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if let Ok(rd) = std::fs::read_dir(&wp_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("custom-wallpaper-")
                    && name.ends_with(".png")
                    && name != keep_name
                {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    fn apply_atelier_wallpaper_state(&mut self) {
        if self.benchmark_mode {
            return;
        }
        let my_gen = self.wp_apply_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let gen_ref = Arc::clone(&self.wp_apply_gen);
        if self.settings.atelier_wallpaper_enabled {
            if self.settings.original_wallpaper_backup.trim().is_empty() {
                if let Some(cur) = get_active_wallpaper_path() {
                    let cur_low = cur.to_ascii_lowercase();
                    if !cur_low.contains("atelier-wp-") && !cur_low.contains("custom-wallpaper-") {
                        self.settings.original_wallpaper_backup = cur;
                        let _ = self.settings.save_to(&self.settings_path);
                    }
                }
            }

            // Custom user-picked HD lossless PNG takes priority for BOTH Desktop & Windows 11 Lock Screen
            // while preserving the active theme layout (e.g. retro-vintage monitor/calendar/laptop).
            if let Some(custom_wp) = self.custom_wallpaper_opt().map(|s| s.to_string()) {
                std::thread::spawn(move || {
                    if gen_ref.load(Ordering::SeqCst) != my_gen {
                        return;
                    }
                    let _ = set_windows_wallpaper(&custom_wp);
                    if gen_ref.load(Ordering::SeqCst) != my_gen {
                        return;
                    }
                    let _ = set_windows_lockscreen_wallpaper(&custom_wp);
                });
                return;
            }

            let theme = self.active_theme();
            let wp_dir = self.data_dir.join("themes");
            if theme.id.eq_ignore_ascii_case("pixel-lab")
                || theme.id.eq_ignore_ascii_case("retro-vintage")
            {
                self.settings.accent_hex = theme.accent_hex.clone();
            }
            // Perform WIC PNG upscale + WinRT LockScreen sync off the UI thread so WM_CREATE stays instant.
            let theme_bg = theme.clone();
            std::thread::spawn(move || unsafe {
                use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                if gen_ref.load(Ordering::SeqCst) == my_gen {
                    let applied = apply_atelier_wallpaper(&theme_bg, &wp_dir);
                    if gen_ref.load(Ordering::SeqCst) == my_gen {
                        let lock_img = if theme_bg.id.eq_ignore_ascii_case("retro-vintage") {
                            Some(wp_dir.join("retro-vintage-lockscreen.png"))
                        } else if theme_bg.id.eq_ignore_ascii_case("pixel-lab") {
                            Some(wp_dir.join("pixel-lab-lockscreen.png"))
                        } else {
                            None
                        };
                        if let Some(ref li) = lock_img {
                            if li.is_file() {
                                let _ = set_windows_lockscreen_wallpaper(&li.to_string_lossy());
                            } else if let Some(ref wp_path) = applied {
                                let _ = set_windows_lockscreen_wallpaper(&wp_path.to_string_lossy());
                            }
                        } else if let Some(ref wp_path) = applied {
                            let _ = set_windows_lockscreen_wallpaper(&wp_path.to_string_lossy());
                        }
                    }
                }
                if hr.is_ok() {
                    CoUninitialize();
                }
            });
            if !theme.id.eq_ignore_ascii_case("pixel-lab")
                && !theme.id.eq_ignore_ascii_case("retro-vintage")
                && self.settings.dynamic_wallpaper_accent
            {
                self.sync_wallpaper_accent(false);
            }
        } else if !self.settings.original_wallpaper_backup.trim().is_empty() {
            let backup = self.settings.original_wallpaper_backup.clone();
            std::thread::spawn(move || {
                if gen_ref.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                let _ = set_windows_wallpaper(&backup);
                if gen_ref.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                let _ = set_windows_lockscreen_wallpaper(&backup);
            });
        }
    }

    fn apply_clean_desktop_state(&mut self) {
        if self.benchmark_mode {
            return;
        }
        let _ = set_desktop_icons_hidden(self.settings.clean_desktop_icons);
    }

    fn start_screen_ocr_overlay(&mut self) {
        self.pending_ocr_rect = None;
        if self.ocr_overlay.is_some() {
            self.ocr_overlay = None;
            return;
        }
        self.launcher_win = None;
        self.set_active_field(ActiveField::None);
        self.sm.open_panel(0, now_unix_ms());
        self.sync_target_shape();
        self.render_now();
        self.ocr_overlay = OcrOverlayHost::open();
    }

    fn toggle_atelier_lens(&mut self) {
        if self.launcher_win.is_some() {
            self.launcher_win = None;
            return;
        }
        self.open_atelier_lens_with_filter(0);
    }

    fn record_frecency_visit(&mut self, key: &str, label: &str, kind: FrecencyKind) {
        let now_sec = (now_unix_ms().max(0) / 1000) as u64;
        self.frecency.record_visit(key, label, kind, now_sec);
        let gen = self
            .frecency_save_gen
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let save_gen = std::sync::Arc::clone(&self.frecency_save_gen);
        let save_lock = std::sync::Arc::clone(&self.frecency_save_lock);
        let path = self.data_dir.join("v3-frecency.json");
        let snapshot = self.frecency.clone();
        let _ = std::thread::Builder::new()
            .name("island-frecency-save".into())
            .spawn(move || {
                let _guard = save_lock.lock();
                if save_gen.load(std::sync::atomic::Ordering::SeqCst) != gen {
                    return;
                }
                let _ = snapshot.save_to(&path);
            });
    }

    fn open_atelier_lens_with_filter(&mut self, initial_filter: usize) {
        if self.launcher_apps_cache.is_empty() {
            self.launcher_apps_cache = scan_start_menu_apps();
        }
        if !self.benchmark_mode
            && self.file_index.indexed_count() == 0
            && !self.file_index.is_building()
        {
            self.last_file_index_ms = now_unix_ms();
            self.file_index.trigger_rebuild();
        }
        let fg = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize
        };
        let windows_live: Vec<IndexedWindow> = enumerate_visible_windows()
            .into_iter()
            .map(|(hwnd, title, exe_path)| {
                let app_name = std::path::Path::new(&exe_path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("App")
                    .to_string();
                IndexedWindow {
                    hwnd,
                    title,
                    app_name,
                    exe_path,
                    is_foreground: hwnd == fg,
                }
            })
            .collect();
        let remotes = scan_remote_targets();
        let theme = self.active_theme();
        self.launcher_win = LauncherWindowHost::open(
            &self.d2d,
            self.launcher_apps_cache.clone(),
            remotes,
            windows_live,
            self.file_index.clone(),
            self.frecency.clone(),
            initial_filter,
            self.settings.tiling_enabled,
            self.settings.tiling_layout,
            theme,
            self.settings.accent_hex.clone(),
            self.settings.language,
        );
    }

    fn toggle_tiling_enabled(&mut self) {
        self.settings.tiling_enabled = !self.settings.tiling_enabled;
        let _ = self.settings.save_to(&self.settings_path);
        if self.settings.tiling_enabled {
            self.tiling.tick_and_apply(&self.settings, true);
            let lbl = self.settings.tiling_layout.label();
            self.push_quick_toast(
                "Tiling WM Aktif",
                &format!("Layout {} · {} jendela tertata", lbl, self.tiling.managed_count()),
            );
        } else {
            self.tiling.restore_all();
            self.push_quick_toast("Tiling WM Nonaktif", "Jendela dikembalikan ke ukuran & posisi bebas");
        }
        self.apply_live_settings();
    }

    fn set_tiling_layout(&mut self, layout: TileLayout) {
        self.settings.tiling_layout = layout;
        let _ = self.settings.save_to(&self.settings_path);
        if self.settings.tiling_enabled {
            self.tiling.tick_and_apply(&self.settings, true);
            self.push_quick_toast(
                &format!("Layout Tiling: {}", layout.label()),
                &format!("{} jendela ditata ulang otomatis", self.tiling.managed_count()),
            );
        } else {
            self.push_quick_toast(
                &format!("Preset Layout: {}", layout.label()),
                "Mode Bebas aktif (jendela tidak dipotong otomatis)",
            );
        }
        self.apply_live_settings();
    }

    fn open_settings_window(&mut self) {
        if let Some(sw) = &self.settings_win {
            sw.focus();
            return;
        }
        self.settings_win = SettingsWindowHost::open(&self.d2d, &self.settings, &self.td_status);
    }

    fn open_ops_window(&mut self) {
        if let Some(ow) = &self.ops_win {
            ow.focus();
            return;
        }
        self.send_svc(ServiceCommand::UpdateOpsSettings {
            auto_trim_enabled: self.settings.ops_auto_trim_enabled,
            threshold_pct: self.settings.ops_ram_trim_threshold_pct,
            cooldown_sec: self.settings.ops_ram_trim_cooldown_sec,
        });
        self.send_svc(ServiceCommand::SetOpsWindowOpen(true));
        let bundle = OpsDataBundle {
            hardware: &self.view.hardware,
            ops: &self.ops_status,
            startup_items: &self.ops_startup_items,
            service_items: &self.ops_service_items,
            file_locks: &self.ops_file_locks,
            lock_error: &self.ops_lock_error,
            ports: &self.ops_ports,
            rollback_entries: &self.ops_rollback_entries,
        };
        self.ops_win = OpsManagerWindowHost::open(&self.d2d, &self.settings, &bundle);
    }

    fn open_tg_login_window(&mut self) {
        if let Some(tw) = &self.tg_login_win {
            tw.focus();
            return;
        }
        let accent = self.settings.palette().accent_hex;
        self.tg_login_win = TgLoginWindowHost::open(&self.d2d, &accent, &self.td_status);
    }

    fn apply_live_settings(&mut self) {
        self.taskbar.set_hidden(self.settings.replace_taskbar);
        if !self.settings.notch_auto_hide && self.sm.current_surface == IslandSurface::Tucked {
            self.sm.untuck(now_unix_ms());
        }
        if let Some(dock) = &mut self.dock {
            dock.mark_dirty();
        }
        if let Some(w) = &mut self.desktop_widget {
            w.mark_dirty();
        }
        if let Some(n) = &mut self.desktop_notes {
            n.mark_dirty();
        }
        if !self.benchmark_mode {
            if self.settings.tiling_enabled {
                self.tiling.tick_and_apply(&self.settings, true);
            } else {
                self.tiling.restore_all();
            }
        }
        self.sync_target_shape();
        self.render_now();
    }

    fn tick_aux_windows(&mut self) {
        // Poll async background custom wallpaper picker + WIC lossless PNG converter (zero UI freeze / zero re-entrancy)
        if let Some(rx) = self.pending_wp_pick.take() {
            match rx.try_recv() {
                Ok(picked_res) => {
                    match picked_res {
                        Some(Ok((saved_png, label))) => {
                            // Live preview without deleting original_settings's custom PNG until Save!
                            self.settings.custom_wallpaper_path = saved_png.clone();
                            self.settings.atelier_wallpaper_enabled = true;
                            self.apply_atelier_wallpaper_state();
                            self.apply_live_settings();
                            if let Some(sw) = &mut self.settings_win {
                                sw.repaint(&self.d2d, &self.settings, &self.td_status);
                                self.push_quick_toast(
                                    "Wallpaper HD Diterapkan",
                                    &format!("{} → Desktop & Lock Screen (klik Simpan)", label),
                                );
                            } else {
                                // Settings window was closed before dialog finished -> commit & prune cleanly
                                let _ = self.settings.save_to(&self.settings_path);
                                self.prune_stale_custom_wallpapers(&saved_png);
                                self.push_quick_toast(
                                    "Wallpaper HD Disimpan",
                                    &format!("{} → Desktop & Lock Screen (PNG lossless)", label),
                                );
                            }
                        }
                        Some(Err(())) => {
                            self.push_quick_toast(
                                "Gagal Memproses Gambar",
                                "Format gambar tidak didukung atau file terlalu besar/rusak",
                            );
                        }
                        None => {}
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.pending_wp_pick = Some(rx);
                }
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
        }

        // Poll async background TDLib DLL importer (zero UI freeze / zero re-entrancy)
        if let Some(rx) = self.pending_td_dll_pick.take() {
            match rx.try_recv() {
                Ok(picked_res) => {
                    match picked_res {
                        Some(Ok(count)) => {
                            self.send_svc(ServiceCommand::TdRestartHelper);
                            if let Some(sw) = &mut self.settings_win {
                                sw.repaint(&self.d2d, &self.settings, &self.td_status);
                            }
                            self.push_quick_toast(
                                "TDLib Berhasil Dipasang",
                                &format!(
                                    "{} file DLL disalin — layanan Telegram dimuat ulang otomatis",
                                    count
                                ),
                            );
                        }
                        Some(Err(err)) => {
                            self.push_quick_toast("Gagal Impor tdjson.dll", &err);
                        }
                        None => {}
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.pending_td_dll_pick = Some(rx);
                }
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
        }

        if let Some(mut ow) = self.ops_win.take() {
            let bundle = OpsDataBundle {
                hardware: &self.view.hardware,
                ops: &self.ops_status,
                startup_items: &self.ops_startup_items,
                service_items: &self.ops_service_items,
                file_locks: &self.ops_file_locks,
                lock_error: &self.ops_lock_error,
                ports: &self.ops_ports,
                rollback_entries: &self.ops_rollback_entries,
            };
            let (events, closed) = ow.poll(&self.d2d, &mut self.settings, &bundle);
            if closed {
                self.send_svc(ServiceCommand::SetOpsWindowOpen(false));
            } else {
                ow.sync_data(&self.d2d, &self.settings, &bundle);
                self.ops_win = Some(ow);
            }
            for ev in events {
                match ev {
                    OpsWindowEvent::SettingsChanged => {
                        let _ = self.settings.save_to(&self.settings_path);
                        self.send_svc(ServiceCommand::UpdateOpsSettings {
                            auto_trim_enabled: self.settings.ops_auto_trim_enabled,
                            threshold_pct: self.settings.ops_ram_trim_threshold_pct,
                            cooldown_sec: self.settings.ops_ram_trim_cooldown_sec,
                        });
                    }
                    OpsWindowEvent::RefreshAll => self.send_svc(ServiceCommand::RefreshOpsLists),
                    OpsWindowEvent::TrimRamNow => {
                        self.send_svc(ServiceCommand::TrimRamNow { automatic: false })
                    }
                    OpsWindowEvent::InstallService => {
                        self.send_svc(ServiceCommand::InstallIslandService)
                    }
                    OpsWindowEvent::UninstallService => {
                        self.send_svc(ServiceCommand::UninstallIslandService)
                    }
                    OpsWindowEvent::ToggleStartup(id) => {
                        self.send_svc(ServiceCommand::ToggleStartupItem(id))
                    }
                    OpsWindowEvent::ToggleServiceRun(name) => {
                        self.send_svc(ServiceCommand::ToggleServiceRun(name))
                    }
                    OpsWindowEvent::CycleServiceStart(name) => {
                        self.send_svc(ServiceCommand::CycleServiceStart(name))
                    }
                    OpsWindowEvent::RestoreRollback(id) => {
                        self.send_svc(ServiceCommand::RestoreRollbackEntry(id))
                    }
                    OpsWindowEvent::QueryFileLocks(p) => {
                        self.send_svc(ServiceCommand::QueryFileLocks(p))
                    }
                    OpsWindowEvent::RefreshPorts(f) => {
                        self.send_svc(ServiceCommand::RefreshPorts(f))
                    }
                    OpsWindowEvent::CloseTcpPort {
                        local_ip,
                        local_port,
                        remote_ip,
                        remote_port,
                    } => self.send_svc(ServiceCommand::CloseTcpPort {
                        local_ip,
                        local_port,
                        remote_ip,
                        remote_port,
                    }),
                    OpsWindowEvent::KillProcessGroup(proc_name) => {
                        self.send_svc(ServiceCommand::KillProcessGroup(proc_name))
                    }
                }
            }
        }

        if let Some(mut sw) = self.settings_win.take() {
            let (events, closed) = sw.poll(&self.d2d, &mut self.settings, &self.td_status);
            if !closed {
                self.settings_win = Some(sw);
            }
            for ev in events {
                match ev {
                    SettingsWindowEvent::LiveChanged => {
                        self.apply_live_settings();
                    }
                    SettingsWindowEvent::Saved => {
                        let _ = self.settings.save_to(&self.settings_path);
                        let keep = self.settings.custom_wallpaper_path.clone();
                        self.prune_stale_custom_wallpapers(&keep);
                        if !self.benchmark_mode {
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = set_startup_enabled(
                                    self.settings.start_with_windows,
                                    &exe.to_string_lossy(),
                                );
                            }
                        }
                        self.apply_live_settings();
                    }
                    SettingsWindowEvent::Cancelled(orig) => {
                        let wp_changed = self.settings.custom_wallpaper_path != orig.custom_wallpaper_path
                            || self.settings.atelier_wallpaper_enabled != orig.atelier_wallpaper_enabled
                            || self.settings.active_theme_id != orig.active_theme_id;
                        self.settings = orig;
                        let keep = self.settings.custom_wallpaper_path.clone();
                        self.prune_stale_custom_wallpapers(&keep);
                        let _ = self.settings.save_to(&self.settings_path);
                        if wp_changed {
                            self.apply_atelier_wallpaper_state();
                        }
                        self.apply_live_settings();
                    }
                    SettingsWindowEvent::TestNotif(is_chat) => {
                        self.handle_tray_command(if is_chat {
                            CMD_TEST_CHAT
                        } else {
                            CMD_TEST_GENERAL
                        });
                    }
                    SettingsWindowEvent::TestBurstNotif => {
                        self.handle_tray_command(CMD_TEST_BURST);
                    }
                    SettingsWindowEvent::OpenTgLogin => {
                        self.open_tg_login_window();
                    }
                    SettingsWindowEvent::ImportTdlibDll => {
                        if self.pending_td_dll_pick.is_none() && self.pending_wp_pick.is_none() {
                            let dst_dir = tdlib_install_dir();
                            let (tx, rx) = mpsc::channel();
                            self.pending_td_dll_pick = Some(rx);
                            std::thread::spawn(move || unsafe {
                                use windows::Win32::System::Com::{
                                    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
                                };
                                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                                // Pass HWND::default() from worker thread to avoid cross-thread AttachThreadInput hazards
                                let res = pick_tdjson_dll_dialog(HWND::default())
                                    .map(|src| import_tdjson_bundle(std::path::Path::new(&src), &dst_dir));
                                let _ = tx.send(res);
                                if hr.is_ok() {
                                    CoUninitialize();
                                }
                            });
                        }
                    }
                    SettingsWindowEvent::OpenTdlibFolder => {
                        let dst_dir = tdlib_install_dir();
                        let _ = std::fs::create_dir_all(&dst_dir);
                        open_shell_uri(&dst_dir.to_string_lossy());
                    }
                    SettingsWindowEvent::OpenTelegramApiPortal => {
                        open_shell_uri("https://my.telegram.org/apps");
                    }
                    SettingsWindowEvent::CycleJsonTheme => {
                        self.cycle_json_theme();
                    }
                    SettingsWindowEvent::PickWallpaperImage => {
                        if self.pending_wp_pick.is_none() && self.pending_td_dll_pick.is_none() {
                            let wp_dir = self.data_dir.join("themes");
                            let out_name = format!("custom-wallpaper-{}.png", now_unix_ms());
                            let (tx, rx) = mpsc::channel();
                            self.pending_wp_pick = Some(rx);
                            std::thread::spawn(move || unsafe {
                                use windows::Win32::System::Com::{
                                    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
                                };
                                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                                // Pass HWND::default() from worker thread to avoid cross-thread AttachThreadInput hazards
                                let res = if let Some(src_path) =
                                    pick_wallpaper_image_dialog(HWND::default())
                                {
                                    let _ = std::fs::create_dir_all(&wp_dir);
                                    let out_path = wp_dir.join(&out_name);
                                    if let Some(saved_png) = prepare_custom_wallpaper_png(
                                        std::path::Path::new(&src_path),
                                        &out_path,
                                    ) {
                                        let label = std::path::Path::new(&src_path)
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("Wallpaper Custom")
                                            .to_string();
                                        Some(Ok((
                                            saved_png.to_string_lossy().into_owned(),
                                            label,
                                        )))
                                    } else {
                                        Some(Err(()))
                                    }
                                } else {
                                    None
                                };
                                let _ = tx.send(res);
                                if hr.is_ok() {
                                    CoUninitialize();
                                }
                            });
                        }
                    }
                    SettingsWindowEvent::ResetWallpaperImage => {
                        // Live preview reset; stale PNGs are pruned cleanly on Saved (so Cancel can roll back!).
                        self.settings.custom_wallpaper_path.clear();
                        self.apply_atelier_wallpaper_state();
                        self.apply_live_settings();
                        if let Some(sw) = &mut self.settings_win {
                            sw.repaint(&self.d2d, &self.settings, &self.td_status);
                        }
                        self.push_quick_toast(
                            "Wallpaper Direset",
                            "Kembali ke gambar bawaan tema aktif (klik Simpan)",
                        );
                    }
                    SettingsWindowEvent::OpenAtelierLens => {
                        self.toggle_atelier_lens();
                    }
                    SettingsWindowEvent::AtelierWallpaperToggled(enabled) => {
                        self.settings.atelier_wallpaper_enabled = enabled;
                        self.apply_atelier_wallpaper_state();
                        let _ = self.settings.save_to(&self.settings_path);
                    }
                    SettingsWindowEvent::CleanDesktopToggled(hidden) => {
                        self.settings.clean_desktop_icons = hidden;
                        self.apply_clean_desktop_state();
                        let _ = self.settings.save_to(&self.settings_path);
                    }
                }
            }
        }

        if self.view.confirm_kill_proc.is_some() && now_unix_ms() > self.confirm_kill_until_ms {
            self.view.confirm_kill_proc = None;
            self.confirm_kill_until_ms = 0;
            self.dirty = true;
        }

        // Poll opt-in Shift+Drag Glass Snap Zones (0 KB RAM when not Shift-dragging!)
        self.tick_shift_drag_snap();

        // Poll lazy Screen OCR region selector overlay & dispatch capture after 60ms DWM settle
        if let Some(mut ov) = self.ocr_overlay.take() {
            let (rect_opt, done) = ov.poll();
            if !done {
                self.ocr_overlay = Some(ov);
            } else if let Some(rc) = rect_opt {
                drop(ov);
                self.pending_ocr_rect = Some((rc, now_unix_ms() + 60));
            }
        }
        if let Some(((x_px, y_px, w_px, h_px), ready_at)) = self.pending_ocr_rect {
            if now_unix_ms() >= ready_at {
                self.pending_ocr_rect = None;
                self.send_svc(ServiceCommand::RunScreenOcr {
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                });
            }
        }

        // Poll Atelier Lens Launcher modal
        if let Some(mut lw) = self.launcher_win.take() {
            let (act, closed) = lw.poll(&self.d2d);
            if !closed {
                self.launcher_win = Some(lw);
            }
            if let Some(a) = act {
                play_click(self.settings.sfx_enabled);
                match a {
                    LauncherAction::OpenFile { path, is_dir } => {
                        let lbl = std::path::Path::new(&path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.clone());
                        let kind = if is_dir {
                            FrecencyKind::Folder
                        } else {
                            FrecencyKind::File
                        };
                        self.record_frecency_visit(&path, &lbl, kind);
                        if is_dir {
                            reveal_path_in_file_manager(&path, true);
                        } else {
                            launch_app(&path);
                        }
                    }
                    LauncherAction::RevealFile { path, is_dir } => {
                        let lbl = std::path::Path::new(&path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.clone());
                        let kind = if is_dir {
                            FrecencyKind::Folder
                        } else {
                            FrecencyKind::File
                        };
                        self.record_frecency_visit(&path, &lbl, kind);
                        reveal_path_in_file_manager(&path, is_dir);
                    }
                    LauncherAction::ShareFileQr(path) => {
                        let lbl = std::path::Path::new(&path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.clone());
                        self.record_frecency_visit(&path, &lbl, FrecencyKind::File);
                        self.send_svc(ServiceCommand::AddShelfFiles(vec![path.clone()]));
                        self.send_svc(ServiceCommand::StartQrShare(path));
                        self.view.shelf_show_clipboard = false;
                        self.open_panel_with_side_effects(4, now_unix_ms());
                        self.sync_target_shape();
                        self.render_now();
                    }
                    LauncherAction::FocusWindow(h) => {
                        focus_hwnd(HWND(h as *mut std::ffi::c_void));
                    }
                    LauncherAction::LaunchRemote { kind, target } => {
                        let prefix = match kind {
                            island_core::launcher_index::RemoteKind::Rdp => "rdp:",
                            island_core::launcher_index::RemoteKind::Ssh => "ssh:",
                        };
                        self.record_frecency_visit(
                            &format!("{}{}", prefix, target),
                            &target,
                            FrecencyKind::Remote,
                        );
                        if !launch_remote_target(kind, &target) {
                            self.push_quick_toast(
                                "Gagal Membuka Remote",
                                &format!("Target tidak ditemukan: {}", target),
                            );
                        }
                    }
                    LauncherAction::LaunchPath(p) => {
                        let lbl = std::path::Path::new(&p)
                            .file_stem()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| p.clone());
                        self.record_frecency_visit(&p, &lbl, FrecencyKind::App);
                        launch_app(&p);
                    }
                    LauncherAction::CopyText(t) => {
                        let _ = write_clipboard_text(&t);
                    }
                    LauncherAction::RunShell(c) => run_shell_command(&c),
                    LauncherAction::WebSearch(q) => {
                        let url = format!("https://www.google.com/search?q={}", url_encode(&q));
                        open_shell_uri(&url);
                    }
                    LauncherAction::Power(p) => execute_power_action(&p),
                    LauncherAction::TilingToggle => self.toggle_tiling_enabled(),
                    LauncherAction::TilingCycle => {
                        self.set_tiling_layout(self.settings.tiling_layout.next());
                    }
                    LauncherAction::TilingSet(l) => self.set_tiling_layout(l),
                    LauncherAction::ToggleWidgets => {
                        self.settings.desktop_widgets_enabled = !self.settings.desktop_widgets_enabled;
                        let _ = self.settings.save_to(&self.settings_path);
                        self.apply_live_settings();
                    }
                    LauncherAction::SyncWallpaperAccent => self.sync_wallpaper_accent(true),
                    LauncherAction::OpenSettings => self.open_settings_window(),
                    LauncherAction::PinTopWindow => self.action_pin_foreground_window(),
                    LauncherAction::ToggleKeepAwake => self.action_toggle_keep_awake(),
                    LauncherAction::PickColorHex => self.action_pick_color_hex(),
                    LauncherAction::CleanTemp => {
                        self.send_svc(ServiceCommand::CleanTempCache);
                    }
                    LauncherAction::StartScreenOcr => {
                        self.start_screen_ocr_overlay();
                    }
                    LauncherAction::StripClipboardPlainText => {
                        self.send_svc(ServiceCommand::StripClipboardToPlainText);
                    }
                    LauncherAction::SaveObsidianNote(txt) => {
                        self.send_svc(ServiceCommand::SaveObsidianNote(txt));
                    }
                }
            }
        }

        // Tick Atelier Canvas Desktop Widgets
        if let Some(mut dw) = self.desktop_widget.take() {
            let theme = self.active_theme();
            let act = dw.tick(
                &self.d2d,
                &mut self.settings,
                self.fullscreen_hidden,
                &self.view.clock_text,
                &self.view.weather,
                &self.view.hardware,
                &self.view.media,
                self.tiling.managed_count(),
                &theme,
            );
            self.desktop_widget = Some(dw);
            match act {
                DesktopWidgetAction::CycleLayout => {
                    if self.settings.tiling_enabled {
                        self.set_tiling_layout(self.settings.tiling_layout.next());
                    } else {
                        self.toggle_atelier_lens();
                    }
                }
                DesktopWidgetAction::CycleTheme => self.cycle_json_theme(),
                DesktopWidgetAction::MediaTogglePlay => {
                    self.send_svc(ServiceCommand::MediaTogglePlay);
                }
                DesktopWidgetAction::SavePosition => {
                    let _ = self.settings.save_to(&self.settings_path);
                }
                DesktopWidgetAction::None => {}
            }
        }

        // Tick Atelier Desk Notes (clickable desktop files & apps card)
        if let Some(mut dn) = self.desktop_notes.take() {
            let theme = self.active_theme();
            let act = dn.tick(&self.d2d, &mut self.settings, self.fullscreen_hidden, &theme);
            self.desktop_notes = Some(dn);
            match act {
                DesktopNotesAction::ToggleCleanDesktop => {
                    self.settings.clean_desktop_icons = !self.settings.clean_desktop_icons;
                    self.apply_clean_desktop_state();
                    let _ = self.settings.save_to(&self.settings_path);
                    self.apply_live_settings();
                    self.push_quick_toast(
                        if self.settings.clean_desktop_icons {
                            "Clean Desktop Aktif"
                        } else {
                            "Ikon Desktop Ditampilkan"
                        },
                        "File asli desktop tetap aman & dapat dibuka lewat Catatan Desktop",
                    );
                }
                DesktopNotesAction::SavePosition => {
                    let _ = self.settings.save_to(&self.settings_path);
                }
                DesktopNotesAction::OpenedItem(name) => {
                    play_click(self.settings.sfx_enabled);
                    self.push_quick_toast("Membuka dari Catatan Desktop", &name);
                }
                DesktopNotesAction::PinToDock(path) => {
                    if !self.settings.dock_pins.iter().any(|p| p.eq_ignore_ascii_case(&path))
                        && self.settings.dock_pins.len() < 14
                    {
                        self.settings.dock_pins.push(path);
                        let _ = self.settings.save_to(&self.settings_path);
                        self.apply_live_settings();
                        self.push_quick_toast("Disematkan ke Dock", "Aplikasi ditambahkan ke macOS Glass Dock");
                    }
                }
                DesktopNotesAction::ResetAllWidgetPositions => {
                    self.settings.widget_pos_x = -1;
                    self.settings.widget_pos_y = -1;
                    self.settings.notes_apps_x = -1;
                    self.settings.notes_apps_y = -1;
                    self.settings.notes_docs_x = -1;
                    self.settings.notes_docs_y = -1;
                    self.settings.notes_folders_x = -1;
                    self.settings.notes_folders_y = -1;
                    let _ = self.settings.save_to(&self.settings_path);
                    self.apply_live_settings();
                    self.push_quick_toast("Posisi Widget Direset", "Semua widget kembali ke tata letak awal");
                }
                DesktopNotesAction::None => {}
            }
        }

        // Tick Animated Studio Lock Screen & Retro-Futuristic Boot/Login Intro (0 KB RAM / 0% CPU when closed)
        let lock_open = self.lock_screen.is_open();
        if lock_open {
            self.sync_service_hints();
            if self.visible_on_screen {
                self.render_now();
            }
            match self.lock_screen.tick(
                &self.d2d,
                &self.settings,
                &self.view.clock_text,
                &self.view.weather,
                &self.view.hardware,
                &self.view.media,
                self.wifi_online,
                self.view.battery_percent,
                self.view.is_charging,
                self.view.has_battery,
                self.sm.unread_chat_count(),
                self.view.audio_energy,
                &self.view.fft_bands,
            ) {
                LockScreenAction::Unlocked => {
                    self.sync_service_hints();
                    self.dirty = true;
                    self.on_session_unlocked(false);
                }
                LockScreenAction::IntroFinished { cold_boot } => {
                    self.last_login_intro_ms = now_unix_ms();
                    self.sync_service_hints();
                    self.dirty = true;
                    self.on_session_unlocked(cold_boot);
                }
                LockScreenAction::LockWindows => {
                    self.sync_service_hints();
                    self.dirty = true;
                    execute_power_action("lock");
                }
                LockScreenAction::MediaTogglePlay => {
                    self.send_svc(ServiceCommand::MediaTogglePlay);
                }
                LockScreenAction::None => {}
            }
        }

        // Tick Living Desktop Micro-Animations (auto-pauses at 0% CPU when maximized/fullscreen, lock screen, low battery <=20%, or Windows Reduced Motion)
        if let Some(mut da) = self.desktop_anim.take() {
            let theme = self.active_theme();
            da.tick(
                &self.d2d,
                &self.settings,
                self.fullscreen_hidden || lock_open,
                &theme,
                self.view.audio_energy,
                &self.view.fft_bands,
                self.view.has_battery,
                self.view.is_charging,
                self.view.battery_percent,
            );
            self.desktop_anim = Some(da);
        }

        if let Some(mut tw) = self.tg_login_win.take() {
            let accent = self.settings.palette().accent_hex;
            let (events, closed) = tw.poll(&self.d2d, &accent);
            if !closed {
                self.tg_login_win = Some(tw);
            }
            for ev in events {
                match ev {
                    TgLoginWindowEvent::LoginQr { api_id, api_hash } => {
                        self.send_svc(ServiceCommand::TdLoginQr { api_id, api_hash });
                    }
                    TgLoginWindowEvent::LoginPhone {
                        api_id,
                        api_hash,
                        phone,
                    } => {
                        self.send_svc(ServiceCommand::TdLoginPhone {
                            api_id,
                            api_hash,
                            phone,
                        });
                    }
                    TgLoginWindowEvent::SubmitCode(code) => {
                        self.send_svc(ServiceCommand::TdSubmitCode(code));
                    }
                    TgLoginWindowEvent::SubmitPassword(pw) => {
                        self.send_svc(ServiceCommand::TdSubmitPassword(pw));
                    }
                    TgLoginWindowEvent::ResetSession => {
                        self.send_svc(ServiceCommand::TdResetSession);
                    }
                }
            }
        }
    }

    fn tick_shift_drag_snap(&mut self) {
        if self.benchmark_mode
            || self.lock_screen.is_open()
            || self.ocr_overlay.is_some()
            || self.launcher_win.is_some()
        {
            self.snap_overlay = None;
            self.drag_active_zone = None;
            self.drag_active_work = None;
            self.drag_track_hwnd = 0;
            self.drag_start_rect = None;
            self.drag_started_zoomed = false;
            self.drag_confirmed_move = false;
            return;
        }

        let lbtn = is_left_mouse_button_down();
        let shift = unsafe {
            (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(
                windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT.0 as i32,
            ) as u16
                & 0x8000)
                != 0
        };

        if lbtn {
            let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
            let fg_raw = fg.0 as isize;
            // Zero-overhead fast path when dragging/selecting without Shift on already-tracked window
            if !shift
                && self.drag_track_hwnd == fg_raw
                && self.drag_active_zone.is_none()
                && self.snap_overlay.is_none()
            {
                return;
            }
            if !is_snappable_user_window(fg) {
                self.snap_overlay = None;
                self.drag_active_zone = None;
                self.drag_active_work = None;
                return;
            }
            let mut wr = windows::Win32::Foundation::RECT::default();
            if unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(fg, &mut wr) }.is_err()
            {
                self.snap_overlay = None;
                self.drag_active_zone = None;
                self.drag_active_work = None;
                return;
            }
            let w_cur = wr.right - wr.left;
            let h_cur = wr.bottom - wr.top;
            let is_zoomed = unsafe { windows::Win32::UI::WindowsAndMessaging::IsZoomed(fg).as_bool() };
            if self.drag_track_hwnd != fg_raw {
                self.drag_track_hwnd = fg_raw;
                self.drag_start_rect = Some((wr.left, wr.top, w_cur, h_cur));
                self.drag_started_zoomed = is_zoomed;
                self.drag_confirmed_move = false;
                self.drag_active_zone = None;
                self.drag_active_work = None;
                self.snap_overlay = None;
                return;
            }
            if self.drag_started_zoomed && !is_zoomed {
                // Maximized window restored by Windows when dragging its titlebar
                self.drag_started_zoomed = false;
                self.drag_start_rect = Some((wr.left, wr.top, w_cur, h_cur));
                self.drag_confirmed_move = true;
            } else if let Some((sl, st, sw, sh)) = self.drag_start_rect {
                let same_size = (w_cur - sw).abs() <= 2 && (h_cur - sh).abs() <= 2;
                if !same_size {
                    self.drag_confirmed_move = false;
                } else if (wr.left - sl).abs() >= 6 || (wr.top - st).abs() >= 6 {
                    self.drag_confirmed_move = true;
                }
            }
            let moved = self.drag_confirmed_move;
            if shift && moved {
                if let Some((cx, cy)) = get_cursor_pos_px() {
                    if let Some(work) = get_monitor_work_rect_for_point(cx, cy) {
                        if let Some(zone) = island_core::hit_test_snap_zone(work, cx, cy) {
                            self.drag_active_zone = Some(zone);
                            self.drag_active_work = Some(work);
                            if let Some(ov) = &mut self.snap_overlay {
                                ov.update_zone(work, zone);
                            } else {
                                self.snap_overlay = SnapPreviewOverlay::show_zone(work, zone);
                            }
                            return;
                        }
                    }
                }
                self.drag_active_zone = None;
                self.drag_active_work = None;
                self.snap_overlay = None;
            } else {
                self.drag_active_zone = None;
                self.drag_active_work = None;
                self.snap_overlay = None;
            }
        } else {
            let pending_zone = self.drag_active_zone.take();
            let pending_work = self.drag_active_work.take();
            let tracked = self.drag_track_hwnd;
            self.snap_overlay = None;
            self.drag_track_hwnd = 0;
            self.drag_start_rect = None;
            self.drag_started_zoomed = false;
            self.drag_confirmed_move = false;
            if let (Some(zone), Some(work)) = (pending_zone, pending_work) {
                if tracked != 0 {
                    apply_snap_zone_to_hwnd(HWND(tracked as *mut std::ffi::c_void), work, zone);
                }
            }
        }
    }

    fn tick_dock(&mut self) {
        let mut act = DockAction::None;
        if let Some(dock) = &mut self.dock {
            let vpn_badge = self.view.hardware.vpn.short_badge();
            let vd = self.view.virtual_desktops;
            act = dock.tick(
                &self.d2d,
                &mut self.settings,
                self.fullscreen_hidden || self.lock_screen.is_open(),
                self.wifi_online,
                &vpn_badge,
                vd.current_idx,
                vd.count,
                &self.view.clock_text,
                self.view.battery_percent,
                self.view.is_charging,
                self.view.has_battery,
            );
        }
        match act {
            DockAction::SaveSettings => {
                let _ = self.settings.save_to(&self.settings_path);
            }
            DockAction::OpenSettings => {
                self.handle_tray_command(CMD_OPEN_SETTINGS);
            }
            DockAction::OpenControlCenter => {
                let now = now_unix_ms();
                self.open_panel_with_side_effects(2, now);
                self.sync_target_shape();
                self.render_now();
            }
            DockAction::SwitchDesktop(target_idx) => {
                self.send_svc(ServiceCommand::SwitchVirtualDesktopTo(target_idx));
            }
            DockAction::None => {}
        }
    }

    fn on_anim_tick(&mut self) {
        let dt = self.last_anim_instant.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.last_anim_instant = Instant::now();
        let stepped = self.geom.step(dt, self.settings.spring_speed as f32);
        if stepped {
            self.render_now();
        }
        self.tick_dock();
        self.stop_anim_timer_if_settled();
    }

    fn handle_tray_command(&mut self, cmd: u32) {
        match cmd {
            CMD_TOGGLE_NOTCH => {
                self.settings.notch_visible = !self.settings.notch_visible;
                let _ = self.settings.save_to(&self.settings_path);
                self.dirty = true;
                self.render_now();
            }
            CMD_TOGGLE_TASKBAR => {
                self.settings.replace_taskbar = !self.settings.replace_taskbar;
                self.taskbar.set_hidden(self.settings.replace_taskbar);
                let _ = self.settings.save_to(&self.settings_path);
            }
            CMD_TEST_CHAT => {
                let now = now_unix_ms();
                let n = NotificationItem {
                    id: format!("sample_chat_{}", now),
                    app_name: "Telegram".into(),
                    primary_app_id: "Telegram.TelegramDesktop".into(),
                    sender: "Rina".into(),
                    message: "mabar ntar malam? lagi nungguin di lobby nih".into(),
                    timestamp_unix_ms: now,
                    is_chat: true,
                    accent_hex: "#38BDF8".into(),
                    chat_id: 0,
                };
                self.sm.reopen_notification(n, now);
                self.sync_reply_draft_for_active_notif();
                play_alert_chime(self.settings.sfx_enabled);
                self.sync_target_shape();
                self.render_now();
            }
            CMD_TEST_BURST => {
                let now = now_unix_ms();
                let burst = [
                    NotificationItem {
                        id: format!("td_9101_{}", now),
                        app_name: "Telegram".into(),
                        primary_app_id: "Telegram.TelegramDesktop".into(),
                        sender: "Rina".into(),
                        message: "Halo bang, jadi ketemu jam 7?".into(),
                        timestamp_unix_ms: now,
                        is_chat: true,
                        accent_hex: "#38BDF8".into(),
                        chat_id: 9101,
                    },
                    NotificationItem {
                        id: format!("td_9101_{}", now + 1),
                        app_name: "Telegram".into(),
                        primary_app_id: "Telegram.TelegramDesktop".into(),
                        sender: "Rina".into(),
                        message: "Aku sudah di kafe ya".into(),
                        timestamp_unix_ms: now + 1,
                        is_chat: true,
                        accent_hex: "#38BDF8".into(),
                        chat_id: 9101,
                    },
                    NotificationItem {
                        id: format!("burst_wa_{}", now + 2),
                        app_name: "WhatsApp".into(),
                        primary_app_id: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into(),
                        sender: "Budi".into(),
                        message: "File desain revisi final sudah dikirim".into(),
                        timestamp_unix_ms: now + 2,
                        is_chat: true,
                        accent_hex: "#30D158".into(),
                        chat_id: 0,
                    },
                    NotificationItem {
                        id: format!("burst_dc_{}", now + 3),
                        app_name: "Discord".into(),
                        primary_app_id: "Discord".into(),
                        sender: "Sari".into(),
                        message: "PR sudah di-review, siap merge!".into(),
                        timestamp_unix_ms: now + 3,
                        is_chat: true,
                        accent_hex: "#818CF8".into(),
                        chat_id: 0,
                    },
                ];
                for item in burst {
                    let _ = self.sm.push_notification(item, now);
                }
                self.sync_reply_draft_for_active_notif();
                play_alert_chime(self.settings.sfx_enabled);
                self.sync_target_shape();
                self.render_now();
            }
            CMD_TEST_GENERAL => {
                let now = now_unix_ms();
                let n = NotificationItem {
                    id: format!("sample_gen_{}", now),
                    app_name: "Calendar".into(),
                    primary_app_id: "Calendar".into(),
                    sender: "Meeting Desain v3".into(),
                    message: "Dimulai dalam 10 menit · Google Meet".into(),
                    timestamp_unix_ms: now,
                    is_chat: false,
                    accent_hex: "#0A84FF".into(),
                    chat_id: 0,
                };
                self.sm.reopen_notification(n, now);
                self.sync_reply_draft_for_active_notif();
                play_alert_chime(self.settings.sfx_enabled);
                self.sync_target_shape();
                self.render_now();
            }
            CMD_OPEN_SETTINGS => {
                self.open_settings_window();
            }
            CMD_LOCK_SCREEN => {
                let custom_wp = self.custom_wallpaper_opt().map(|s| s.to_string());
                self.lock_screen.open(&self.data_dir, custom_wp.as_deref());
            }
            CMD_PREVIEW_LOGIN_INTRO => {
                let custom_wp = self.custom_wallpaper_opt().map(|s| s.to_string());
                self.lock_screen
                    .open_login_intro(&self.data_dir, true, custom_wp.as_deref());
            }
            CMD_QUIT => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => {}
        }
    }

    /// Authored Login / Unlock Welcome Choreography triggered after the Retro-Futuristic CRT
    /// Boot/Login Intro finishes or when waking from the Animated Studio Lock Screen.
    fn on_session_unlocked(&mut self, cold_boot: bool) {
        if self.benchmark_mode {
            return;
        }
        if let Some(dw) = &mut self.desktop_widget {
            dw.trigger_welcome_entrance();
        }
        if let Some(dn) = &mut self.desktop_notes {
            dn.trigger_welcome_entrance();
        }
        let now = now_unix_ms();
        self.bot_companion.trigger_celebration(if cold_boot { 3.2 } else { 2.6 }, now);
        if cold_boot {
            self.push_quick_toast(
                "IslandNative v3 Aktif",
                "Rust Native · Sentuh tepi atas (Notch) atau tepi bawah (Dock)",
            );
        } else {
            let subtitle = if self.view.weather.available {
                format!(
                    "{} · {:.0}°C {} · Studio siap",
                    self.view.clock_text, self.view.weather.temp_c, self.view.weather.condition
                )
            } else {
                format!("{} · Studio siap digunakan", self.view.clock_text)
            };
            self.push_quick_toast("Selamat datang kembali", &subtitle);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam.0 as *const CREATESTRUCTW;
        if !cs.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    // Pure DefWindowProc passthroughs MUST bypass `&mut AppState` so synchronous Win32 calls
    // (ShowWindow, SetWindowPos, SetWindowLongW) inside handlers never alias `&mut AppState`.
    if matches!(
        msg,
        WM_WINDOWPOSCHANGING
            | WM_WINDOWPOSCHANGED
            | WM_SHOWWINDOW
            | WM_STYLECHANGING
            | WM_STYLECHANGED
            | WM_NCCALCSIZE
            | WM_MOVE
            | WM_SIZE
    ) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    // Handle activation/focus messages BEFORE creating `&mut AppState` so synchronous Win32
    // notifications (`WM_WINDOWPOSCHANGED`, `WM_ACTIVATE`, `WM_SETFOCUS`) never alias `&mut AppState`.
    if msg == WM_MOUSEACTIVATE {
        let mouse_msg = ((lparam.0 >> 16) & 0xFFFF) as u32;
        if mouse_msg != WM_LBUTTONDOWN {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        let pos = GetMessagePos();
        let mut cur_pt = POINT {
            x: (pos & 0xFFFF) as i16 as i32,
            y: ((pos >> 16) & 0xFFFF) as i16 as i32,
        };
        let _ = ScreenToClient(hwnd, &mut cur_pt);
        let should_activate = {
            let st = &*ptr;
            let scale = st.dpi_scale.max(0.5);
            st.is_point_on_text_input(cur_pt.x as f32 / scale, cur_pt.y as f32 / scale)
                || st.is_typing()
        };
        if should_activate {
            set_window_no_activate(hwnd, false);
            return LRESULT(MA_ACTIVATE as isize);
        }
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if msg == WM_ACTIVATE_FOR_TYPING {
        let want = (&*ptr).is_typing();
        if want {
            let focused = activate_window_for_typing(hwnd);
            if !focused {
                {
                    let st = &mut *ptr;
                    if st.is_typing() {
                        st.view.reply_input.blur();
                        st.view.cmd_input.blur();
                        st.view.todo_input.blur();
                        st.view.clip_search_input.blur();
                        st.dirty = true;
                        st.render_now();
                    }
                }
                set_window_no_activate(hwnd, true);
                ensure_window_topmost(hwnd);
            }
        } else {
            set_window_no_activate(hwnd, true);
            ensure_window_topmost(hwnd);
        }
        return LRESULT(0);
    }

    let state = &mut *ptr;

    match msg {
        WM_CREATE => {
            state.hwnd = hwnd;
            DragAcceptFiles(hwnd, true);
            let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0);
            let alt_only = HOT_KEY_MODIFIERS(MOD_ALT.0);
            let alt_shift = HOT_KEY_MODIFIERS(MOD_ALT.0 | MOD_SHIFT.0);
            let _ = RegisterHotKey(hwnd, HK_TOGGLE_TASKBAR, mods, b'T' as u32);
            let _ = RegisterHotKey(hwnd, HK_QUIT, mods, b'Q' as u32);
            let _ = RegisterHotKey(hwnd, HK_COMMAND_BAR, mods, 0x20); // Ctrl+Alt+Space
            let _ = RegisterHotKey(hwnd, HK_ATELIER_LENS, alt_only, 0x20); // Alt+Space
            // Do NOT register global Alt+Shift+T/L/F/Arrow tiling hotkeys by default so typing/switching
            // shortcuts can never accidentally tile all open windows onto 1 screen!
            let _ = RegisterHotKey(hwnd, HK_PIN_TOP, alt_shift, b'P' as u32);
            let _ = RegisterHotKey(hwnd, HK_KEEP_AWAKE, alt_shift, b'A' as u32);
            let _ = RegisterHotKey(hwnd, HK_COLOR_PICK, alt_shift, b'C' as u32);
            let _ = RegisterHotKey(hwnd, HK_LOCK_SCREEN, mods, b'L' as u32); // Ctrl+Alt+L Animated Lock Screen
            let _ = RegisterHotKey(hwnd, HK_SCREEN_OCR, alt_shift, b'O' as u32); // Alt+Shift+O Instant Screen OCR
            let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
            // NO Ctrl+Alt+N hotkey per user requirement!
            SetTimer(hwnd, TIMER_LOGIC_ID, 40, None);
            state.tray = Some(AppTrayIcon::create(hwnd));
            state.services = Some(ServiceRuntime::start(
                hwnd,
                state.data_dir.clone(),
                state.benchmark_mode,
                state.enable_tdlib,
            ));
            state.send_svc(ServiceCommand::UpdateOpsSettings {
                auto_trim_enabled: state.settings.ops_auto_trim_enabled,
                threshold_pct: state.settings.ops_ram_trim_threshold_pct,
                cooldown_sec: state.settings.ops_ram_trim_cooldown_sec,
            });
            state.dock = DockController::create(&state.d2d, &state.settings);
            if !state.benchmark_mode {
                state.desktop_widget = DesktopWidgetHost::create(&state.settings);
                state.desktop_notes = DesktopNotesHost::create(&state.settings);
                state.desktop_anim = DesktopAnimHost::create();
                state.apply_atelier_wallpaper_state();
                state.apply_clean_desktop_state();
                if state.settings.dynamic_wallpaper_accent && !state.settings.atelier_wallpaper_enabled {
                    state.sync_wallpaper_accent(false);
                }
                // Play crisp Retro-Futuristic CRT Boot/Login Intro on startup after restart/shutdown
                // (auto-dismisses after ~2.35s, click/Esc skips immediately, then cascades desktop widgets & toast).
                state.last_login_intro_ms = now_unix_ms();
                if state.settings.login_intro_enabled {
                    let custom_wp = state.custom_wallpaper_opt().map(|s| s.to_string());
                    state
                        .lock_screen
                        .open_login_intro(&state.data_dir, true, custom_wp.as_deref());
                } else {
                    state.on_session_unlocked(true);
                }
            }
            state.render_now();
            LRESULT(0)
        }
        WM_SERVICE_UPDATE => {
            state.pull_service_state();
            if state.dirty {
                state.render_now();
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            state.on_drop_files(HDROP(wparam.0 as *mut _));
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_LOGIC_ID => state.on_logic_tick(),
                TIMER_ANIM_ID => state.on_anim_tick(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HK_TOGGLE_TASKBAR => state.handle_tray_command(CMD_TOGGLE_TASKBAR),
                HK_QUIT => state.handle_tray_command(CMD_QUIT),
                HK_COMMAND_BAR => {
                    let now = now_unix_ms();
                    state.cmd_apps_cache = snapshot_dock_apps(&state.settings.dock_pins)
                        .into_iter()
                        .map(|a| CmdDockApp {
                            display_name: a.title,
                            exe_path: a.exe_path,
                            hwnd: a.hwnd,
                            is_running: a.is_running,
                            is_pinned: a.is_pinned,
                            is_foreground: a.is_foreground,
                        })
                        .collect();
                    state.sm.open_command_bar(now);
                    state.view.cmd_input.clear();
                    state.view.cmd_results = evaluate_commands("", &state.cmd_apps_cache);
                    state.view.cmd_selected = 0;
                    state.set_active_field(ActiveField::Command);
                    state.sync_target_shape();
                    state.render_now();
                }
                HK_ATELIER_LENS => {
                    state.toggle_atelier_lens();
                }
                HK_TILE_TOGGLE => {
                    state.toggle_tiling_enabled();
                }
                HK_TILE_CYCLE => {
                    state.set_tiling_layout(state.settings.tiling_layout.next());
                }
                HK_TILE_FLOAT => {
                    let floated = state.tiling.toggle_float_foreground();
                    state.tiling.tick_and_apply(&state.settings, true);
                    state.push_quick_toast(
                        if floated { "Jendela Mode Float" } else { "Jendela Masuk Tiling" },
                        "Tekan Alt+Shift+F lagi untuk membalik status",
                    );
                }
                HK_TILE_SWAP_PREV => {
                    if state.settings.tiling_enabled && state.tiling.swap_focused(-1) {
                        state.tiling.tick_and_apply(&state.settings, true);
                    }
                }
                HK_TILE_SWAP_NEXT => {
                    if state.settings.tiling_enabled && state.tiling.swap_focused(1) {
                        state.tiling.tick_and_apply(&state.settings, true);
                    }
                }
                HK_PIN_TOP => state.action_pin_foreground_window(),
                HK_KEEP_AWAKE => state.action_toggle_keep_awake(),
                HK_COLOR_PICK => state.action_pick_color_hex(),
                HK_LOCK_SCREEN => {
                    let custom_wp = state.custom_wallpaper_opt().map(|s| s.to_string());
                    state.lock_screen.open(&state.data_dir, custom_wp.as_deref());
                }
                HK_SCREEN_OCR => state.start_screen_ocr_overlay(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLI_COMMAND => {
            match wparam.0 {
                CLI_TILE_TOGGLE => state.toggle_tiling_enabled(),
                CLI_TILE_BSP => state.set_tiling_layout(TileLayout::Bsp),
                CLI_TILE_TALL => state.set_tiling_layout(TileLayout::Tall),
                CLI_TILE_GRID => state.set_tiling_layout(TileLayout::Grid),
                CLI_TILE_MONOCLE => state.set_tiling_layout(TileLayout::Monocle),
                CLI_WIDGETS_TOGGLE => {
                    state.settings.desktop_widgets_enabled = !state.settings.desktop_widgets_enabled;
                    let _ = state.settings.save_to(&state.settings_path);
                    state.apply_live_settings();
                }
                CLI_SYNC_ACCENT => state.sync_wallpaper_accent(true),
                CLI_CYCLE_THEME => state.cycle_json_theme(),
                CLI_LAUNCHER => state.toggle_atelier_lens(),
                CLI_QUIT => state.handle_tray_command(CMD_QUIT),
                CLI_PIN_TOP => state.action_pin_foreground_window(),
                CLI_AWAKE => state.action_toggle_keep_awake(),
                CLI_COLOR_PICK => state.action_pick_color_hex(),
                CLI_LOCK_SCREEN => {
                    let custom_wp = state.custom_wallpaper_opt().map(|s| s.to_string());
                    state.lock_screen.open(&state.data_dir, custom_wp.as_deref());
                }
                CLI_LOGIN_INTRO => {
                    let custom_wp = state.custom_wallpaper_opt().map(|s| s.to_string());
                    state
                        .lock_screen
                        .open_login_intro(&state.data_dir, true, custom_wp.as_deref());
                }
                CLI_LANG_ID => {
                    state.settings.language = island_core::i18n::AppLanguage::Id;
                    let _ = state.settings.save_to(&state.settings_path);
                    if let Some(sw) = &mut state.settings_win {
                        sw.sync_external_language(&state.d2d, &state.settings, &state.td_status);
                    }
                    state.dirty = true;
                    state.render_now();
                }
                CLI_LANG_EN => {
                    state.settings.language = island_core::i18n::AppLanguage::En;
                    let _ = state.settings.save_to(&state.settings_path);
                    if let Some(sw) = &mut state.settings_win {
                        sw.sync_external_language(&state.d2d, &state.settings, &state.td_status);
                    }
                    state.dirty = true;
                    state.render_now();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let px = (lparam.0 & 0xFFFF) as i16 as f32;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let scale = state.dpi_scale.max(0.5);
            state.on_left_click(px / scale, py / scale);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let px = (lparam.0 & 0xFFFF) as i16 as f32;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let scale = state.dpi_scale.max(0.5);
            state.on_right_click(px / scale, py / scale);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if delta != 0 && state.sm.current_surface != IslandSurface::CommandBar {
                let now_ms = now_unix_ms();
                // Map cursor screen coordinates to Notch canvas DIP coordinates
                let mut cur_pt = POINT::default();
                let _ = GetCursorPos(&mut cur_pt);
                let _ = ScreenToClient(hwnd, &mut cur_pt);
                let scale = state.dpi_scale.max(0.5);
                let lx = cur_pt.x as f32 / scale;
                let ly = cur_pt.y as f32 / scale;

                let is_expanded_chat = state.sm.current_surface == IslandSurface::NotifExpanded
                    && state.sm.active_notification.as_ref().map(|n| n.is_chat).unwrap_or(false);
                let in_chat_viewport = !state.hits.notif_chat_viewport.is_empty()
                    && state.hits.notif_chat_viewport.contains(lx, ly);

                if is_expanded_chat && (in_chat_viewport || state.sm.notif_queue_len() <= 1) {
                    // Scroll up (delta > 0) only when older messages exist above the visible window;
                    // scroll down returns toward the latest bubble. Never fall through to cycle_panel_mode
                    // while wheeling inside the chat viewport!
                    let can_move = if delta > 0 {
                        state.hits.notif_can_scroll_up
                    } else {
                        state.sm.chat_scroll_offset() > 0
                    };
                    if can_move && state.sm.scroll_active_chat(if delta > 0 { 1 } else { -1 }, now_ms)
                    {
                        state.render_now();
                    }
                } else if matches!(
                    state.sm.current_surface,
                    IslandSurface::NotifExpanded | IslandSurface::NotifCompact
                ) && state.sm.notif_queue_len() > 1
                {
                    let moved = if delta > 0 {
                        state.sm.prev_notification(now_ms)
                    } else {
                        state.sm.next_notification(now_ms)
                    };
                    if moved {
                        play_click(state.settings.sfx_enabled);
                        state.sync_reply_draft_for_active_notif();
                        state.sync_target_shape();
                        state.render_now();
                    }
                } else if !state.view.reply_input.focused
                    && !(matches!(
                        state.sm.current_surface,
                        IslandSurface::NotifExpanded | IslandSurface::NotifCompact
                    ) && in_chat_viewport)
                {
                    state.set_active_field(ActiveField::None);
                    state.sm.cycle_panel_mode(if delta > 0 { -1 } else { 1 }, now_ms);
                    state.sync_reply_draft_for_active_notif();
                    if state.sm.current_surface == IslandSurface::TrayPanel
                        && state.view.tray_icons.is_empty()
                    {
                        state.send_svc(ServiceCommand::ScanTrayIcons);
                    }
                    state.sync_target_shape();
                    state.render_now();
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && !state.is_modal_active() {
                if state.is_typing() {
                    state.set_active_field(ActiveField::None);
                    if state.sm.current_surface == IslandSurface::CommandBar {
                        state.sm.close_command_bar(now_unix_ms());
                        state.sync_target_shape();
                    }
                    state.render_now();
                } else {
                    let _ = PostMessageW(hwnd, WM_ACTIVATE_FOR_TYPING, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            if !state.is_modal_active() && state.is_typing() {
                state.set_active_field(ActiveField::None);
                if state.sm.current_surface == IslandSurface::CommandBar {
                    state.sm.close_command_bar(now_unix_ms());
                    state.sync_target_shape();
                }
                state.render_now();
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            state.on_key_down(wparam.0 as u16);
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                state.on_char(ch);
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP {
                state.modal_open = true;
                let chosen = state.tray.as_ref().and_then(|t| t.show_context_menu());
                state.modal_open = false;
                if let Some(cmd) = chosen {
                    state.handle_tray_command(cmd);
                }
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let ev = wparam.0 as u32;
            if !state.benchmark_mode && (ev == WTS_SESSION_UNLOCK || ev == WTS_SESSION_LOGON) {
                let now = now_unix_ms();
                // Cooldown prevents duplicate intros when LOGON + UNLOCK fire back-to-back or right after WM_CREATE
                if !state.lock_screen.is_boot_intro_open()
                    && (now - state.last_login_intro_ms).abs() >= 4_000
                {
                    state.lock_screen.close_now();
                    state.last_login_intro_ms = now;
                    if state.settings.login_intro_enabled {
                        let custom_wp = state.custom_wallpaper_opt().map(|s| s.to_string());
                        state.lock_screen.open_login_intro(
                            &state.data_dir,
                            false,
                            custom_wp.as_deref(),
                        );
                        state.render_now();
                    } else {
                        state.on_session_unlocked(false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED | 0x007E /* WM_DISPLAYCHANGE */ => {
            state.dirty = true;
            if let Some(d) = &mut state.dock {
                d.mark_dirty();
            }
            if let Some(w) = &mut state.desktop_widget {
                w.mark_dirty();
            }
            if let Some(n) = &mut state.desktop_notes {
                n.mark_dirty();
            }
            state.render_now();
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            TaskbarManager::restore_global();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            TaskbarManager::restore_global();
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_LOGIC_ID);
            let _ = KillTimer(hwnd, TIMER_ANIM_ID);
            let _ = UnregisterHotKey(hwnd, HK_TOGGLE_TASKBAR);
            let _ = UnregisterHotKey(hwnd, HK_QUIT);
            let _ = UnregisterHotKey(hwnd, HK_COMMAND_BAR);
            let _ = UnregisterHotKey(hwnd, HK_ATELIER_LENS);
            let _ = UnregisterHotKey(hwnd, HK_TILE_TOGGLE);
            let _ = UnregisterHotKey(hwnd, HK_TILE_CYCLE);
            let _ = UnregisterHotKey(hwnd, HK_TILE_FLOAT);
            let _ = UnregisterHotKey(hwnd, HK_TILE_SWAP_PREV);
            let _ = UnregisterHotKey(hwnd, HK_TILE_SWAP_NEXT);
            let _ = UnregisterHotKey(hwnd, HK_PIN_TOP);
            let _ = UnregisterHotKey(hwnd, HK_KEEP_AWAKE);
            let _ = UnregisterHotKey(hwnd, HK_COLOR_PICK);
            let _ = UnregisterHotKey(hwnd, HK_LOCK_SCREEN);
            let _ = UnregisterHotKey(hwnd, HK_SCREEN_OCR);
            let _ = WTSUnRegisterSessionNotification(hwnd);
            if state.keep_awake_active {
                set_keep_awake(false);
            }
            state.tiling.restore_all();
            state.lock_screen.close_now();
            state.launcher_win = None;
            state.ocr_overlay = None;
            state.pending_ocr_rect = None;
            state.snap_overlay = None;
            state.desktop_anim = None;
            state.desktop_notes = None;
            state.desktop_widget = None;
            state.tg_login_win = None;
            state.ops_win = None;
            state.settings_win = None;
            state.dock = None;
            state.services = None;
            state.tray = None;
            TaskbarManager::restore_global();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a.eq_ignore_ascii_case("--ghibli-stylize")) {
        let src = args.get(pos + 1).map(PathBuf::from);
        let dst = args.get(pos + 2).map(PathBuf::from);
        if let (Some(s), Some(d)) = (src, dst) {
            init_ui_thread_environment();
            let ok = stylize_ghibli_painterly_png(&s, &d, 1920, 1080);
            std::process::exit(if ok { 0 } else { 4 });
        }
        std::process::exit(2);
    }
    if let Some(pos) = args.iter().position(|a| a.eq_ignore_ascii_case("--render-test")) {
        let out_dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("render-out"));
        std::process::exit(render_test::run_all_surface_renders(&out_dir));
    }
    if let Some(pos) = args.iter().position(|a| a.eq_ignore_ascii_case("--smoke-services")) {
        let report = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("smoke-report.txt"));
        std::process::exit(smoke_test::run_service_smoke_tests(&report));
    }
    if let Some(pos) = args.iter().position(|a| a.eq_ignore_ascii_case("--cli")) {
        let cmd = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("");
        let arg2 = args.get(pos + 2).map(|s| s.as_str()).unwrap_or("");
        std::process::exit(dispatch_cli_command(cmd, arg2));
    }

    let benchmark_mode = args.iter().any(|a| a.eq_ignore_ascii_case("--benchmark"));
    let enable_tdlib = !args.iter().any(|a| a.eq_ignore_ascii_case("--no-tdlib"));

    init_ui_thread_environment();
    TaskbarManager::install_panic_restore_hook();

    if !benchmark_mode && is_v2_running() {
        show_warning_box(
            "IslandNative v3",
            "Tutup IslandNative v2 dulu sebelum menjalankan IslandNative v3.",
        );
        return;
    }

    let user = std::env::var("USERNAME").unwrap_or_else(|_| "User".into());
    let _single = match SingleInstanceGuard::acquire(&format!("IslandNative.V3.SingleInstance.{}", user)) {
        Some(g) => g,
        None => return,
    };

    let data_dir = island_win::data_dir();
    let v3_path = data_dir.join("v3-settings.json");
    let v2_path = data_dir.join("v2-settings.json");
    let legacy_path = data_dir.join("config.txt");
    let settings = AppSettings::load_with_migration(&v3_path, Some(&v2_path), Some(&legacy_path));

    island_win::log_info(&format!(
        "OnStartup v3 pid={} dataDir={} args={}",
        std::process::id(),
        data_dir.display(),
        args[1..].join(" ")
    ));

    let taskbar = TaskbarManager::new();
    if !benchmark_mode {
        if settings.replace_taskbar {
            taskbar.set_hidden(true);
        } else {
            TaskbarManager::restore_global();
        }
    }

    let Ok(d2d) = D2dContext::new() else {
        island_win::log_err("Failed to initialize Direct2D/DirectWrite/WIC");
        return;
    };
    let screen = get_primary_screen_info();
    let Ok(surface) = LayeredSurface::new(&d2d, CANVAS_W_DIP, CANVAS_H_DIP, screen.dpi_scale) else {
        island_win::log_err("Failed to create software D2D layered surface");
        return;
    };

    let mut sm = DynamicIslandStateMachine::default();
    if settings.notch_auto_hide {
        sm.tuck();
    }
    let init_shape = sm.compute_shape(&settings);
    let mut geom = AnimatedNotchGeometry::default();
    geom.set_target(
        init_shape.width,
        init_shape.height,
        init_shape.radius,
        NotchSpring::Appear,
        true,
    );

    let (bat, chg, has_bat) = get_power_snapshot();
    let clk = get_local_time_hhmm();
    let (y, m, d) = get_local_date_ymd();
    let view = NotchViewState {
        clock_text: clk.clone(),
        battery_percent: bat,
        is_charging: chg,
        has_battery: has_bat,
        cal_year: y,
        cal_month: m,
        today_year: y,
        today_month: m,
        today_day: d,
        weather_temp_text: "—".into(),
        ..NotchViewState::default()
    };

    let themes = CustomTheme::load_all_from_dir(&data_dir.join("themes"));
    let frecency = FrecencyStore::load_from(
        &data_dir.join("v3-frecency.json"),
        (now_unix_ms().max(0) / 1000) as u64,
    );
    let mut state = Box::new(AppState {
        hwnd: HWND::default(),
        benchmark_mode,
        enable_tdlib,
        data_dir,
        settings,
        settings_path: v3_path,
        d2d,
        surface,
        taskbar,
        tray: None,
        services: None,
        dock: None,
        desktop_widget: None,
        desktop_notes: None,
        desktop_anim: None,
        lock_screen: LockScreenController::new(),
        launcher_win: None,
        ocr_overlay: None,
        pending_ocr_rect: None,
        snap_overlay: None,
        drag_track_hwnd: 0,
        drag_start_rect: None,
        drag_started_zoomed: false,
        drag_confirmed_move: false,
        drag_active_zone: None,
        drag_active_work: None,
        settings_win: None,
        ops_win: None,
        ops_status: island_core::ops_opt::OpsRuntimeStatus::default(),
        ops_startup_items: Vec::new(),
        ops_service_items: Vec::new(),
        ops_file_locks: Vec::new(),
        ops_lock_error: String::new(),
        ops_ports: Vec::new(),
        ops_rollback_entries: Vec::new(),
        tg_login_win: None,
        tiling: TilingManager::new(),
        wallpaper_watcher: WallpaperAccentWatcher::default(),
        themes,
        launcher_apps_cache: Vec::new(),
        file_index: FileIndexHandle::default(),
        frecency,
        frecency_save_gen: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        frecency_save_lock: std::sync::Arc::new(std::sync::Mutex::new(())),
        last_file_index_ms: 0,
        last_wallpaper_check_ms: 0,
        last_tiling_tick_ms: 0,
        keep_awake_active: false,
        td_status: TdStatusSnapshot::default(),
        wifi_online: true,
        sm,
        geom,
        bot_companion: BotCompanionState::default(),
        view,
        hits: NotchHitMap::default(),
        win_left_dip: screen.left_dip() + (screen.width_dip() - CANVAS_W_DIP as f64) * 0.5,
        dpi_scale: screen.dpi_scale,
        anim_timer_running: false,
        click_through_active: false,
        visible_on_screen: false,
        modal_open: false,
        fullscreen_hidden: false,
        dirty: true,
        start_instant: Instant::now(),
        last_anim_instant: Instant::now(),
        last_slow_tick_ms: 0,
        last_zorder_check_ms: 0,
        last_focus_tick_ms: 0,
        last_clock: clk,
        last_fft_needed: false,
        last_hw_open: false,
        confirm_kill_until_ms: 0,
        approval_started_ms: 0,
        last_login_intro_ms: 0,
        idle_lock_triggered: false,
        cmd_apps_cache: Vec::new(),
        active_reply_conv: None,
        wp_apply_gen: Arc::new(AtomicU64::new(0)),
        pending_wp_pick: None,
        pending_td_dll_pick: None,
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name = to_wide("IslandNativeV3NotchClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let state_ptr: *mut AppState = &mut *state;
        let win_name = to_wide("IslandNative v3 Notch");
        let Ok(hwnd) = CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(win_name.as_ptr()),
            WS_POPUP,
            0,
            0,
            (CANVAS_W_DIP as f32 * screen.dpi_scale).round() as i32,
            (CANVAS_H_DIP as f32 * screen.dpi_scale).round() as i32,
            None,
            None,
            hinst,
            Some(state_ptr as *const _),
        ) else {
            island_win::log_err("CreateWindowExW failed");
            return;
        };
        let _ = hwnd;

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn dispatch_cli_command(cmd: &str, arg: &str) -> i32 {
    let code = match cmd.to_ascii_lowercase().as_str() {
        "tile-toggle" | "tile" => CLI_TILE_TOGGLE,
        "layout" => match TileLayout::from_str_loose(arg) {
            Some(TileLayout::Bsp) => CLI_TILE_BSP,
            Some(TileLayout::Tall) => CLI_TILE_TALL,
            Some(TileLayout::Grid) => CLI_TILE_GRID,
            Some(TileLayout::Monocle) => CLI_TILE_MONOCLE,
            None => return 2,
        },
        "widgets-toggle" | "widgets" => CLI_WIDGETS_TOGGLE,
        "sync-accent" | "accent" => CLI_SYNC_ACCENT,
        "lock-screen" | "lock" => CLI_LOCK_SCREEN,
        "login-intro" | "intro" => CLI_LOGIN_INTRO,
        "theme-next" | "theme" => CLI_CYCLE_THEME,
        "launcher" | "lens" => CLI_LAUNCHER,
        "pin-top" | "pin" => CLI_PIN_TOP,
        "awake" | "caffeine" => CLI_AWAKE,
        "color-pick" | "color" => CLI_COLOR_PICK,
        "lang-id" => CLI_LANG_ID,
        "lang-en" => CLI_LANG_EN,
        "lang" => match island_core::i18n::AppLanguage::from_str_loose(arg) {
            Some(island_core::i18n::AppLanguage::Id) => CLI_LANG_ID,
            Some(island_core::i18n::AppLanguage::En) => CLI_LANG_EN,
            None => return 2,
        },
        "quit" | "exit" => CLI_QUIT,
        _ => return 2,
    };
    unsafe {
        let cls = to_wide("IslandNativeV3NotchClass");
        if let Ok(hwnd) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
            if !hwnd.0.is_null() {
                let _ = PostMessageW(hwnd, WM_CLI_COMMAND, WPARAM(code), LPARAM(0));
                return 0;
            }
        }
    }
    1
}
