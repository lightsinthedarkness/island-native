use island_core::motion::{Motion, SmoothValue};
use island_core::settings::AppSettings;
use island_core::{HardwareSnapshot, MediaSnapshot, WeatherSnapshot};
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::lock_draw::{
    draw_lock_screen_frame, LockScreenHitMap, LockScreenMode, LockScreenView,
};
use island_win::system::{get_local_date_ymd, get_primary_screen_info, to_wide};
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, IsWindow, LoadCursorW,
    RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW,
    GWLP_USERDATA, IDC_ARROW, SW_SHOW, SW_SHOWNOACTIVATE, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONUP,
    WM_NCCREATE, WM_NCDESTROY, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockScreenAction {
    None,
    Unlocked,
    IntroFinished { cold_boot: bool },
    LockWindows,
    MediaTogglePlay,
}

const BOOT_INTRO_AUTO_DISMISS_SEC: f32 = 2.15;

struct LockShared {
    pending_click: Option<(f32, f32)>,
    pending_key: Option<u32>,
    dpi_scale: f32,
}

/// Lazy full-screen 30fps Direct2D Animated Studio Lock Screen & Retro-Futuristic Boot/Login Intro
/// (`0 KB` RAM / `0%` CPU when closed!).
pub struct LockScreenController {
    hwnd: Option<HWND>,
    shared: Option<Box<LockShared>>,
    // Declared before `surface` so Rust field drop order releases `ID2D1Bitmap` before its `ID2D1RenderTarget`.
    bg_bitmap: Option<ID2D1Bitmap>,
    bg_decoded_rt: usize,
    surface: Option<LayeredSurface>,
    hits: LockScreenHitMap,
    bg_path: Option<PathBuf>,
    bg_bytes: Option<Vec<u8>>,
    mode: LockScreenMode,
    user_name: String,
    reveal: SmoothValue,
    closing: bool,
    esc_was_down: bool,
    started_at: Instant,
    last_tick: Instant,
    last_frame: Instant,
}

impl Default for LockScreenController {
    fn default() -> Self {
        Self::new()
    }
}

impl LockScreenController {
    pub fn new() -> Self {
        let now = Instant::now();
        let user_name = std::env::var("USERNAME").unwrap_or_else(|_| "Studio".into());
        Self {
            hwnd: None,
            shared: None,
            surface: None,
            hits: LockScreenHitMap::default(),
            bg_path: None,
            bg_bytes: None,
            bg_bitmap: None,
            bg_decoded_rt: 0,
            mode: LockScreenMode::StudioLock,
            user_name,
            reveal: SmoothValue::new(0.0, Motion::emphasized()),
            closing: false,
            esc_was_down: false,
            started_at: now,
            last_tick: now,
            last_frame: now,
        }
    }

    pub fn is_open(&self) -> bool {
        self.hwnd.is_some()
    }

    pub fn is_boot_intro_open(&self) -> bool {
        self.hwnd.is_some() && self.mode.is_boot_intro()
    }

    pub fn open(&mut self, data_dir: &Path, custom_wallpaper: Option<&str>) {
        self.open_with_mode(data_dir, LockScreenMode::StudioLock, custom_wallpaper);
    }

    pub fn open_login_intro(
        &mut self,
        data_dir: &Path,
        cold_boot: bool,
        custom_wallpaper: Option<&str>,
    ) {
        let mode = if cold_boot {
            LockScreenMode::BootIntroCold
        } else {
            LockScreenMode::BootIntroUnlock
        };
        self.open_with_mode(data_dir, mode, custom_wallpaper);
    }

