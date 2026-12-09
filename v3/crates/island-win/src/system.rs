use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetFocus, GetLastInputInfo, SetFocus, LASTINPUTINFO, VK_LBUTTON,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, MessageBoxW,
    PostMessageW, SetForegroundWindow, SetWindowLongW, SetWindowPos, TrackPopupMenu, GWL_EXSTYLE,
    GWL_STYLE, GW_HWNDPREV, HMENU, HWND_TOPMOST, MB_ICONWARNING, MB_OK, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, TRACK_POPUP_MENU_FLAGS, WM_NULL,
    WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_MAXIMIZE,
    WS_THICKFRAME,
};

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn init_ui_thread_environment() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Option<Self> {
        let wide = to_wide(name);
        unsafe {
            let h = CreateMutexW(None, true, PCWSTR(wide.as_ptr())).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Self { handle: h })
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_invalid() {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

/// Checks if a running `IslandNative.exe` resides under `\IslandNative\v2\`.
pub fn is_v2_running() -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let name_len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..name_len]);
                if exe_name.eq_ignore_ascii_case("IslandNative.exe") {
                    if let Ok(proc_h) =
                        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID)
                    {
                        let mut buf = [0u16; 512];
                        let mut size = buf.len() as u32;
                        if QueryFullProcessImageNameW(
                            proc_h,
                            PROCESS_NAME_WIN32,
                            PWSTR(buf.as_mut_ptr()),
                            &mut size,
                        )
                        .is_ok()
                        {
                            let full = String::from_utf16_lossy(&buf[..size as usize]);
                            if full.to_ascii_lowercase().contains("\\islandnative\\v2\\") {
                                found = true;
                            }
                        }
                        let _ = CloseHandle(proc_h);
                    }
                    if found {
                        break;
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

pub fn show_warning_box(title: &str, message: &str) {
    let t = to_wide(title);
    let m = to_wide(message);
    unsafe {
        MessageBoxW(None, PCWSTR(m.as_ptr()), PCWSTR(t.as_ptr()), MB_OK | MB_ICONWARNING);
    }
}

pub fn get_window_dpi_scale(hwnd: HWND) -> f32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi > 0 {
            dpi as f32 / 96.0
        } else {
            1.0
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PrimaryScreenInfo {
    pub left_px: i32,
    pub top_px: i32,
    pub width_px: i32,
    pub height_px: i32,
    pub work_bottom_px: i32,
    pub dpi_scale: f32,
}

impl PrimaryScreenInfo {
    pub fn left_dip(self) -> f64 {
        self.left_px as f64 / self.dpi_scale as f64
    }
    pub fn width_dip(self) -> f64 {
        self.width_px as f64 / self.dpi_scale as f64
    }
    pub fn bottom_dip(self) -> f64 {
        (self.top_px + self.height_px) as f64 / self.dpi_scale as f64
    }
}

pub fn get_primary_screen_info() -> PrimaryScreenInfo {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let scale = if dpi_x > 0 { dpi_x as f32 / 96.0 } else { 1.0 };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            PrimaryScreenInfo {
                left_px: mi.rcMonitor.left,
                top_px: mi.rcMonitor.top,
                width_px: mi.rcMonitor.right - mi.rcMonitor.left,
                height_px: mi.rcMonitor.bottom - mi.rcMonitor.top,
                work_bottom_px: mi.rcWork.bottom,
                dpi_scale: scale,
            }
        } else {
            PrimaryScreenInfo {
                left_px: 0,
                top_px: 0,
                width_px: 1920,
                height_px: 1080,
                work_bottom_px: 1040,
                dpi_scale: scale,
            }
        }
    }
}

pub fn get_cursor_pos_px() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

pub fn is_left_mouse_button_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
}

