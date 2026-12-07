use island_core::{compute_snap_zone_rect, ScreenRectI, SnapZoneKind};
use island_win::system::to_wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    InvalidateRect, Rectangle, SelectObject, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CREATESTRUCTW, GWLP_USERDATA, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SW_SHOWNOACTIVATE,
    WM_DESTROY, WM_ERASEBKGND, WM_NCCREATE, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

struct SnapPreviewShared {
    label: String,
    destroyed: bool,
}

/// Lazy, 100% click-through glass zone preview shown ONLY while holding `Shift` + dragging a window.
/// Consumes `0 KB RAM` when not actively snapping.
pub struct SnapPreviewOverlay {
    hwnd: HWND,
    shared: Box<SnapPreviewShared>,
    last_zone: Option<SnapZoneKind>,
    last_rect: ScreenRectI,
}

impl SnapPreviewOverlay {
    pub fn show_zone(work: ScreenRectI, zone: SnapZoneKind) -> Option<Self> {
        let target = compute_snap_zone_rect(work, zone, 8);
        let mut shared = Box::new(SnapPreviewShared {
            label: format!("Shift+Lepas · {}", zone.label()),
            destroyed: false,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3SnapPreviewClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(snap_preview_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut SnapPreviewShared = &mut *shared;
            let title = to_wide("Snap Zone — IslandNative");
            let h = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                target.left,
                target.top,
                target.width().max(120),
                target.height().max(120),
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?;
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 110, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(h, None, false);
            h
        };

        Some(Self {
            hwnd,
            shared,
            last_zone: Some(zone),
            last_rect: target,
        })
    }

    pub fn update_zone(&mut self, work: ScreenRectI, zone: SnapZoneKind) {
        if self.shared.destroyed {
            return;
        }
        let target = compute_snap_zone_rect(work, zone, 8);
        if self.last_zone == Some(zone) && self.last_rect == target {
            return;
        }
        self.last_zone = Some(zone);
        self.last_rect = target;
        self.shared.label = format!("Shift+Lepas · {}", zone.label());
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                target.left,
                target.top,
                target.width().max(120),
                target.height().max(120),
                SWP_NOACTIVATE,
            );
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }
}

impl Drop for SnapPreviewOverlay {
    fn drop(&mut self) {
        unsafe {
            if !self.shared.destroyed && !self.hwnd.0.is_null() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn snap_preview_wnd_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SnapPreviewShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_DESTROY => {
                sh.destroyed = true;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);

                // Translucent sky-blue glass fill + bright border
                let fill = CreateSolidBrush(COLORREF(0x0066_3B16)); // warm steel-blue BGR
                let _ = FillRect(hdc, &client, fill);
                let pen = CreatePen(PS_SOLID, 3, COLORREF(0x00F8_BD38)); // #38BDF8 BGR
                let old_pen = SelectObject(hdc, pen);
                let old_br = SelectObject(hdc, fill);
                let _ = Rectangle(hdc, 2, 2, (client.right - 2).max(4), (client.bottom - 2).max(4));
                let _ = SelectObject(hdc, old_pen);
                let _ = SelectObject(hdc, old_br);
                let _ = DeleteObject(pen);
                let _ = DeleteObject(fill);

                // Centered zone label
                let _ = SetBkMode(hdc, TRANSPARENT);
                let _ = SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                let mut text = to_wide(&sh.label);
                let tlen = text.len().saturating_sub(1);
                let _ = DrawTextW(
                    hdc,
                    &mut text[..tlen],
                    &mut client,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
