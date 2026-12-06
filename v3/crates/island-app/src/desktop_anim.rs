use island_core::settings::AppSettings;
use island_core::theme::CustomTheme;
use island_win::bg_anim_draw::{
    draw_aquarium_anim, draw_cat_sleep_anim, draw_lofi_blinds_and_clock_anim,
    draw_lofi_cat_center_anim, draw_lofi_cat_right_anim, draw_lofi_keyboard_glow_anim,
    draw_lofi_lamp_glow_anim, draw_oscilloscope_anim,
};
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::system::{get_primary_screen_info, to_wide};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, IsZoomed,
    RegisterClassExW, SetWindowPos, ShowWindow, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_WINDOWPOSCHANGING, WINDOWPOS, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AnimZone {
    Oscilloscope,
    Aquarium,
    CatSleep,
    Jellyfish,
    LampDust,
}

impl AnimZone {
    /// Percentage bounds `(x_frac, y_frac, w_frac, h_frac)` mapped precisely to the active wallpaper.
    fn rect_frac(self, is_vintage: bool) -> (f32, f32, f32, f32) {
        if is_vintage {
            match self {
                // All 5 living animations aligned to the hand-inked Lo-Fi Green & Sunset Desk:
                // 1. Sunset blinds golden dust motes + live ticking analog alarm clock
                Self::LampDust => (0.000, 0.000, 0.220, 0.520),
                // 2. Sleeping Black Cat #1 under center monitor (organic breathing + floating zzz)
                Self::CatSleep => (0.280, 0.468, 0.160, 0.160),
                // 3. Sleeping Black Cat #2 on right shelf (out-of-phase breathing + lamp rim glow)
                Self::Jellyfish => (0.785, 0.358, 0.172, 0.165),
                // 4. Right green desk lamp warm glow + Soot Sprite blink & star twinkle
                Self::Aquarium => (0.840, 0.170, 0.160, 0.340),
                // 5. Audio-reactive mechanical keyboard coral/sage wave
                Self::Oscilloscope => (0.162, 0.688, 0.245, 0.112),
            }
        } else {
            match self {
                Self::Oscilloscope => (0.450, 0.785, 0.058, 0.095),
                Self::Aquarium => (0.072, 0.685, 0.218, 0.215),
                Self::CatSleep => (0.745, 0.465, 0.175, 0.430),
                Self::Jellyfish | Self::LampDust => (0.0, 0.0, 0.0, 0.0),
            }
        }
    }
}

struct AnimOverlay {
    zone: AnimZone,
    hwnd: HWND,
    surface: Option<LayeredSurface>,
    visible: bool,
}

impl AnimOverlay {
    fn create(zone: AnimZone) -> Option<Self> {
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3BgAnimClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(bg_anim_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let title = to_wide("IslandNative Live BG Anim");
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                hinst,
                None,
            )
            .ok()?
        };

