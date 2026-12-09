use island_core::settings::{AppSettings, BotMascotStyle};
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::services::td_ipc::TdStatusSnapshot;
use island_win::settings_draw::{
    draw_settings_frame, draw_tg_login_frame, SettingsAction, SettingsHitMap, TgLoginAction,
    TgLoginHitMap, TgLoginViewState, ACCENT_SWATCHES, SETTINGS_H_DIP, SETTINGS_W_DIP,
    TG_LOGIN_H_DIP, TG_LOGIN_W_DIP,
};
use island_win::system::{
    get_primary_screen_info, get_window_dpi_scale, now_unix_ms, read_clipboard_text, to_wide,
};
use island_win::text_input::TextInputState;
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, IsIconic, LoadCursorW,
    RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW,
    GWLP_USERDATA, IDC_ARROW, SW_RESTORE, SW_SHOW, WM_CHAR, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT, WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW,
    WS_MINIMIZEBOX, WS_SYSMENU,
};

#[derive(Debug, Clone)]
pub enum SettingsWindowEvent {
    LiveChanged,
    Saved,
    Cancelled(AppSettings),
    TestNotif(bool),
    TestBurstNotif,
    OpenTgLogin,
    ImportTdlibDll,
    OpenTdlibFolder,
    OpenTelegramApiPortal,
    CycleJsonTheme,
    PickWallpaperImage,
    ResetWallpaperImage,
    OpenAtelierLens,
    AtelierWallpaperToggled(bool),
    CleanDesktopToggled(bool),
}

#[derive(Debug, Clone)]
pub enum TgLoginWindowEvent {
    LoginQr { api_id: i32, api_hash: String },
    LoginPhone { api_id: i32, api_hash: String, phone: String },
    SubmitCode(String),
    SubmitPassword(String),
    ResetSession,
}

// =========================================================================
// 1. Lazy Mica Dark Settings Window Host (0 KB RAM when closed!)
// =========================================================================

struct SettingsShared {
    pending_click: Option<(f32, f32)>,
    pending_drag: Option<(f32, f32)>,
    want_close: bool,
    dpi_scale: f32,
    blit_dc: isize,
    blit_w: i32,
    blit_h: i32,
}

pub struct SettingsWindowHost {
    hwnd: HWND,
    shared: Box<SettingsShared>,
    surface: LayeredSurface,
    original_settings: AppSettings,
    active_tab: usize,
    hits: SettingsHitMap,
    last_td_status: String,
    last_td_ready: bool,
    saved: bool,
    dpi_scale: f32,
}