pub fn set_window_click_through(hwnd: HWND, click_through: bool) {
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let next = if click_through {
            ex | WS_EX_TRANSPARENT.0 as i32
        } else {
            ex & !(WS_EX_TRANSPARENT.0 as i32)
        };
        if next != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

/// Re-assert `HWND_TOPMOST` on an overlay window (Notch / Dock) without stealing focus or moving it.
pub fn ensure_window_topmost(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn rects_overlap(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

/// Returns `true` when `hwnd` lost its `WS_EX_TOPMOST` style OR an external visible uncloaked
/// window currently overlaps it from above in the Z-order band.
pub fn is_window_demoted_or_occluded(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) == 0 {
            return true;
        }
        let mut my_rc = RECT::default();
        if GetWindowRect(hwnd, &mut my_rc).is_err()
            || my_rc.right <= my_rc.left
            || my_rc.bottom <= my_rc.top
        {
            return false;
        }
        let mut cur = hwnd;
        for _ in 0..24 {
            let Ok(prev) = GetWindow(cur, GW_HWNDPREV) else {
                break;
            };
            if prev.0.is_null() || prev == cur {
                break;
            }
            cur = prev;
            if !IsWindowVisible(cur).as_bool() {
                continue;
            }
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(
                cur,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                continue;
            }
            let mut rc = RECT::default();
            if GetWindowRect(cur, &mut rc).is_err() || rc.right <= rc.left || rc.bottom <= rc.top {
                continue;
            }
            if !rects_overlap(my_rc, rc) {
                continue;
            }
            let mut cls_buf = [0u16; 128];
            let clen = GetClassNameW(cur, &mut cls_buf);
            let cls = String::from_utf16_lossy(&cls_buf[..clen.max(0) as usize]);
            if cls.starts_with("IslandNativeV3")
                || matches!(
                    cls.as_str(),
                    "tooltips_class32"
                        | "IME"
                        | "MSCTFIME UI"
                        | "XamlExplorerHostIslandWindow"
                        | "Windows.UI.Core.CoreWindow"
                        | "MultitaskingViewFrame"
                        | "ForegroundStaging"
                        | "NotifyIconOverflowWindow"
                        | "TopLevelWindowForOverflowXamlIsland"
                        | "#32768"
                )
            {
                continue;
            }
            return true;
        }
        false
    }
}

pub fn set_window_no_activate(hwnd: HWND, no_activate: bool) {
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as i32;
        let next = if no_activate {
            ex | WS_EX_NOACTIVATE.0 as i32
        } else {
            ex & !(WS_EX_NOACTIVATE.0 as i32)
        };
        if next != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// Reliably activate and assign Win32 keyboard focus to a floating overlay window (e.g. Notch reply box)
/// even when another application currently owns the Windows foreground lock.
/// Returns `true` if `hwnd` holds Win32 keyboard focus (`GetFocus() == hwnd`) after activation.
pub fn activate_window_for_typing(hwnd: HWND) -> bool {
    set_window_no_activate(hwnd, false);
    unsafe {
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(fg_tid, cur_tid, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
        let ok = GetFocus() == hwnd;
        if attached {
            let _ = AttachThreadInput(fg_tid, cur_tid, false);
        }
        ok
    }
}

pub fn get_system_idle_seconds() -> f64 {
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut info).as_bool() {
            let now = GetTickCount();
            now.wrapping_sub(info.dwTime) as f64 / 1000.0
        } else {
            0.0
        }
    }
}

pub fn is_foreground_fullscreen(ignore_hwnd: HWND) -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == ignore_hwnd {
            return false;
        }
        let mut cls_buf = [0u16; 128];
        let clen = GetClassNameW(fg, &mut cls_buf);
        let cls = String::from_utf16_lossy(&cls_buf[..clen.max(0) as usize]);
        // Never treat Desktop wallpaper, Windows 11 shell overlays (Alt-Tab/Task View/Start),
        // or our own windows as exclusive fullscreen!
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "XamlExplorerHostIslandWindow"
                | "MultitaskingViewFrame"
                | "ForegroundStaging"
                | "TaskListThumbnailWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ) || cls.starts_with("IslandNativeV3")
        {
            return false;
        }
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        // Maximized or resizable windowed apps (including custom-chrome Electron/Qt apps that drop
        // WS_CAPTION while keeping WS_THICKFRAME to fill the reclaimed work area) are NOT exclusive fullscreen.
        if (style & WS_MAXIMIZE.0) != 0
            || (style & WS_THICKFRAME.0) != 0
            || (style & WS_CAPTION.0) == WS_CAPTION.0
        {
            return false;
        }
        let mut rc = RECT::default();
        if GetWindowRect(fg, &mut rc).is_err() {
            return false;
        }
        let screen = get_primary_screen_info();
        rc.left <= screen.left_px
            && rc.top <= screen.top_px
            && rc.right >= screen.left_px + screen.width_px
            && rc.bottom >= screen.top_px + screen.height_px
    }
}