        Some(Self {
            zone,
            hwnd,
            surface: None,
            visible: false,
        })
    }

    fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        d2d: &D2dContext,
        is_vintage: bool,
        screen_left_px: i32,
        screen_top_px: i32,
        screen_w_dip: f32,
        screen_h_dip: f32,
        dpi_scale: f32,
        phase_sec: f32,
        audio_energy: f32,
        fft_bands: &[f32; 12],
    ) {
        let (xf, yf, wf, hf) = self.zone.rect_frac(is_vintage);
        if wf <= 0.001 || hf <= 0.001 {
            self.hide();
            return;
        }
        let w_dip = (screen_w_dip * wf).round().clamp(48.0, screen_w_dip.max(48.0)) as u32;
        let h_dip = (screen_h_dip * hf).round().clamp(48.0, screen_h_dip.max(48.0)) as u32;
        let x_px = screen_left_px + (screen_w_dip * xf * dpi_scale).round() as i32;
        let y_px = screen_top_px + (screen_h_dip * yf * dpi_scale).round() as i32;

        if self.surface.is_none() {
            self.surface = LayeredSurface::new(d2d, w_dip, h_dip, dpi_scale).ok();
        }
        let Some(surface) = &mut self.surface else {
            return;
        };
        let _ = surface.ensure_size(w_dip, h_dip, dpi_scale);

        let zone = self.zone;
        let _ = surface.render_and_present(self.hwnd, x_px, y_px, 255, d2d, |rt, ctx| {
            if is_vintage {
                match zone {
                    AnimZone::LampDust => {
                        draw_lofi_blinds_and_clock_anim(rt, ctx, w_dip as f32, h_dip as f32, phase_sec);
                    }
                    AnimZone::CatSleep => {
                        draw_lofi_cat_center_anim(rt, ctx, w_dip as f32, h_dip as f32, phase_sec);
                    }
                    AnimZone::Jellyfish => {
                        draw_lofi_cat_right_anim(rt, ctx, w_dip as f32, h_dip as f32, phase_sec);
                    }
                    AnimZone::Aquarium => {
                        draw_lofi_lamp_glow_anim(rt, ctx, w_dip as f32, h_dip as f32, phase_sec);
                    }
                    AnimZone::Oscilloscope => {
                        draw_lofi_keyboard_glow_anim(
                            rt,
                            ctx,
                            w_dip as f32,
                            h_dip as f32,
                            phase_sec,
                            audio_energy,
                            fft_bands,
                        );
                    }
                }
            } else {
                match zone {
                    AnimZone::Oscilloscope => {
                        draw_oscilloscope_anim(rt, ctx, w_dip as f32, h_dip as f32, phase_sec, audio_energy, fft_bands);
                    }
                    AnimZone::Aquarium => {
                        draw_aquarium_anim(rt, w_dip as f32, h_dip as f32, phase_sec);
                    }
                    AnimZone::CatSleep => {
                        draw_cat_sleep_anim(rt, ctx, w_dip as f32, h_dip as f32, phase_sec);
                    }
                    AnimZone::Jellyfish | AnimZone::LampDust => {}
                }
            }
        });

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
            if !self.visible {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible = true;
            }
        }
    }
}

impl Drop for AnimOverlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Ultra-lightweight Living 3D Cyber-Lab Micro-Animations (`< 1% CPU`, `0.0%` auto-pause when maximized/fullscreen).
pub struct DesktopAnimHost {
    overlays: Vec<AnimOverlay>,
    started_at: Instant,
    last_frame: Instant,
}

impl DesktopAnimHost {
    pub fn create() -> Option<Self> {
        let mut overlays = Vec::with_capacity(5);
        for z in [
            AnimZone::Oscilloscope,
            AnimZone::Aquarium,
            AnimZone::CatSleep,
            AnimZone::Jellyfish,
            AnimZone::LampDust,
        ] {
            if let Some(ov) = AnimOverlay::create(z) {
                overlays.push(ov);
            }
        }
        if overlays.is_empty() {
            return None;
        }
        let now = Instant::now();
        Some(Self {
            overlays,
            started_at: now,
            last_frame: now,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        d2d: &D2dContext,
        settings: &AppSettings,
        fullscreen_hidden: bool,
        theme: &CustomTheme,
        audio_energy: f32,
        fft_bands: &[f32; 12],
    ) {
        let fg_maximized = unsafe {
            let fg = GetForegroundWindow();
            !fg.0.is_null() && IsZoomed(fg).as_bool()
        };
        let should_run = settings.live_bg_anim_enabled
            && settings.atelier_wallpaper_enabled
            && (theme.id == "pixel-lab" || theme.id == "retro-vintage")
            && !fullscreen_hidden
            && !fg_maximized;

        if !should_run {
            for ov in &mut self.overlays {
                ov.hide();
            }
            return;
        }

        // Sync cleanly 1:1 with the 40ms logic timer (~25 FPS silky-smooth ambient motion)
        if self.last_frame.elapsed().as_millis() < 32 {
            return;
        }
        self.last_frame = Instant::now();

        let screen = get_primary_screen_info();
        let dpi = screen.dpi_scale.max(0.5);
        let sw = (screen.width_px as f32 / dpi).max(320.0);
        let sh = (screen.height_px as f32 / dpi).max(200.0);
        let phase_sec = self.started_at.elapsed().as_secs_f32();

        let is_vintage = theme.id.eq_ignore_ascii_case("retro-vintage");
        for ov in &mut self.overlays {
            ov.render(
                d2d,
                is_vintage,
                screen.left_px,
                screen.top_px,
                sw,
                sh,
                dpi,
                phase_sec,
                audio_energy,
                fft_bands,
            );
        }
    }
}

unsafe extern "system" fn bg_anim_wnd_proc(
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
