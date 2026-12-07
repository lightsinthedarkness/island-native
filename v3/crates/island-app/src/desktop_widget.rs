use island_core::motion::{Motion, SmoothValue};
use island_core::scene::LOFI4_SCENE;
use island_core::settings::AppSettings;
use island_core::theme::CustomTheme;
use island_core::{HardwareSnapshot, MediaSnapshot, WeatherSnapshot};
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::system::{
    get_local_date_ymd, get_primary_screen_info, get_window_dpi_scale, to_wide,
};
use island_win::widget_draw::{
    draw_desktop_widget_frame, draw_wall_calendar_frame, DesktopWidgetView, WidgetHitMap,
    WIDGET_H_DIP, WIDGET_W_DIP,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CREATESTRUCTW, GWLP_USERDATA,
    HWND_BOTTOM, IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE,
    WM_WINDOWPOSCHANGING, WINDOWPOS, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Debug, Clone)]
pub enum DesktopWidgetAction {
    None,
    CycleLayout,
    CycleTheme,
    MediaTogglePlay,
    SavePosition,
}

struct WidgetShared {
    pending_click: Option<(f32, f32)>,
    press_down: bool,
    drag_moved: bool,
    press_local: (f32, f32),
    drag_start_cursor: (i32, i32),
    drag_start_pos: (i32, i32),
    drag_origin_px: (i32, i32),
    drag_finished: Option<(i32, i32)>,
    dpi_scale: f32,
}

/// Wallpaper-pinned **Atelier Canvas** Desktop Widget Host (`HWND_BOTTOM`, never covers apps!).
/// Also hosts the lightweight live **Wall Tear-Off Calendar** overlay when `retro-vintage` is active.
pub struct DesktopWidgetHost {
    hwnd: HWND,
    shared: Box<WidgetShared>,
    surface: Option<LayeredSurface>,
    calendar_hwnd: Option<HWND>,
    calendar_surface: Option<LayeredSurface>,
    calendar_visible: bool,
    last_calendar_hash: u64,
    view: DesktopWidgetView,
    hits: WidgetHitMap,
    dpi_scale: f32,
    entrance: SmoothValue,
    last_tick: Instant,
    visible_on_screen: bool,
    last_render_hash: u64,
    dirty: bool,
}