/// Safely show a Win32 popup menu from a `WS_EX_NOACTIVATE` overlay/tray window.
/// Temporarily clears `WS_EX_NOACTIVATE`, focuses the owner, shows `TrackPopupMenu`,
/// posts `WM_NULL` (KB135788), and restores `WS_EX_NOACTIVATE` so clicking outside always dismisses cleanly.
pub fn track_popup_menu_safely(
    hwnd: HWND,
    hmenu: HMENU,
    flags: TRACK_POPUP_MENU_FLAGS,
    x: i32,
    y: i32,
) -> usize {
    unsafe {
        let orig_ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let had_no_act = (orig_ex & WS_EX_NOACTIVATE.0 as i32) != 0;
        if had_no_act {
            SetWindowLongW(hwnd, GWL_EXSTYLE, orig_ex & !(WS_EX_NOACTIVATE.0 as i32));
        }
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(hmenu, flags, x, y, 0, hwnd, None);
        let _ = PostMessageW(hwnd, WM_NULL, None, None);
        if had_no_act {
            let cur = GetWindowLongW(hwnd, GWL_EXSTYLE);
            SetWindowLongW(hwnd, GWL_EXSTYLE, cur | WS_EX_NOACTIVATE.0 as i32);
        }
        cmd.0 as usize
    }
}

pub fn get_local_time_hhmm() -> String {
    unsafe {
        let st = GetLocalTime();
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    }
}

pub fn get_local_time_hhmmss() -> String {
    unsafe {
        let st = GetLocalTime();
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
    }
}

pub fn get_local_date_ymd() -> (i32, u32, u32) {
    unsafe {
        let st = GetLocalTime();
        (st.wYear as i32, st.wMonth as u32, st.wDay as u32)
    }
}

pub fn get_power_snapshot() -> (i32, bool, bool) {
    unsafe {
        let mut sps = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut sps).is_ok() {
            let has_battery = (sps.BatteryFlag & 128) == 0 && sps.BatteryFlag != 255;
            let pct = if sps.BatteryLifePercent <= 100 {
                sps.BatteryLifePercent as i32
            } else {
                100
            };
            let charging = sps.ACLineStatus == 1;
            (pct, charging, has_battery)
        } else {
            (100, true, false)
        }
    }
}

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;

pub fn read_clipboard_text() -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return None;
        }
        if OpenClipboard(None).is_err() {
            return None;
        }
        let mut result = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0 as *mut _)) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 65536 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                result = Some(String::from_utf16_lossy(slice));
                let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0 as *mut _));
            }
        }
        let _ = CloseClipboard();
        result
    }
}

pub fn write_clipboard_text(text: &str) -> bool {
    let wide = to_wide(text);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                if SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0 as *mut _)).is_ok() {
                    true
                } else {
                    let _ = windows::Win32::Foundation::GlobalFree(hmem);
                    false
                }
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(hmem);
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

/// Normalize text (strip BOM/zero-width/CRLF/trailing spaces) and copy as pure plain text (`CF_UNICODETEXT`).
pub fn write_clipboard_plain_text(raw: &str) -> bool {
    let plain = island_core::normalize_plain_text(raw);
    if plain.is_empty() {
        return false;
    }
    write_clipboard_text(&plain)
}

