use island_win::system::{get_primary_screen_info, to_wide};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    InvalidateRect, Rectangle, SelectObject, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics,
    GetWindowLongPtrW, LoadCursorW, RegisterClassExW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW, GWLP_USERDATA,
    IDC_CROSS, LWA_ALPHA, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE,
    WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCCREATE, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

struct OcrOverlayShared {
    origin_x: i32,
    origin_y: i32,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    result_rect: Option<(i32, i32, i32, i32)>,
    cancelled: bool,
    destroyed: bool,
}

/// Ultra-lightweight lazy virtual-screen drag selector for Instant Screen OCR (`0 KB RAM` when closed).
/// Uses pure GDI layered alpha tint (zero large D2D surface) and hides immediately on finish/cancel.
pub struct OcrOverlayHost {
    hwnd: HWND,
    shared: Box<OcrOverlayShared>,
}

impl OcrOverlayHost {
    pub fn open() -> Option<Self> {
        let (vx, vy, vw, vh) = unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if w > 0 && h > 0 {
                (x, y, w, h)
            } else {
                let s = get_primary_screen_info();
                (s.left_px, s.top_px, s.width_px, s.height_px)
            }
        };
        let mut shared = Box::new(OcrOverlayShared {
            origin_x: vx,
            origin_y: vy,
            dragging: false,
            start_x: 0,
            start_y: 0,
            cur_x: 0,
            cur_y: 0,
            result_rect: None,
            cancelled: false,
            destroyed: false,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3OcrOverlayClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(ocr_overlay_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut OcrOverlayShared = &mut *shared;
            let title = to_wide("Screen OCR — IslandNative");
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                vx,
                vy,
                vw,
                vh,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?;
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 108, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = InvalidateRect(h, None, false);
            h
        };

        Some(Self { hwnd, shared })
    }

    /// Returns `(Option<(x_px, y_px, w_px, h_px)>, finished)`.
    pub fn poll(&mut self) -> (Option<(i32, i32, i32, i32)>, bool) {
        if let Some(rc) = self.shared.result_rect.take() {
            if !self.shared.destroyed {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            return (Some(rc), true);
        }
        if self.shared.cancelled || self.shared.destroyed {
            if !self.shared.destroyed {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            return (None, true);
        }
        (None, false)
    }
}

impl Drop for OcrOverlayHost {
    fn drop(&mut self) {
        unsafe {
            if !self.shared.destroyed && !self.hwnd.0.is_null() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn ocr_overlay_wnd_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OcrOverlayShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_CLOSE => {
                sh.cancelled = true;
                let _ = ShowWindow(hwnd, SW_HIDE);
                return LRESULT(0);
            }
            WM_DESTROY => {
                sh.cancelled = true;
                sh.destroyed = true;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return LRESULT(0);
            }
            WM_ACTIVATE => {
                if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && sh.result_rect.is_none() {
                    if sh.dragging {
                        sh.dragging = false;
                        let _ = ReleaseCapture();
                    }
                    sh.cancelled = true;
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => {
                if sh.dragging {
                    sh.dragging = false;
                    let _ = InvalidateRect(hwnd, None, false);
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if wparam.0 as u16 == VK_ESCAPE.0 {
                    if sh.dragging {
                        sh.dragging = false;
                        let _ = ReleaseCapture();
                    }
                    sh.cancelled = true;
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return LRESULT(0);
            }
            WM_RBUTTONDOWN => {
                if sh.dragging {
                    sh.dragging = false;
                    let _ = ReleaseCapture();
                }
                sh.cancelled = true;
                let _ = ShowWindow(hwnd, SW_HIDE);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                sh.dragging = true;
                sh.start_x = x;
                sh.start_y = y;
                sh.cur_x = x;
                sh.cur_y = y;
                let _ = SetCapture(hwnd);
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if sh.dragging {
                    sh.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    sh.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let _ = InvalidateRect(hwnd, None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if sh.dragging {
                    sh.dragging = false;
                    let _ = ReleaseCapture();
                    sh.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    sh.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let x0 = sh.start_x.min(sh.cur_x);
                    let y0 = sh.start_y.min(sh.cur_y);
                    let w = (sh.cur_x - sh.start_x).abs();
                    let h = (sh.cur_y - sh.start_y).abs();
                    if w >= 8 && h >= 8 {
                        sh.result_rect = Some((sh.origin_x + x0, sh.origin_y + y0, w, h));
                    } else {
                        sh.cancelled = true;
                    }
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let bg = CreateSolidBrush(COLORREF(0x0018_1410));
                let _ = FillRect(hdc, &ps.rcPaint, bg);
                let _ = DeleteObject(bg);

                // Top instruction banner centered against full client rect (never shifts on partial paint)
                let banner_w = 480;
                let bx = ((client.right - client.left) - banner_w) / 2;
                let mut banner = RECT {
                    left: bx.max(20),
                    top: 24,
                    right: (bx + banner_w).max(200),
                    bottom: 60,
                };
                let pill_br = CreateSolidBrush(COLORREF(0x0026_2018));
                let _ = FillRect(hdc, &banner, pill_br);
                let _ = DeleteObject(pill_br);
                let _ = SetBkMode(hdc, TRANSPARENT);
                let _ = SetTextColor(hdc, COLORREF(0x00FF_F8F0));
                let mut hint = to_wide("Screen OCR · Tarik kotak di sekitar teks · Esc / Klik Kanan Batal");
                let hint_len = hint.len().saturating_sub(1);
                let _ = DrawTextW(
                    hdc,
                    &mut hint[..hint_len],
                    &mut banner,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                // Selection rectangle while dragging
                if sh.dragging {
                    let x0 = sh.start_x.min(sh.cur_x);
                    let y0 = sh.start_y.min(sh.cur_y);
                    let x1 = sh.start_x.max(sh.cur_x);
                    let y1 = sh.start_y.max(sh.cur_y);
                    let pen = CreatePen(PS_SOLID, 2, COLORREF(0x00F8_BD38)); // #38BDF8 in BGR
                    let fill = CreateSolidBrush(COLORREF(0x0048_3620));
                    let old_pen = SelectObject(hdc, pen);
                    let old_br = SelectObject(hdc, fill);
                    let _ = Rectangle(hdc, x0, y0, x1, y1);
                    let _ = SelectObject(hdc, old_pen);
                    let _ = SelectObject(hdc, old_br);
                    let _ = DeleteObject(pen);
                    let _ = DeleteObject(fill);
                }

                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