    fn open_with_mode(
        &mut self,
        data_dir: &Path,
        mode: LockScreenMode,
        custom_wallpaper: Option<&str>,
    ) {
        if let Some(hwnd) = self.hwnd {
            if unsafe { IsWindow(hwnd).as_bool() } {
                if self.mode.is_boot_intro() == mode.is_boot_intro() {
                    self.mode = mode;
                    self.closing = false;
                    self.started_at = Instant::now();
                    self.esc_was_down = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
                    if let Some(sh) = self.shared.as_mut() {
                        sh.pending_click = None;
                        sh.pending_key = None;
                    }
                    self.reveal.set_target(1.0);
                    return;
                }
                self.close_now();
            } else {
                self.close_now();
            }
        }
        self.mode = mode;
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let mut shared = Box::new(LockShared {
            pending_click: None,
            pending_key: None,
            dpi_scale: scale,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3AnimLockClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(lock_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut LockShared = &mut *shared;
            let title = to_wide("IslandNative Studio Lock Screen");
            let mut ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            if mode.is_boot_intro() {
                // Transient boot/unlock intro must never steal foreground focus from user apps
                ex_style |= WS_EX_NOACTIVATE;
            }
            CreateWindowExW(
                ex_style,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                screen.left_px,
                screen.top_px,
                screen.width_px,
                screen.height_px,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()
        };

        let Some(hwnd) = hwnd else {
            return;
        };

        let themes_dir = data_dir.join("themes");
        let sw_c = screen.width_px.clamp(1280, 1920);
        let sh_c = screen.height_px.clamp(720, 1080);
        let mut bg_candidates = Vec::new();
        if let Some(custom) = custom_wallpaper {
            let cp = PathBuf::from(custom.trim());
            if cp.is_file() {
                bg_candidates.push(cp);
            }
        }
        bg_candidates.push(themes_dir.join(format!("atelier-wp-retro-vintage-lofi4-{}x{}.png", sw_c, sh_c)));
        bg_candidates.push(themes_dir.join("atelier-wp-retro-vintage-lofi4-1920x1080.png"));
        if let Ok(rd) = std::fs::read_dir(&themes_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with("atelier-wp-retro-vintage-lofi4-") && name.ends_with(".png") {
                        bg_candidates.push(p);
                    }
                }
            }
        }
        bg_candidates.push(themes_dir.join("retro-vintage-lockscreen.png"));
        bg_candidates.push(themes_dir.join("retro-vintage-wallpaper.png"));
        let found_bg = bg_candidates.into_iter().find(|p| p.is_file());
        self.bg_bytes = found_bg.as_ref().and_then(|p| std::fs::read(p).ok());
        self.bg_path = found_bg;

        self.hwnd = Some(hwnd);
        self.shared = Some(shared);
        self.bg_bitmap = None;
        self.bg_decoded_rt = 0;
        self.surface = None;
        self.closing = false;
        self.esc_was_down = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
        self.reveal = SmoothValue::new(0.0, Motion::emphasized());
        self.reveal.set_target(1.0);
        let now = Instant::now();
        self.started_at = now;
        self.last_tick = now;
        self.last_frame = now - std::time::Duration::from_millis(40);

        unsafe {
            if mode.is_boot_intro() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn dismiss(&mut self) {
        if self.hwnd.is_some() && !self.closing {
            self.closing = true;
            // Faster, cleaner exit per impeccable motion rules
            self.reveal = SmoothValue::new(self.reveal.value(), Motion::snappy());
            self.reveal.set_target(0.0);
        }
    }

    pub fn close_now(&mut self) {
        self.bg_bitmap = None;
        self.bg_decoded_rt = 0;
        self.surface = None;
        self.bg_bytes = None;
        self.bg_path = None;
        if let Some(hwnd) = self.hwnd.take() {
            unsafe {
                if IsWindow(hwnd).as_bool() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
        self.shared = None;
        self.closing = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        d2d: &D2dContext,
        settings: &AppSettings,
        clock_text: &str,
        weather: &WeatherSnapshot,
        hardware: &HardwareSnapshot,
        media: &MediaSnapshot,
        wifi_online: bool,
        battery_percent: i32,
        is_charging: bool,
        has_battery: bool,
        unread_chat_count: u32,
        audio_energy: f32,
        fft_bands: &[f32; 12],
    ) -> LockScreenAction {
        let Some(hwnd) = self.hwnd else {
            return LockScreenAction::None;
        };
        if !unsafe { IsWindow(hwnd).as_bool() } {
            let was_intro = self.mode.is_boot_intro();
            let cold_boot = self.mode == LockScreenMode::BootIntroCold;
            self.close_now();
            return if was_intro {
                LockScreenAction::IntroFinished { cold_boot }
            } else {
                LockScreenAction::Unlocked
            };
        }

        // Edge-triggered Escape check so Esc always skips BootIntro even under WS_EX_NOACTIVATE
        let esc_down = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
        if esc_down && !self.esc_was_down {
            self.dismiss();
        }
        self.esc_was_down = esc_down;

        let mut action = LockScreenAction::None;
        let mut click = None;
        let mut key = None;
        if let Some(sh) = self.shared.as_mut() {
            click = sh.pending_click.take();
            key = sh.pending_key.take();
        }

        if let Some(vk) = key {
            if self.mode.is_boot_intro() {
                if matches!(vk, 0x1B | 0x20 | 0x0D) {
                    self.dismiss();
                }
            } else {
                match vk {
                    0x4C => {
                        // 'L' -> trigger native Windows LockWorkStation()
                        self.close_now();
                        return LockScreenAction::LockWindows;
                    }
                    0x1B | 0x20 | 0x0D => {
                        // Esc / Space / Enter -> smooth unlock back to desktop
                        self.dismiss();
                    }
                    _ => {}
                }
            }
        }

        if let Some((x, y)) = click {
            if self.mode.is_boot_intro() {
                self.dismiss();
            } else if !self.hits.win_lock_btn.is_empty() && self.hits.win_lock_btn.contains(x, y) {
                self.close_now();
                return LockScreenAction::LockWindows;
            } else if !self.hits.media_play_btn.is_empty() && self.hits.media_play_btn.contains(x, y) {
                action = LockScreenAction::MediaTogglePlay;
            } else {
                self.dismiss();
            }
        }

        let phase_sec = self.started_at.elapsed().as_secs_f32();
        if self.mode.is_boot_intro() && !self.closing && phase_sec >= BOOT_INTRO_AUTO_DISMISS_SEC {
            self.dismiss();
        }

        let dt = self.last_tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = Instant::now();
        let _ = self.reveal.tick(dt);
        let rev = self.reveal.value().clamp(0.0, 1.0);

        if self.closing && rev <= 0.02 {
            let was_intro = self.mode.is_boot_intro();
            let cold_boot = self.mode == LockScreenMode::BootIntroCold;
            self.close_now();
            return if was_intro {
                LockScreenAction::IntroFinished { cold_boot }
            } else {
                LockScreenAction::Unlocked
            };
        }

        // Throttle smoothly to ~30 FPS while Lock Screen / Intro is active
        if self.last_frame.elapsed().as_millis() < 32 {
            return action;
        }
        self.last_frame = Instant::now();

        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        if let Some(sh) = self.shared.as_mut() {
            sh.dpi_scale = scale;
        }
        let sw_dip = (screen.width_px as f32 / scale).round().max(320.0) as u32;
        let sh_dip = (screen.height_px as f32 / scale).round().max(240.0) as u32;

        if self.surface.is_none() {
            self.surface = LayeredSurface::new(d2d, sw_dip, sh_dip, scale).ok();
        }
        let Some(surface) = &mut self.surface else {
            self.close_now();
            return action;
        };
        let _ = surface.ensure_size(sw_dip, sh_dip, scale);

        let ram_pct = if hardware.ram_total_gb > 0.01 {
            (hardware.ram_used_gb / hardware.ram_total_gb * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let (yr, mo, dy) = get_local_date_ymd();
        let global_alpha = (rev * 255.0).round().clamp(1.0, 255.0) as u8;
        let mut new_hits = LockScreenHitMap::default();
        let bg_bitmap_slot = &mut self.bg_bitmap;
        let bg_rt_slot = &mut self.bg_decoded_rt;
        let bg_bytes_slot = &mut self.bg_bytes;
        let bg_path_ref = self.bg_path.as_deref();
        let _ = surface.render_and_present(
            hwnd,
            screen.left_px,
            screen.top_px,
            global_alpha,
            d2d,
            |rt, ctx| {
                let rt_raw = rt.as_raw() as usize;
                if *bg_rt_slot != rt_raw {
                    *bg_bitmap_slot = None;
                    // Mark this RT as attempted so a missing/corrupt file never loops 30x/sec
                    *bg_rt_slot = rt_raw;
                    let owned_bytes = bg_bytes_slot
                        .take()
                        .or_else(|| bg_path_ref.and_then(|p| std::fs::read(p).ok()));
                    if let Some(bytes) = owned_bytes {
                        if let Some(bmp) = ctx.decode_bitmap_once(rt, &bytes) {
                            *bg_bitmap_slot = Some(bmp);
                        }
                    }
                }
                let view = LockScreenView {
                    mode: self.mode,
                    clock_text: clock_text.to_string(),
                    date_text: format_lock_date_id(yr, mo, dy),
                    year: yr,
                    month: mo,
                    day: dy,
                    weekday_idx: calc_lock_weekday_idx(yr, mo, dy),
                    user_name: self.user_name.clone(),
                    weather: weather.clone(),
                    media: media.clone(),
                    cpu_percent: hardware.cpu_load.clamp(0.0, 100.0),
                    ram_percent: ram_pct,
                    wifi_online,
                    battery_percent,
                    is_charging,
                    has_battery,
                    unread_chat_count,
                    phase_sec,
                    reveal: rev,
                    audio_energy,
                    fft_bands: *fft_bands,
                    accent_hex: settings.accent_hex.clone(),
                    bg_bitmap: bg_bitmap_slot.as_ref(),
                    bg_bytes: bg_bytes_slot.as_deref(),
                };
                new_hits = draw_lock_screen_frame(rt, ctx, sw_dip as f32, sh_dip as f32, &view);
            },
        );
        self.hits = new_hits;
        action
    }
}

impl Drop for LockScreenController {
    fn drop(&mut self) {
        self.close_now();
    }
}

fn calc_lock_weekday_idx(year: i32, month: u32, day: u32) -> i32 {
    let m = if month < 3 { month + 12 } else { month } as i32;
    let y = if month < 3 { year - 1 } else { year };
    let k = y % 100;
    let j = y / 100;
    let h = (day as i32 + (13 * (m + 1)) / 5 + k + k / 4 + j / 4 + 5 * j).rem_euclid(7);
    // Convert Zeller (0=Sabtu, 1=Minggu..) -> 0=Minggu, 1=Senin..6=Sabtu
    (h + 6).rem_euclid(7)
}

fn format_lock_date_id(year: i32, month: u32, day: u32) -> String {
    let wd = calc_lock_weekday_idx(year, month, day);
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
        1 => "Januari",
        2 => "Februari",
        3 => "Maret",
        4 => "April",
        5 => "Mei",
        6 => "Juni",
        7 => "Juli",
        8 => "Agustus",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        _ => "Desember",
    };
    format!("{}, {} {}", day_name, day, month_name)
}

unsafe extern "system" fn lock_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut LockShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_CLOSE => {
                // Intercept Alt+F4 so controller cleanly tears down DIB/HWND instead of leaking
                sh.pending_key = Some(0x1B);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let sc = sh.dpi_scale.max(0.5);
                let x = ((lparam.0 & 0xFFFF) as i16) as f32 / sc;
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / sc;
                sh.pending_click = Some((x, y));
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                sh.pending_key = Some(wparam.0 as u32);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