/// Read an image (`CF_DIB`) from the Windows clipboard and encode it as PNG bytes via WIC.
pub fn read_clipboard_image_png() -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBitmap, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CBM_INIT, DIB_RGB_COLORS,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
        IWICImagingFactory, WICBitmapEncoderNoCache,
    };
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{
        CoCreateInstance, CLSCTX_INPROC_SERVER, STATFLAG_NONAME, STREAM_SEEK_SET,
    };
    use windows::Win32::System::Memory::GlobalSize;

    unsafe {
        if IsClipboardFormatAvailable(CF_DIB).is_err() {
            return None;
        }
        if OpenClipboard(None).is_err() {
            return None;
        }
        let mut extracted: Option<(u32, u32, Vec<u8>)> = None;
        if let Ok(h) = GetClipboardData(CF_DIB) {
            let hglob = windows::Win32::Foundation::HGLOBAL(h.0 as *mut _);
            let total_sz = GlobalSize(hglob);
            let min_hdr_sz = std::mem::size_of::<BITMAPINFOHEADER>();
            if total_sz >= min_hdr_sz && total_sz <= 64 * 1024 * 1024 {
                let ptr = GlobalLock(hglob) as *const u8;
                if !ptr.is_null() {
                    let hdr = std::ptr::read_unaligned(ptr as *const BITMAPINFOHEADER);
                    let w = hdr.biWidth;
                    let h_abs = hdr.biHeight.unsigned_abs();
                    let bi_size = hdr.biSize as usize;
                    let bpp_ok = matches!(hdr.biBitCount, 1 | 4 | 8 | 16 | 24 | 32);
                    let comp_ok = hdr.biCompression == BI_RGB.0 || hdr.biCompression == 3; // BI_RGB or BI_BITFIELDS
                    if bi_size >= min_hdr_sz
                        && bi_size <= total_sz
                        && bpp_ok
                        && comp_ok
                        && w > 0
                        && h_abs > 0
                        && w <= 4096
                        && h_abs <= 4096
                    {
                        // Only BITMAPINFOHEADER (40 bytes) places the 3 BI_BITFIELDS masks AFTER biSize;
                        // BITMAPV4HEADER (108) and BITMAPV5HEADER (124) already include them inside biSize!
                        let mask_bytes = if bi_size == min_hdr_sz && hdr.biCompression == 3 {
                            12usize
                        } else {
                            0usize
                        };
                        let palette_entries = if hdr.biClrUsed > 0 {
                            (hdr.biClrUsed as usize).min(256)
                        } else if hdr.biBitCount <= 8 {
                            1usize << hdr.biBitCount
                        } else {
                            0usize
                        };
                        let bits_off = bi_size
                            .saturating_add(mask_bytes)
                            .saturating_add(palette_entries.saturating_mul(4));
                        let stride_bytes = (((w as u64) * (hdr.biBitCount as u64) + 31) / 32) * 4;
                        let pixel_bytes_needed = stride_bytes.saturating_mul(h_abs as u64);
                        if (bits_off as u64).saturating_add(pixel_bytes_needed) <= total_sz as u64 {
                            let hdc_scr = GetDC(None);
                            if !hdc_scr.is_invalid() {
                                let hbm = CreateDIBitmap(
                                    hdc_scr,
                                    Some(ptr as *const BITMAPINFOHEADER),
                                    CBM_INIT as u32,
                                    Some(ptr.add(bits_off) as *const std::ffi::c_void),
                                    Some(ptr as *const BITMAPINFO),
                                    DIB_RGB_COLORS,
                                );
                                if !hbm.is_invalid() {
                                    let hdc_mem = CreateCompatibleDC(hdc_scr);
                                    if !hdc_mem.is_invalid() {
                                        let mut pixels = vec![0u8; (w as usize) * (h_abs as usize) * 4];
                                        let mut out_bi = BITMAPINFO {
                                            bmiHeader: BITMAPINFOHEADER {
                                                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                                biWidth: w,
                                                biHeight: -(h_abs as i32), // top-down
                                                biPlanes: 1,
                                                biBitCount: 32,
                                                biCompression: BI_RGB.0,
                                                ..Default::default()
                                            },
                                            ..Default::default()
                                        };
                                        let lines = GetDIBits(
                                            hdc_mem,
                                            hbm,
                                            0,
                                            h_abs,
                                            Some(pixels.as_mut_ptr() as *mut std::ffi::c_void),
                                            &mut out_bi,
                                            DIB_RGB_COLORS,
                                        );
                                        let _ = DeleteDC(hdc_mem);
                                        if lines > 0 {
                                            let any_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
                                            if !any_alpha {
                                                for p in pixels.chunks_exact_mut(4) {
                                                    p[3] = 255;
                                                }
                                            }
                                            extracted = Some((w as u32, h_abs, pixels));
                                        }
                                    }
                                    let _ = DeleteObject(hbm);
                                }
                                let _ = ReleaseDC(None, hdc_scr);
                            }
                        }
                    }
                    let _ = GlobalUnlock(hglob);
                }
            }
        }
        let _ = CloseClipboard();

        let (w, h, pixels) = extracted?;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = CreateStreamOnHGlobal(windows::Win32::Foundation::HGLOBAL::default(), true).ok()?;
        let encoder = wic
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .ok()?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
        let frame = frame?;
        frame.Initialize(None).ok()?;
        frame.SetSize(w, h).ok()?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).ok()?;
        frame.WritePixels(h, w * 4, &pixels).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        let mut stat = Default::default();
        stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
        let size = stat.cbSize as usize;
        if size == 0 || size > 12 * 1024 * 1024 {
            return None;
        }
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let mut out = vec![0u8; size];
        let mut read = 0u32;
        if stream
            .Read(out.as_mut_ptr() as *mut std::ffi::c_void, size as u32, Some(&mut read))
            .is_err()
            || read == 0
        {
            return None;
        }
        out.truncate(read as usize);
        Some((w, h, out))
    }
}

