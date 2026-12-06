use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, POINT, RECT};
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
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongW, GetWindowRect, MessageBoxW,
    PostMessageW, SetForegroundWindow, SetWindowLongW, TrackPopupMenu, GWL_EXSTYLE, GWL_STYLE,
    HMENU, MB_ICONWARNING, MB_OK, TRACK_POPUP_MENU_FLAGS, WM_NULL, WS_CAPTION, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MAXIMIZE, WS_THICKFRAME,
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

pub fn set_window_no_activate(hwnd: HWND, no_activate: bool) {
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as i32;
        let next = if no_activate {
            ex | WS_EX_NOACTIVATE.0 as i32
        } else {
            ex & !(WS_EX_NOACTIVATE.0 as i32)
        };
        SetWindowLongW(hwnd, GWL_EXSTYLE, next);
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
        // Never treat Desktop wallpaper, Windows shell, or our own windows as fullscreen!
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ) || cls.starts_with("IslandNativeV3")
        {
            return false;
        }
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if (style & WS_MAXIMIZE.0) != 0 {
            return false;
        }
        // Normal windowed apps with titlebar + resize border covering work area (when taskbar hidden) aren't exclusive fullscreen
        if (style & WS_CAPTION.0) == WS_CAPTION.0 && (style & WS_THICKFRAME.0) != 0 {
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
                SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0 as *mut _)).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}