impl DesktopWidgetHost {
    pub fn create(settings: &AppSettings) -> Option<Self> {
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let screen_w = screen.width_dip() as i32;
        let screen_h = screen.bottom_dip() as i32;
        let is_vintage = settings.active_theme_id.eq_ignore_ascii_case("retro-vintage");
        let (init_x, init_y) = resolve_widget_pos_dip(settings, screen_w, screen_h, is_vintage);
        let init_px_x = screen.left_px + (init_x as f32 * scale).round() as i32;
        let init_px_y = screen.top_px + (init_y as f32 * scale).round() as i32;
        let mut shared = Box::new(WidgetShared {
            pending_click: None,
            press_down: false,
            drag_moved: false,
            press_local: (0.0, 0.0),
            drag_start_cursor: (0, 0),
            drag_start_pos: (init_x, init_y),
            drag_origin_px: (init_px_x, init_px_y),
            drag_finished: None,
            dpi_scale: scale,
        });

        let (init_w, init_h) = resolve_widget_size_dip(screen_w, screen_h, is_vintage);
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3WidgetClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(widget_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut WidgetShared = &mut *shared;
            let title = to_wide("IslandNative Atelier Canvas");
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                init_px_x,
                init_px_y,
                (init_w as f32 * scale).round() as i32,
                (init_h as f32 * scale).round() as i32,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?
        };

        let calendar_hwnd = create_wall_calendar_hwnd();

        Some(Self {
            hwnd,
            shared,
            surface: None,
            calendar_hwnd,
            calendar_surface: None,
            calendar_visible: false,
            last_calendar_hash: 0,
            view: DesktopWidgetView::default(),
            hits: WidgetHitMap::default(),
            dpi_scale: scale,
            entrance: SmoothValue::new(1.0, Motion::emphasized()),
            last_tick: Instant::now(),
            visible_on_screen: false,
            last_render_hash: 0,
            dirty: true,
        })
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Play calm exponential ease-out fade entrance on Windows Login / Unlock or Lock Screen wake.
    pub fn trigger_welcome_entrance(&mut self) {
        self.entrance = SmoothValue::new(0.0, Motion::emphasized());
        self.entrance.set_target(1.0);
        self.last_tick = Instant::now();
        self.dirty = true;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        d2d: &D2dContext,
        settings: &mut AppSettings,
        fullscreen_hidden: bool,
        clock_text: &str,
        weather: &WeatherSnapshot,
        hardware: &HardwareSnapshot,
        media: &MediaSnapshot,
        managed_windows: usize,
        theme: &CustomTheme,
    ) -> DesktopWidgetAction {
        if !settings.desktop_widgets_enabled || fullscreen_hidden {
            if self.visible_on_screen {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible_on_screen = false;
            }
            self.hide_calendar();
            return DesktopWidgetAction::None;
        }

        let mut action = DesktopWidgetAction::None;

        // Handle drag reposition completion
        if let Some((fx, fy)) = self.shared.drag_finished.take() {
            settings.widget_pos_x = fx.clamp(8, 2400);
            settings.widget_pos_y = fy.clamp(12, 1400);
            action = DesktopWidgetAction::SavePosition;
            self.dirty = true;
        }

        if let Some((x, y)) = self.shared.pending_click.take() {
            if !self.hits.layout_pill.is_empty() && self.hits.layout_pill.contains(x, y) {
                action = DesktopWidgetAction::CycleLayout;
            } else if !self.hits.theme_dot.is_empty() && self.hits.theme_dot.inflate(6.0, 4.0).contains(x, y) {
                action = DesktopWidgetAction::CycleTheme;
            } else if !self.hits.media_play_btn.is_empty() && self.hits.media_play_btn.contains(x, y) {
                action = DesktopWidgetAction::MediaTogglePlay;
            }
        }

        let dt_sec = self.last_tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = Instant::now();
        if self.entrance.tick(dt_sec) {
            self.dirty = true;
        }
        let global_alpha = (self.entrance.value().clamp(0.0, 1.0) * 255.0).round().max(1.0) as u8;

        let (yr, mo, dy) = get_local_date_ymd();
        let mut hasher = DefaultHasher::new();
        clock_text.hash(&mut hasher);
        yr.hash(&mut hasher);
        mo.hash(&mut hasher);
        dy.hash(&mut hasher);
        (weather.temp_c.round() as i32).hash(&mut hasher);
        weather.condition.hash(&mut hasher);
        (hardware.cpu_load.round() as i32).hash(&mut hasher);
        ((hardware.ram_used_gb * 10.0).round() as i32).hash(&mut hasher);
        media.title.hash(&mut hasher);
        media.is_playing.hash(&mut hasher);
        media.is_active.hash(&mut hasher);
        (settings.tiling_layout as u8).hash(&mut hasher);
        settings.tiling_enabled.hash(&mut hasher);
        managed_windows.hash(&mut hasher);
        theme.id.hash(&mut hasher);
        settings.accent_hex.hash(&mut hasher);
        settings.widget_pos_x.hash(&mut hasher);
        settings.widget_pos_y.hash(&mut hasher);
        global_alpha.hash(&mut hasher);
        let sig = hasher.finish();

        if sig != self.last_render_hash || self.dirty || !self.visible_on_screen {
            self.last_render_hash = sig;
            self.view.clock_text = clock_text.to_string();
            self.view.date_text = format_indonesian_date(yr, mo, dy);
            self.view.weather = weather.clone();
            self.view.hardware = hardware.clone();
            self.view.media = media.clone();
            self.view.tiling_enabled = settings.tiling_enabled;
            self.view.tiling_layout = settings.tiling_layout;
            self.view.managed_windows = managed_windows;
            self.view.theme = theme.clone();
            self.view.accent_hex = settings.accent_hex.clone();
            self.render_now(d2d, settings, global_alpha);
        }

        self.tick_wall_calendar(d2d, theme, yr, mo, dy, global_alpha);

        action
    }

    fn hide_calendar(&mut self) {
        if self.calendar_visible {
            if let Some(chwnd) = self.calendar_hwnd {
                unsafe {
                    let _ = ShowWindow(chwnd, SW_HIDE);
                }
            }
            self.calendar_visible = false;
        }
    }

    fn tick_wall_calendar(
        &mut self,
        d2d: &D2dContext,
        theme: &CustomTheme,
        year: i32,
        month: u32,
        day: u32,
        global_alpha: u8,
    ) {
        if !theme.id.eq_ignore_ascii_case("retro-vintage") {
            self.hide_calendar();
            return;
        }
        let Some(chwnd) = self.calendar_hwnd else {
            return;
        };
        let screen = get_primary_screen_info();
        let dpi = get_window_dpi_scale(chwnd);
        let scale = if dpi > 0.1 { dpi } else { screen.dpi_scale.max(0.5) };
        let screen_w = (screen.width_px as f32 / scale).round() as i32;
        let screen_h = (screen.height_px as f32 / scale).round() as i32;

        let mut h = DefaultHasher::new();
        year.hash(&mut h);
        month.hash(&mut h);
        day.hash(&mut h);
        screen_w.hash(&mut h);
        screen_h.hash(&mut h);
        global_alpha.hash(&mut h);
        let sig = h.finish();
        if sig == self.last_calendar_hash && self.calendar_visible {
            return;
        }
        self.last_calendar_hash = sig;

        // Aligned directly over the olive-sage tear-off calendar paper via `LOFI4_SCENE`
        let cal = LOFI4_SCENE.wall_calendar;
        let cal_w = (screen_w as f32 * cal.w).round().clamp(124.0, 214.0) as u32;
        let cal_h = (screen_h as f32 * cal.h).round().clamp(112.0, 184.0) as u32;
        let cal_x_px = screen.left_px + (screen_w as f32 * cal.x * scale).round() as i32;
        let cal_y_px = screen.top_px + (screen_h as f32 * cal.y * scale).round() as i32;

        if self.calendar_surface.is_none() {
            self.calendar_surface = LayeredSurface::new(d2d, cal_w, cal_h, scale).ok();
        }
        let Some(surface) = &mut self.calendar_surface else {
            return;
        };
        let _ = surface.ensure_size(cal_w, cal_h, scale);
        let wd = calc_weekday_idx(year, month, day);
        let _ = surface.render_and_present(chwnd, cal_x_px, cal_y_px, global_alpha, d2d, |rt, ctx| {
            draw_wall_calendar_frame(
                rt,
                ctx,
                cal_w as f32,
                cal_h as f32,
                year,
                month,
                day,
                wd,
                1.0,
            );
        });
        unsafe {
            let _ = SetWindowPos(
                chwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            if !self.calendar_visible {
                let _ = ShowWindow(chwnd, SW_SHOWNOACTIVATE);
                self.calendar_visible = true;
            }
        }
    }

    fn render_now(&mut self, d2d: &D2dContext, settings: &AppSettings, global_alpha: u8) {
        let screen = get_primary_screen_info();
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { screen.dpi_scale };
        self.shared.dpi_scale = self.dpi_scale;

        let screen_w = (screen.width_px as f32 / self.dpi_scale.max(0.5)).round() as i32;
        let screen_h = (screen.height_px as f32 / self.dpi_scale.max(0.5)).round() as i32;
        let is_vintage = self.view.theme.id.eq_ignore_ascii_case("retro-vintage");
        let (w_dip, h_dip) = resolve_widget_size_dip(screen_w, screen_h, is_vintage);

        if self.surface.is_none() {
            self.surface = LayeredSurface::new(d2d, w_dip, h_dip, self.dpi_scale).ok();
        }
        let Some(surface) = &mut self.surface else {
            return;
        };
        let _ = surface.ensure_size(w_dip, h_dip, self.dpi_scale);

        let (raw_x, raw_y) = resolve_widget_pos_dip(settings, screen_w, screen_h, is_vintage);
        let max_x = (screen_w - w_dip as i32 - 8).max(8);
        let max_y = (screen_h - h_dip as i32 - 8).max(12);
        let wx_dip = raw_x.clamp(8, max_x);
        let wy_dip = raw_y.clamp(12, max_y);
        let win_x_px = screen.left_px + (wx_dip as f32 * self.dpi_scale).round() as i32;
        let win_y_px = screen.top_px + (wy_dip as f32 * self.dpi_scale).round() as i32;
        self.shared.drag_start_pos = (wx_dip, wy_dip);
        self.shared.drag_origin_px = (win_x_px, win_y_px);

        let view = &self.view;
        let mut new_hits = WidgetHitMap::default();
        let _ = surface.render_and_present(
            self.hwnd,
            win_x_px,
            win_y_px,
            global_alpha,
            d2d,
            |rt, ctx| {
                new_hits = draw_desktop_widget_frame(
                    rt,
                    ctx,
                    w_dip as f32,
                    h_dip as f32,
                    view,
                );
            },
        );
        self.hits = new_hits;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            if !self.visible_on_screen {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible_on_screen = true;
            }
        }
        self.dirty = false;
    }
}

impl Drop for DesktopWidgetHost {
    fn drop(&mut self) {
        unsafe {
            if let Some(chwnd) = self.calendar_hwnd.take() {
                if !chwnd.0.is_null() {
                    let _ = DestroyWindow(chwnd);
                }
            }
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn calc_weekday_idx(year: i32, month: u32, day: u32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let m_idx = (month.clamp(1, 12) - 1) as usize;
    (y + y / 4 - y / 100 + y / 400 + T[m_idx] + day as i32).rem_euclid(7)
}

fn format_indonesian_date(year: i32, month: u32, day: u32) -> String {
    let wd = calc_weekday_idx(year, month, day);
    let day_name = match wd {
        0 => "Minggu",
        1 => "Senin",
        2 => "Selasa",
        3 => "Rabu",
        4 => "Kamis",
        5 => "Jumat",
        _ => "Sabtu",
    };
    let month_name = match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "Mei",
        6 => "Jun",
        7 => "Jul",
        8 => "Agu",
        9 => "Sep",
        10 => "Okt",
        11 => "Nov",
        _ => "Des",
    };
    format!("{}, {} {}", day_name, day, month_name)
}

fn resolve_widget_size_dip(screen_w: i32, screen_h: i32, is_vintage: bool) -> (u32, u32) {
    if is_vintage {
        // Fitted cleanly inside the angled laptop screen via `LOFI4_SCENE`
        let lap = LOFI4_SCENE.laptop_screen;
        let w = (screen_w as f32 * lap.w).round().clamp(184.0, 276.0) as u32;
        let h = (screen_h as f32 * lap.h).round().clamp(112.0, 168.0) as u32;
        (w, h)
    } else {
        (WIDGET_W_DIP, WIDGET_H_DIP)
    }
}

fn resolve_widget_pos_dip(
    settings: &AppSettings,
    screen_w: i32,
    screen_h: i32,
    is_vintage: bool,
) -> (i32, i32) {
    let (dx, dy) = if is_vintage {
        let lap = LOFI4_SCENE.laptop_screen;
        (
            (screen_w as f32 * lap.x).round() as i32,
            (screen_h as f32 * lap.y).round() as i32,
        )
    } else {
        (36, 52)
    };
    (
        if settings.widget_pos_x < 0 { dx } else { settings.widget_pos_x },
        if settings.widget_pos_y < 0 { dy } else { settings.widget_pos_y },
    )
}

fn create_wall_calendar_hwnd() -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls = to_wide("IslandNativeV3WallCalClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wall_cal_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let title = to_wide("IslandNative Wall Calendar");
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            0,
            0,
            160,
            140,
            None,
            None,
            hinst,
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn wall_cal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING {
        let wp = lparam.0 as *mut WINDOWPOS;
        if !wp.is_null() {
            (*wp).hwndInsertAfter = HWND_BOTTOM;
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn widget_wnd_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WidgetShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            // Always keep Atelier Canvas pinned cleanly behind normal application windows!
            WM_WINDOWPOSCHANGING => {
                let wp = lparam.0 as *mut WINDOWPOS;
                if !wp.is_null() {
                    (*wp).hwndInsertAfter = HWND_BOTTOM;
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sc = sh.dpi_scale.max(0.5);
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                sh.press_down = true;
                sh.drag_moved = false;
                sh.press_local = (px / sc, py / sc);
                sh.drag_start_cursor = (pt.x, pt.y);
                let _ = SetCapture(hwnd);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if sh.press_down && (wparam.0 & 0x0001) != 0 {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let dx_px = pt.x - sh.drag_start_cursor.0;
                    let dy_px = pt.y - sh.drag_start_cursor.1;
                    if !sh.drag_moved && (dx_px.abs() + dy_px.abs()) >= 4 {
                        sh.drag_moved = true;
                    }
                    if sh.drag_moved {
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_BOTTOM,
                            sh.drag_origin_px.0 + dx_px,
                            sh.drag_origin_px.1 + dy_px,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if sh.press_down {
                    let moved = sh.drag_moved;
                    sh.press_down = false;
                    sh.drag_moved = false;
                    let _ = ReleaseCapture();
                    if moved {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let sc = sh.dpi_scale.max(0.5);
                        let dx = ((pt.x - sh.drag_start_cursor.0) as f32 / sc).round() as i32;
                        let dy = ((pt.y - sh.drag_start_cursor.1) as f32 / sc).round() as i32;
                        let nx = sh.drag_start_pos.0 + dx;
                        let ny = sh.drag_start_pos.1 + dy;
                        sh.drag_start_pos = (nx, ny);
                        sh.drag_finished = Some((nx, ny));
                    } else {
                        sh.pending_click = Some(sh.press_local);
                    }
                }
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => {
                if sh.press_down {
                    let moved = sh.drag_moved;
                    sh.press_down = false;
                    sh.drag_moved = false;
                    if moved {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let sc = sh.dpi_scale.max(0.5);
                        let dx = ((pt.x - sh.drag_start_cursor.0) as f32 / sc).round() as i32;
                        let dy = ((pt.y - sh.drag_start_cursor.1) as f32 / sc).round() as i32;
                        let nx = sh.drag_start_pos.0 + dx;
                        let ny = sh.drag_start_pos.1 + dy;
                        sh.drag_start_pos = (nx, ny);
                        sh.drag_finished = Some((nx, ny));
                    }
                }
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