/// Restore a saved PNG image file onto the Windows clipboard (`CF_DIB`) for instant `Ctrl+V`.
pub fn write_clipboard_image_from_png(png_path: &std::path::Path) -> bool {
    use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    if !png_path.is_file() {
        return false;
    }
    let wide_path = to_wide(&png_path.to_string_lossy());
    unsafe {
        let Ok(wic): Result<IWICImagingFactory, _> =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let Ok(dec) = wic.CreateDecoderFromFilename(
            PCWSTR(wide_path.as_ptr()),
            None,
            windows::Win32::Foundation::GENERIC_READ,
            WICDecodeMetadataCacheOnLoad,
        ) else {
            return false;
        };
        let Ok(frame) = dec.GetFrame(0) else {
            return false;
        };
        let mut w = 0u32;
        let mut h = 0u32;
        if frame.GetSize(&mut w, &mut h).is_err() || w == 0 || h == 0 || w > 4096 || h > 4096 {
            return false;
        }
        let Ok(conv) = wic.CreateFormatConverter() else {
            return false;
        };
        if conv
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .is_err()
        {
            return false;
        }
        let stride = w * 4;
        let pixel_bytes = (stride as usize) * (h as usize);
        let mut top_down = vec![0u8; pixel_bytes];
        if conv.CopyPixels(std::ptr::null(), stride, &mut top_down).is_err() {
            return false;
        }

        // CF_DIB expects bottom-up rows when biHeight > 0
        let hdr_sz = std::mem::size_of::<BITMAPINFOHEADER>();
        let total_sz = hdr_sz + pixel_bytes;
        let hdr = BITMAPINFOHEADER {
            biSize: hdr_sz as u32,
            biWidth: w as i32,
            biHeight: h as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: pixel_bytes as u32,
            ..Default::default()
        };

        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_sz) {
            let dst = GlobalLock(hmem) as *mut u8;
            if !dst.is_null() {
                std::ptr::write_unaligned(dst as *mut BITMAPINFOHEADER, hdr);
                let row_len = stride as usize;
                for y in 0..(h as usize) {
                    let src_row = &top_down[(h as usize - 1 - y) * row_len..][..row_len];
                    std::ptr::copy_nonoverlapping(src_row.as_ptr(), dst.add(hdr_sz + y * row_len), row_len);
                }
                let _ = GlobalUnlock(hmem);
                if SetClipboardData(CF_DIB, HANDLE(hmem.0 as *mut _)).is_ok() {
                    true
                } else {
                    let _ = windows::Win32::Foundation::GlobalFree(hmem);
                    false
                }
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(hmem);
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}
