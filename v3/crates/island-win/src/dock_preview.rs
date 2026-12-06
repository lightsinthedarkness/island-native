use crate::system::{get_primary_screen_info, get_window_dpi_scale, to_wide};
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWMWA_BORDER_COLOR,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY,
    DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    InvalidateRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER,
    FF_DONTCARE, FW_SEMIBOLD, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CREATESTRUCTW, GWLP_USERDATA,
    HWND_TOPMOST, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_ERASEBKGND, WM_NCCREATE,
    WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const PREVIEW_W_DIP: f64 = 248.0;
const PREVIEW_H_DIP: f64 = 166.0;

struct PreviewState {
    title: String,
}

/// Separate non-layered macOS-style window hosting a live DWM window thumbnail (`DwmRegisterThumbnail`).
/// Must be non-layered because DWM thumbnails cannot render onto `WS_EX_LAYERED` `UpdateLayeredWindow` windows.
pub struct DockPreviewWindow {
    hwnd: HWND,
    state: Box<PreviewState>,
    thumb: isize,
    current_target: isize,
    visible: bool,
    last_bounds: (i32, i32, i32, i32),
}

impl DockPreviewWindow {
    pub fn create() -> Option<Self> {
        let mut state = Box::new(PreviewState {
            title: String::new(),
        });
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3DockPreviewClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(preview_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let state_ptr: *mut PreviewState = &mut *state;
            let title = to_wide("IslandNative Preview");
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                -2000,
                -2000,
                248,
                166,
                None,
                None,
                hinst,
                Some(state_ptr as *const _),
            )
            .ok()?;

            // Apply Windows 11 rounded corners + subtle dark border
            let pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const _ as *const c_void,
                std::mem::size_of_val(&pref) as u32,
            );
            let border: u32 = 0x003A_3A3C; // COLORREF BGR for #3C3A3A
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border as *const _ as *const c_void,
                std::mem::size_of_val(&border) as u32,
            );
            hwnd
        };

        Some(Self {
            hwnd,
            state,
            thumb: 0,
            current_target: 0,
            visible: false,
            last_bounds: (0, 0, 0, 0),
        })
    }

    pub fn show_for_window(
        &mut self,
        target_hwnd: isize,
        title: &str,
        anchor_center_x_dip: f64,
        dock_top_dip: f64,
        dpi_scale: f32,
    ) {
        if target_hwnd == 0 {
            self.hide();
            return;
        }
        let scale = dpi_scale.max(0.5) as f64;
        let screen = get_primary_screen_info();
        let min_left = screen.left_dip() + 8.0;
        let max_left = (screen.left_dip() + screen.width_dip() - PREVIEW_W_DIP - 8.0).max(min_left);
        let clamped_left = (anchor_center_x_dip - PREVIEW_W_DIP * 0.5).clamp(min_left, max_left);
        let w_px = (PREVIEW_W_DIP * scale).round() as i32;
        let h_px = (PREVIEW_H_DIP * scale).round() as i32;
        let left_px = (clamped_left * scale).round() as i32;
        let top_px = ((dock_top_dip - PREVIEW_H_DIP - 8.0).max(8.0) * scale).round() as i32;
        let bounds = (left_px, top_px, w_px, h_px);

        let title_changed = self.state.title != title;
        if title_changed {
            self.state.title = title.to_string();
        }

        unsafe {
            if !self.visible || bounds != self.last_bounds {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    left_px,
                    top_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE,
                );
                self.last_bounds = bounds;
            }
            if !self.visible {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible = true;
            }
            if title_changed {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }

        if self.current_target != target_hwnd || self.thumb == 0 {
            self.unregister_thumb();
            unsafe {
                if let Ok(th) = DwmRegisterThumbnail(self.hwnd, HWND(target_hwnd as *mut c_void)) {
                    if th != 0 {
                        let pad = (10.0 * scale).round() as i32;
                        let top = (30.0 * scale).round() as i32;
                        let avail_w = (w_px - pad * 2).max(16);
                        let avail_h = (h_px - top - pad).max(16);
                        let mut dest = RECT {
                            left: pad,
                            top,
                            right: pad + avail_w,
                            bottom: top + avail_h,
                        };
                        // Preserve source window aspect ratio cleanly (letterbox centered)
                        if let Ok(src_sz) = DwmQueryThumbnailSourceSize(th) {
                            if src_sz.cx > 0 && src_sz.cy > 0 {
                                let ratio = (avail_w as f64 / src_sz.cx as f64)
                                    .min(avail_h as f64 / src_sz.cy as f64);
                                let dw = ((src_sz.cx as f64 * ratio).round() as i32).clamp(16, avail_w);
                                let dh = ((src_sz.cy as f64 * ratio).round() as i32).clamp(16, avail_h);
                                let dx = pad + (avail_w - dw) / 2;
                                let dy = top + (avail_h - dh) / 2;
                                dest = RECT {
                                    left: dx,
                                    top: dy,
                                    right: dx + dw,
                                    bottom: dy + dh,
                                };
                            }
                        }
                        let props = DWM_THUMBNAIL_PROPERTIES {
                            dwFlags: DWM_TNP_RECTDESTINATION
                                | DWM_TNP_OPACITY
                                | DWM_TNP_VISIBLE
                                | DWM_TNP_SOURCECLIENTAREAONLY,
                            rcDestination: dest,
                            opacity: 255,
                            fVisible: true.into(),
                            fSourceClientAreaOnly: false.into(),
                            ..Default::default()
                        };
                        let _ = DwmUpdateThumbnailProperties(th, &props);
                        self.thumb = th;
                        self.current_target = target_hwnd;
                    }
                }
            }
        }
    }

    pub fn hide(&mut self) {
        self.unregister_thumb();
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    fn unregister_thumb(&mut self) {
        if self.thumb != 0 {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.thumb);
            }
            self.thumb = 0;
        }
        self.current_target = 0;
    }
}

impl Drop for DockPreviewWindow {
    fn drop(&mut self) {
        self.unregister_thumb();
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn preview_wnd_proc(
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
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        // Dark macOS surface #1C1C1E
        let bg = CreateSolidBrush(COLORREF(0x001E_1C1C));
        let _ = FillRect(hdc, &rc, bg);
        let _ = DeleteObject(bg);

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PreviewState;
        if !ptr.is_null() {
            let st = &*ptr;
            let scale = get_window_dpi_scale(hwnd).max(0.5);
            let font_h = -(12.5 * scale).round() as i32;
            let face = to_wide("Segoe UI Variable Text");
            let hfont = CreateFontW(
                font_h,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                PCWSTR(face.as_ptr()),
            );
            let old = SelectObject(hdc, hfont);
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00F5_F5F7));
            let mut tr = RECT {
                left: (12.0 * scale).round() as i32,
                top: (6.0 * scale).round() as i32,
                right: rc.right - (12.0 * scale).round() as i32,
                bottom: (28.0 * scale).round() as i32,
            };
            let mut wtitle = to_wide(&st.title);
            let len = wtitle.len().saturating_sub(1);
            let _ = DrawTextW(
                hdc,
                &mut wtitle[..len],
                &mut tr,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            SelectObject(hdc, old);
            let _ = DeleteObject(hfont);
        }

        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