impl SettingsWindowHost {
    pub fn open(d2d: &D2dContext, settings: &AppSettings, td: &TdStatusSnapshot) -> Option<Self> {
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let dpi_u32 = (96.0 * scale).round().max(96.0) as u32;
        let surface = LayeredSurface::new(d2d, SETTINGS_W_DIP, SETTINGS_H_DIP, scale).ok()?;
        let mut shared = Box::new(SettingsShared {
            pending_click: None,
            pending_drag: None,
            want_close: false,
            dpi_scale: scale,
            blit_dc: 0,
            blit_w: 0,
            blit_h: 0,
        });

        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let ex = WS_EX_APPWINDOW;
        let cw = (SETTINGS_W_DIP as f32 * scale).round() as i32;
        let ch = (SETTINGS_H_DIP as f32 * scale).round() as i32;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut rc, style, false, ex, dpi_u32);
        }
        let ww = rc.right - rc.left;
        let wh = rc.bottom - rc.top;
        let wx = screen.left_px + (screen.width_px - ww) / 2;
        let wy = screen.top_px + (screen.height_px - wh) / 2;

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3SettingsClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut SettingsShared = &mut *shared;
            let title = to_wide(
                settings
                    .language
                    .tr("Pengaturan — IslandNative v4", "Settings — IslandNative v4"),
            );
            let hwnd = CreateWindowExW(
                ex,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                style,
                wx,
                wy,
                ww,
                wh,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?;

            apply_dark_titlebar(hwnd);
            hwnd
        };

        let mut host = Self {
            hwnd,
            shared,
            surface,
            original_settings: settings.clone(),
            active_tab: 0,
            hits: SettingsHitMap::default(),
            last_td_status: td.status.clone(),
            last_td_ready: td.ready,
            saved: false,
            dpi_scale: scale,
        };
        host.repaint(d2d, settings, td);
        unsafe {
            let _ = ShowWindow(host.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(host.hwnd);
        }
        Some(host)
    }

    pub fn focus(&self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn sync_td_status(&mut self, d2d: &D2dContext, settings: &AppSettings, td: &TdStatusSnapshot) {
        if self.last_td_status != td.status || self.last_td_ready != td.ready {
            self.last_td_status = td.status.clone();
            self.last_td_ready = td.ready;
            self.repaint(d2d, settings, td);
        }
    }

    pub fn sync_external_language(
        &mut self,
        d2d: &D2dContext,
        settings: &AppSettings,
        td: &TdStatusSnapshot,
    ) {
        self.original_settings.language = settings.language;
        self.repaint(d2d, settings, td);
    }

    pub fn poll(
        &mut self,
        d2d: &D2dContext,
        settings: &mut AppSettings,
        td: &TdStatusSnapshot,
    ) -> (Vec<SettingsWindowEvent>, bool) {
        let mut events = Vec::new();
        let mut closed = false;

        if let Some((x, y)) = self.shared.pending_click.take() {
            let mut hit_act = None;
            for &(r, act) in &self.hits.items {
                if r.contains(x, y) {
                    hit_act = Some(act);
                    break;
                }
            }
            if let Some(act) = hit_act {
                match act {
                    SettingsAction::SelectTab(t) => self.active_tab = t,
                    SettingsAction::SetTheme(v) => {
                        settings.visual_style = v;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::SetAccent(idx) => {
                        if let Some((_, hex)) = ACCENT_SWATCHES.get(idx) {
                            settings.accent_hex = (*hex).to_string();
                            events.push(SettingsWindowEvent::LiveChanged);
                        }
                    }
                    SettingsAction::SetPlacement(p) => {
                        settings.notch_style = p;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::SetSpringFromX => {
                        let b = self.hits.spring_slider;
                        let f = ((x - b.left) / b.width().max(1.0)).clamp(0.0, 1.0);
                        settings.spring_speed = (0.5 + f as f64 * 1.5).clamp(0.5, 2.0);
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleNotchVisible => {
                        settings.notch_visible = !settings.notch_visible;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleNotchAutoHide => {
                        settings.notch_auto_hide = !settings.notch_auto_hide;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleBotOnlyIdle => {
                        settings.bot_only_idle = !settings.bot_only_idle;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::CycleBotMascot => {
                        settings.bot_mascot = next_mascot(settings.bot_mascot);
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleAudioFft => {
                        settings.audio_fft_enabled = !settings.audio_fft_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleLyrics => {
                        settings.lyrics_enabled = !settings.lyrics_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleDockVisible => {
                        settings.dock_visible = !settings.dock_visible;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::SetDockBehavior(m) => {
                        settings.dock_behavior = m;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleDockPreview => {
                        settings.dock_window_preview = !settings.dock_window_preview;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleReplaceTaskbar => {
                        settings.replace_taskbar = !settings.replace_taskbar;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleAutoHideFullscreen => {
                        settings.auto_hide_fullscreen = !settings.auto_hide_fullscreen;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleNotifCompact => {
                        settings.iphone_notif_compact_phase = !settings.iphone_notif_compact_phase;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleSplitLive => {
                        settings.split_live_activity_enabled = !settings.split_live_activity_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleLivingBot => {
                        settings.living_bot_enabled = !settings.living_bot_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleWellness => {
                        settings.wellness_reminder_enabled = !settings.wellness_reminder_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleDeviceAlerts => {
                        settings.device_alerts_enabled = !settings.device_alerts_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleSfx => {
                        settings.sfx_enabled = !settings.sfx_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleStartWithWindows => {
                        settings.start_with_windows = !settings.start_with_windows;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::SetLanguage(lang) => {
                        settings.language = lang;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleLoginIntro => {
                        settings.login_intro_enabled = !settings.login_intro_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleAutoStudioLock => {
                        settings.auto_studio_lock_idle_sec = if settings.auto_studio_lock_idle_sec > 0 {
                            0
                        } else {
                            300
                        };
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleTiling => {
                        settings.tiling_enabled = !settings.tiling_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleTilingAutoNew => {
                        settings.tiling_auto_tile_new_windows = !settings.tiling_auto_tile_new_windows;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::SetTilingLayout(layout) => {
                        // Only update the layout preset; NEVER silently force-enable auto-tiling!
                        settings.tiling_layout = layout;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleDesktopWidgets => {
                        settings.desktop_widgets_enabled = !settings.desktop_widgets_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleDynamicWallpaperAccent => {
                        settings.dynamic_wallpaper_accent = !settings.dynamic_wallpaper_accent;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleAtelierWallpaper => {
                        settings.atelier_wallpaper_enabled = !settings.atelier_wallpaper_enabled;
                        events.push(SettingsWindowEvent::AtelierWallpaperToggled(
                            settings.atelier_wallpaper_enabled,
                        ));
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleCleanDesktopIcons => {
                        settings.clean_desktop_icons = !settings.clean_desktop_icons;
                        events.push(SettingsWindowEvent::CleanDesktopToggled(
                            settings.clean_desktop_icons,
                        ));
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleDesktopNotes => {
                        settings.desktop_notes_enabled = !settings.desktop_notes_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::ToggleLiveBgAnim => {
                        settings.live_bg_anim_enabled = !settings.live_bg_anim_enabled;
                        events.push(SettingsWindowEvent::LiveChanged);
                    }
                    SettingsAction::CycleJsonTheme => {
                        events.push(SettingsWindowEvent::CycleJsonTheme);
                    }
                    SettingsAction::PickWallpaperImage => {
                        events.push(SettingsWindowEvent::PickWallpaperImage);
                    }
                    SettingsAction::ResetWallpaperImage => {
                        events.push(SettingsWindowEvent::ResetWallpaperImage);
                    }
                    SettingsAction::OpenAtelierLens => {
                        events.push(SettingsWindowEvent::OpenAtelierLens);
                    }
                    SettingsAction::TestChatNotif => {
                        events.push(SettingsWindowEvent::TestNotif(true));
                    }
                    SettingsAction::TestBurstNotif => {
                        events.push(SettingsWindowEvent::TestBurstNotif);
                    }
                    SettingsAction::TestGeneralNotif => {
                        events.push(SettingsWindowEvent::TestNotif(false));
                    }
                    SettingsAction::OpenTgLogin => {
                        events.push(SettingsWindowEvent::OpenTgLogin);
                    }
                    SettingsAction::ImportTdlibDll => {
                        events.push(SettingsWindowEvent::ImportTdlibDll);
                    }
                    SettingsAction::OpenTdlibFolder => {
                        events.push(SettingsWindowEvent::OpenTdlibFolder);
                    }
                    SettingsAction::OpenTelegramApiPortal => {
                        events.push(SettingsWindowEvent::OpenTelegramApiPortal);
                    }
                    SettingsAction::Save => {
                        self.saved = true;
                        events.push(SettingsWindowEvent::Saved);
                        closed = true;
                    }
                    SettingsAction::Cancel => {
                        self.saved = false;
                        events.push(SettingsWindowEvent::Cancelled(self.original_settings.clone()));
                        closed = true;
                    }
                }
                if !closed {
                    self.repaint(d2d, settings, td);
                }
            }
        }

        // Smooth click-and-drag support on the Spring speed slider
        if !closed {
            if let Some((dx, dy)) = self.shared.pending_drag.take() {
                if self.active_tab == 0
                    && !self.hits.spring_slider.is_empty()
                    && self.hits.spring_slider.inflate(8.0, 12.0).contains(dx, dy)
                {
                    let b = self.hits.spring_slider;
                    let f = ((dx - b.left) / b.width().max(1.0)).clamp(0.0, 1.0);
                    let next = (0.5 + f as f64 * 1.5).clamp(0.5, 2.0);
                    if (next - settings.spring_speed).abs() > 0.01 {
                        settings.spring_speed = next;
                        events.push(SettingsWindowEvent::LiveChanged);
                        self.repaint(d2d, settings, td);
                    }
                }
            }
        }

        if self.shared.want_close && !closed {
            if !self.saved {
                events.push(SettingsWindowEvent::Cancelled(self.original_settings.clone()));
            }
            closed = true;
        }

        (events, closed)
    }

    pub fn repaint(&mut self, d2d: &D2dContext, settings: &AppSettings, td: &TdStatusSnapshot) {
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { self.dpi_scale };
        self.shared.dpi_scale = self.dpi_scale;
        let _ = self
            .surface
            .ensure_size(SETTINGS_W_DIP, SETTINGS_H_DIP, self.dpi_scale);

        let tab = self.active_tab;
        let mut new_hits = SettingsHitMap::default();
        if self
            .surface
            .render_to_buffer(d2d, |rt, ctx| {
                new_hits = draw_settings_frame(
                    rt,
                    ctx,
                    SETTINGS_W_DIP as f32,
                    SETTINGS_H_DIP as f32,
                    settings,
                    tab,
                    td,
                );
            })
            .is_ok()
        {
            self.hits = new_hits;
            self.shared.blit_dc = self.surface.mem_dc_raw();
            self.shared.blit_w = self.surface.width_px();
            self.shared.blit_h = self.surface.height_px();
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }
}

impl Drop for SettingsWindowHost {
    fn drop(&mut self) {
        self.shared.blit_dc = 0;
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

// =========================================================================
// 2. Lazy Telegram TDLib Login Window Host
// =========================================================================

struct TgLoginShared {
    pending_click: Option<(f32, f32)>,
    pending_keys: Vec<u16>,
    pending_chars: Vec<char>,
    want_close: bool,
    dpi_scale: f32,
    blit_dc: isize,
    blit_w: i32,
    blit_h: i32,
}

pub struct TgLoginWindowHost {
    hwnd: HWND,
    shared: Box<TgLoginShared>,
    surface: LayeredSurface,
    view: TgLoginViewState,
    hits: TgLoginHitMap,
    focused_field: usize,
    dpi_scale: f32,
    last_caret_flip: i64,
}

impl TgLoginWindowHost {
    pub fn open(d2d: &D2dContext, accent: &str, td: &TdStatusSnapshot) -> Option<Self> {
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let dpi_u32 = (96.0 * scale).round().max(96.0) as u32;
        let surface = LayeredSurface::new(d2d, TG_LOGIN_W_DIP, TG_LOGIN_H_DIP, scale).ok()?;
        let mut shared = Box::new(TgLoginShared {
            pending_click: None,
            pending_keys: Vec::new(),
            pending_chars: Vec::new(),
            want_close: false,
            dpi_scale: scale,
            blit_dc: 0,
            blit_w: 0,
            blit_h: 0,
        });

        let style = WS_CAPTION | WS_SYSMENU;
        let ex = WS_EX_APPWINDOW;
        let cw = (TG_LOGIN_W_DIP as f32 * scale).round() as i32;
        let ch = (TG_LOGIN_H_DIP as f32 * scale).round() as i32;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut rc, style, false, ex, dpi_u32);
        }
        let ww = rc.right - rc.left;
        let wh = rc.bottom - rc.top;
        let wx = screen.left_px + (screen.width_px - ww) / 2;
        let wy = screen.top_px + (screen.height_px - wh) / 2;

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3TgLoginClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(tg_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut TgLoginShared = &mut *shared;
            let title = to_wide("Login Telegram (TDLib) — IslandNative v3");
            let hwnd = CreateWindowExW(
                ex,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                style,
                wx,
                wy,
                ww,
                wh,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?;

            apply_dark_titlebar(hwnd);
            hwnd
        };

        let now = now_unix_ms();
        let mut view = TgLoginViewState {
            status: td.clone(),
            now_ms: now,
            ..Default::default()
        };
        if td.api_id > 0 {
            view.api_id.set_text(&td.api_id.to_string(), now);
        }
        if !td.api_hash.is_empty() {
            view.api_hash.set_text(&td.api_hash, now);
        }
        if !td.phone.is_empty() {
            view.phone.set_text(&td.phone, now);
        }
        view.api_id.focus(now);

        let mut host = Self {
            hwnd,
            shared,
            surface,
            view,
            hits: TgLoginHitMap::default(),
            focused_field: 0,
            dpi_scale: scale,
            last_caret_flip: now,
        };
        host.repaint(d2d, accent);
        unsafe {
            let _ = ShowWindow(host.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(host.hwnd);
        }
        Some(host)
    }

    pub fn focus(&self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn sync_td_status(&mut self, d2d: &D2dContext, accent: &str, td: &TdStatusSnapshot) {
        if self.view.status.status != td.status
            || self.view.status.qr_link != td.qr_link
            || self.view.status.ready != td.ready
        {
            if self.view.api_id.text.is_empty() && td.api_id > 0 {
                self.view.api_id.set_text(&td.api_id.to_string(), now_unix_ms());
            }
            if self.view.api_hash.text.is_empty() && !td.api_hash.is_empty() {
                self.view.api_hash.set_text(&td.api_hash, now_unix_ms());
            }
            if self.view.phone.text.is_empty() && !td.phone.is_empty() {
                self.view.phone.set_text(&td.phone, now_unix_ms());
            }
            self.view.status = td.clone();
            self.repaint(d2d, accent);
        }
    }

    pub fn poll(
        &mut self,
        d2d: &D2dContext,
        accent: &str,
    ) -> (Vec<TgLoginWindowEvent>, bool) {
        let now = now_unix_ms();
        let mut events = Vec::new();
        let mut closed = false;
        let mut dirty = false;

        if now - self.last_caret_flip >= 450 {
            self.last_caret_flip = now;
            dirty = true;
        }

        if let Some((x, y)) = self.shared.pending_click.take() {
            let mut hit = None;
            for &(r, act) in &self.hits.items {
                if r.contains(x, y) {
                    hit = Some(act);
                    break;
                }
            }
            if let Some(act) = hit {
                match act {
                    TgLoginAction::FocusField(idx) => {
                        self.focus_field(idx, now);
                        dirty = true;
                    }
                    TgLoginAction::LoginQr => {
                        let api_id = self.view.api_id.text.trim().parse::<i32>().unwrap_or(0);
                        events.push(TgLoginWindowEvent::LoginQr {
                            api_id,
                            api_hash: self.view.api_hash.text.trim().to_string(),
                        });
                    }
                    TgLoginAction::LoginPhone => {
                        let api_id = self.view.api_id.text.trim().parse::<i32>().unwrap_or(0);
                        events.push(TgLoginWindowEvent::LoginPhone {
                            api_id,
                            api_hash: self.view.api_hash.text.trim().to_string(),
                            phone: self.view.phone.text.trim().to_string(),
                        });
                    }
                    TgLoginAction::SubmitCode => {
                        events.push(TgLoginWindowEvent::SubmitCode(
                            self.view.code.text.trim().to_string(),
                        ));
                    }
                    TgLoginAction::SubmitPassword => {
                        events.push(TgLoginWindowEvent::SubmitPassword(
                            self.view.password.text.clone(),
                        ));
                    }
                    TgLoginAction::ResetSession => {
                        events.push(TgLoginWindowEvent::ResetSession);
                    }
                    TgLoginAction::Close => closed = true,
                }
            }
        }

        let keys: Vec<u16> = self.shared.pending_keys.drain(..).collect();
        let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
        for vk in keys {
            if vk == VK_ESCAPE.0 {
                closed = true;
                break;
            }
            if vk == VK_TAB.0 {
                self.focus_field((self.focused_field + 1) % 5, now);
                dirty = true;
                continue;
            }
            if vk == VK_RETURN.0 {
                match self.focused_field {
                    3 => events.push(TgLoginWindowEvent::SubmitCode(
                        self.view.code.text.trim().to_string(),
                    )),
                    4 => events.push(TgLoginWindowEvent::SubmitPassword(
                        self.view.password.text.clone(),
                    )),
                    _ => {}
                }
                continue;
            }
            let inp = self.active_input_mut();
            match vk {
                x if x == VK_BACK.0 => inp.backspace(now),
                x if x == VK_DELETE.0 => inp.delete(now),
                x if x == VK_LEFT.0 => inp.move_left(now),
                x if x == VK_RIGHT.0 => inp.move_right(now),
                x if x == VK_HOME.0 => inp.move_home(now),
                x if x == VK_END.0 => inp.move_end(now),
                0x41 if ctrl => inp.select_all(now),
                0x56 if ctrl => {
                    if let Some(s) = read_clipboard_text() {
                        inp.insert_str(&s, now);
                    }
                }
                _ => continue,
            }
            dirty = true;
        }

        let chars: Vec<char> = self.shared.pending_chars.drain(..).collect();
        for ch in chars {
            self.active_input_mut().insert_char(ch, now);
            dirty = true;
        }

        if self.shared.want_close {
            closed = true;
        }
        if dirty && !closed {
            self.repaint(d2d, accent);
        }
        (events, closed)
    }

    fn focus_field(&mut self, idx: usize, now: i64) {
        self.view.api_id.blur();
        self.view.api_hash.blur();
        self.view.phone.blur();
        self.view.code.blur();
        self.view.password.blur();
        self.focused_field = idx.min(4);
        self.active_input_mut().focus(now);
    }

    fn active_input_mut(&mut self) -> &mut TextInputState {
        match self.focused_field {
            0 => &mut self.view.api_id,
            1 => &mut self.view.api_hash,
            2 => &mut self.view.phone,
            3 => &mut self.view.code,
            _ => &mut self.view.password,
        }
    }

    fn repaint(&mut self, d2d: &D2dContext, accent: &str) {
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { self.dpi_scale };
        self.shared.dpi_scale = self.dpi_scale;
        let _ = self
            .surface
            .ensure_size(TG_LOGIN_W_DIP, TG_LOGIN_H_DIP, self.dpi_scale);
        self.view.now_ms = now_unix_ms();

        let view = &self.view;
        let mut new_hits = TgLoginHitMap::default();
        if self
            .surface
            .render_to_buffer(d2d, |rt, ctx| {
                new_hits = draw_tg_login_frame(
                    rt,
                    ctx,
                    TG_LOGIN_W_DIP as f32,
                    TG_LOGIN_H_DIP as f32,
                    accent,
                    view,
                );
            })
            .is_ok()
        {
            self.hits = new_hits;
            self.shared.blit_dc = self.surface.mem_dc_raw();
            self.shared.blit_w = self.surface.width_px();
            self.shared.blit_h = self.surface.height_px();
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }
}

impl Drop for TgLoginWindowHost {
    fn drop(&mut self) {
        self.shared.blit_dc = 0;
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn next_mascot(cur: BotMascotStyle) -> BotMascotStyle {
    match cur {
        BotMascotStyle::AutoSquad => BotMascotStyle::LavenderMusic,
        BotMascotStyle::LavenderMusic => BotMascotStyle::MintExplorer,
        BotMascotStyle::MintExplorer => BotMascotStyle::PeachWizard,
        BotMascotStyle::PeachWizard => BotMascotStyle::SkyStarGlasses,
        BotMascotStyle::SkyStarGlasses => BotMascotStyle::ButterGoggles,
        BotMascotStyle::ButterGoggles => BotMascotStyle::LilacBeanie,
        BotMascotStyle::LilacBeanie => BotMascotStyle::ClassicFluent,
        BotMascotStyle::ClassicFluent => BotMascotStyle::AutoSquad,
    }
}

unsafe fn apply_dark_titlebar(hwnd: HWND) {
    let dark: i32 = 1;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const _ as *const c_void,
        std::mem::size_of_val(&dark) as u32,
    );
    let pref = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const _ as *const c_void,
        std::mem::size_of_val(&pref) as u32,
    );
}

unsafe extern "system" fn settings_wnd_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if sh.blit_dc != 0 && sh.blit_w > 0 && sh.blit_h > 0 {
                    let src = windows::Win32::Graphics::Gdi::HDC(sh.blit_dc as *mut c_void);
                    let _ = BitBlt(hdc, 0, 0, sh.blit_w, sh.blit_h, src, 0, 0, SRCCOPY);
                }
                let _ = EndPaint(hwnd, &mut ps);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sc = sh.dpi_scale.max(0.5);
                sh.pending_click = Some((px / sc, py / sc));
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if (wparam.0 & 0x0001) != 0 {
                    let px = (lparam.0 & 0xFFFF) as i16 as f32;
                    let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let sc = sh.dpi_scale.max(0.5);
                    sh.pending_drag = Some((px / sc, py / sc));
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                sh.want_close = true;
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn tg_wnd_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TgLoginShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if sh.blit_dc != 0 && sh.blit_w > 0 && sh.blit_h > 0 {
                    let src = windows::Win32::Graphics::Gdi::HDC(sh.blit_dc as *mut c_void);
                    let _ = BitBlt(hdc, 0, 0, sh.blit_w, sh.blit_h, src, 0, 0, SRCCOPY);
                }
                let _ = EndPaint(hwnd, &mut ps);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sc = sh.dpi_scale.max(0.5);
                sh.pending_click = Some((px / sc, py / sc));
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                sh.pending_keys.push(wparam.0 as u16);
                return LRESULT(0);
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(wparam.0 as u32) {
                    sh.pending_chars.push(ch);
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                sh.want_close = true;
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
