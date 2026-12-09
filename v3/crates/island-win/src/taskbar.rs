use crate::system::{now_unix_ms, to_wide};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible, ShowWindow, SystemParametersInfoW,
    SPIF_SENDCHANGE, SPI_SETWORKAREA, SW_HIDE, SW_SHOW,
};

static TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);
static SAVED_WORK_AREA: Mutex<Option<RECT>> = Mutex::new(None);
static LAST_WORKAREA_CHECK_MS: AtomicI64 = AtomicI64::new(0);

fn query_primary_monitor_rects() -> Option<(RECT, RECT)> {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            Some((mi.rcMonitor, mi.rcWork))
        } else {
            None
        }
    }
}

fn rect_eq(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

fn compute_restored_work_area(
    rc_mon: RECT,
    saved: Option<RECT>,
    tray_rc: Option<RECT>,
) -> Option<RECT> {
    if let Some(s) = saved {
        if s.left >= rc_mon.left
            && s.top >= rc_mon.top
            && s.right <= rc_mon.right
            && s.bottom <= rc_mon.bottom
            && (s.right - s.left) > 200
            && (s.bottom - s.top) > 200
            && !rect_eq(s, rc_mon)
        {
            return Some(s);
        }
    }
    let tb = tray_rc?;
    let tb_w = tb.right - tb.left;
    let tb_h = tb.bottom - tb.top;
    // Bottom-docked taskbar (standard Windows 11)
    if tb_h >= 24 && tb_h <= 140 && tb.top > rc_mon.top && tb.bottom >= rc_mon.bottom - 2 {
        return Some(RECT {
            left: rc_mon.left,
            top: rc_mon.top,
            right: rc_mon.right,
            bottom: tb.top.clamp(rc_mon.top + 200, rc_mon.bottom),
        });
    }
    // Top-docked taskbar
    if tb_h >= 24 && tb_h <= 140 && tb.top <= rc_mon.top + 2 && tb.bottom < rc_mon.bottom {
        return Some(RECT {
            left: rc_mon.left,
            top: tb.bottom.clamp(rc_mon.top, rc_mon.bottom - 200),
            right: rc_mon.right,
            bottom: rc_mon.bottom,
        });
    }
    // Left-docked taskbar
    if tb_w >= 24 && tb_w <= 200 && tb.left <= rc_mon.left + 2 && tb.right < rc_mon.right {
        return Some(RECT {
            left: tb.right.clamp(rc_mon.left, rc_mon.right - 200),
            top: rc_mon.top,
            right: rc_mon.right,
            bottom: rc_mon.bottom,
        });
    }
    // Right-docked taskbar
    if tb_w >= 24 && tb_w <= 200 && tb.left > rc_mon.left && tb.right >= rc_mon.right - 2 {
        return Some(RECT {
            left: rc_mon.left,
            top: rc_mon.top,
            right: tb.left.clamp(rc_mon.left + 200, rc_mon.right),
            bottom: rc_mon.bottom,
        });
    }
    None
}

/// Crash-safe Windows Taskbar manager.
/// Always restores `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, and the Windows work area
/// on exit, panic, or `WM_ENDSESSION`.
pub struct TaskbarManager;

impl TaskbarManager {
    pub fn new() -> Self {
        Self
    }

    pub fn is_hidden(&self) -> bool {
        TASKBAR_HIDDEN.load(Ordering::SeqCst)
    }

    pub fn set_hidden(&self, hide: bool) {
        if hide == TASKBAR_HIDDEN.load(Ordering::SeqCst) {
            if hide {
                Self::reclaim_primary_work_area();
            } else {
                Self::restore_global();
            }
            return;
        }
        if hide {
            unsafe {
                // Capture original Windows work area BEFORE hiding Shell_TrayWnd
                if let Some((rc_mon, rc_work)) = query_primary_monitor_rects() {
                    if !rect_eq(rc_work, rc_mon) {
                        if let Ok(mut slot) = SAVED_WORK_AREA.lock() {
                            if slot.is_none() {
                                *slot = Some(rc_work);
                            }
                        }
                    }
                }
                let cls = to_wide("Shell_TrayWnd");
                if let Ok(hwnd) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                    if !hwnd.0.is_null() {
                        let mut abd = APPBARDATA {
                            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                            hWnd: hwnd,
                            lParam: LPARAM(ABS_AUTOHIDE as isize),
                            ..Default::default()
                        };
                        SHAppBarMessage(ABM_SETSTATE, &mut abd);
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        Self::set_secondary_trays_visible(false);
                        TASKBAR_HIDDEN.store(true, Ordering::SeqCst);
                        Self::reclaim_primary_work_area();
                    }
                }
            }
        } else {
            Self::restore_global();
        }
    }

    pub fn enforce_hidden_if_needed(&self) {
        if !TASKBAR_HIDDEN.load(Ordering::SeqCst) {
            return;
        }
        let mut rehid = false;
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() && IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    rehid = true;
                }
            }
            Self::set_secondary_trays_visible(false);
        }
        let now = now_unix_ms();
        let last = LAST_WORKAREA_CHECK_MS.load(Ordering::Relaxed);
        if rehid || (now - last).abs() >= 1_000 {
            LAST_WORKAREA_CHECK_MS.store(now, Ordering::Relaxed);
            Self::reclaim_primary_work_area();
        }
    }

    /// Expand primary monitor work area to full monitor bounds so maximized windows
    /// never leave a ~48-60px empty wallpaper strip where the hidden Windows taskbar used to be.
    fn reclaim_primary_work_area() {
        let Some((mut rc_mon, rc_work)) = query_primary_monitor_rects() else {
            return;
        };
        if rect_eq(rc_work, rc_mon) {
            return;
        }
        if let Ok(mut slot) = SAVED_WORK_AREA.lock() {
            if slot.is_none() {
                *slot = Some(rc_work);
            }
        }
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                Some(&mut rc_mon as *mut RECT as *mut c_void),
                SPIF_SENDCHANGE,
            );
        }
    }

    fn restore_primary_work_area(tray_hwnd: HWND) {
        let Some((rc_mon, rc_work)) = query_primary_monitor_rects() else {
            return;
        };
        let saved = SAVED_WORK_AREA.lock().ok().and_then(|mut g| g.take());
        let tray_rc = unsafe {
            let mut r = RECT::default();
            if !tray_hwnd.0.is_null() && GetWindowRect(tray_hwnd, &mut r).is_ok() {
                Some(r)
            } else {
                None
            }
        };
        if let Some(mut target) = compute_restored_work_area(rc_mon, saved, tray_rc) {
            if !rect_eq(rc_work, target) {
                unsafe {
                    let _ = SystemParametersInfoW(
                        SPI_SETWORKAREA,
                        0,
                        Some(&mut target as *mut RECT as *mut c_void),
                        SPIF_SENDCHANGE,
                    );
                }
            }
        }
    }

    pub fn restore_global() {
        TASKBAR_HIDDEN.store(false, Ordering::SeqCst);
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() {
                    let mut abd = APPBARDATA {
                        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                        hWnd: hwnd,
                        lParam: LPARAM(0),
                        ..Default::default()
                    };
                    SHAppBarMessage(ABM_SETSTATE, &mut abd);
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    Self::set_secondary_trays_visible(true);
                    Self::restore_primary_work_area(hwnd);
                }
            }
        }
    }

    /// Install a process panic hook that guarantees the Windows taskbar is restored on any panic
    /// and writes a structured diagnostic entry to `%LOCALAPPDATA%\IslandNative\v3-crash.log`.
    pub fn install_panic_restore_hook() {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            Self::restore_global();
            let thread_name = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".into());
            let entry = format!(
                "[ts_ms={}] pid={} thread={} loc={} panic={}\r\n",
                now_unix_ms(),
                std::process::id(),
                thread_name,
                loc,
                info
            );
            crate::log_err(&format!("PANIC ({} @ {}): {}", thread_name, loc, info));
            let crash_path = crate::data_dir().join("v3-crash.log");
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&crash_path)
            {
                use std::io::Write;
                let _ = f.write_all(entry.as_bytes());
            }
            prev(info);
        }));
    }

    unsafe fn set_secondary_trays_visible(visible: bool) {
        let cls = to_wide("Shell_SecondaryTrayWnd");
        let mut current = HWND::default();
        loop {
            match FindWindowExW(None, current, PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                Ok(h) if !h.0.is_null() => {
                    let _ = ShowWindow(h, if visible { SW_SHOW } else { SW_HIDE });
                    current = h;
                }
                _ => break,
            }
        }
    }
}

impl Default for TaskbarManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TaskbarManager {
    fn drop(&mut self) {
        if TASKBAR_HIDDEN.load(Ordering::SeqCst) {
            Self::restore_global();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_work_area_uses_saved_or_bottom_taskbar_fallback() {
        let mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let saved = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1020,
        };
        assert_eq!(
            compute_restored_work_area(mon, Some(saved), None).map(|r| r.bottom),
            Some(1020)
        );
        // Fallback from Shell_TrayWnd rect when saved work area wasn't cached
        let tray = RECT {
            left: 0,
            top: 1020,
            right: 1920,
            bottom: 1080,
        };
        assert_eq!(
            compute_restored_work_area(mon, None, Some(tray)).map(|r| r.bottom),
            Some(1020)
        );
        // Reject stale saved rect that exceeds a smaller monitor resolution
        let stale = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1380,
        };
        assert_eq!(
            compute_restored_work_area(mon, Some(stale), Some(tray)).map(|r| r.bottom),
            Some(1020)
        );
    }
}
