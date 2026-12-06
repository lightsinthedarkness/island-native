use crate::system::to_wide;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOW,
};

static TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);

/// Crash-safe Windows Taskbar manager.
/// Always restores `Shell_TrayWnd` and `Shell_SecondaryTrayWnd` on exit, panic, or `WM_ENDSESSION`.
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
            if !hide {
                Self::restore_global();
            }
            return;
        }
        if hide {
            unsafe {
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
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() && IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            Self::set_secondary_trays_visible(false);
        }
    }

    pub fn restore_global() {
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
                }
            }
        }
        TASKBAR_HIDDEN.store(false, Ordering::SeqCst);
    }

    /// Install a process panic hook that guarantees the Windows taskbar is restored on any panic.
    pub fn install_panic_restore_hook() {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            Self::restore_global();
            crate::log_err(&format!("PANIC: {}", info));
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
