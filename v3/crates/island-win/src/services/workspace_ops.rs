use crate::services::launcher::{enumerate_visible_windows, focus_hwnd};
use crate::system::{now_unix_ms, to_wide};
use island_core::{
    compute_snap_zone_rect, parse_virtual_desktop_registry, AgentRunState, AgentSessionItem,
    ScreenRectI, SnapZoneKind, VirtualDesktopSnapshot,
};
use std::ffi::c_void;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY,
    REG_VALUE_TYPE,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_LCONTROL, VK_LEFT, VK_LWIN, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindow, IsWindowVisible,
    IsZoomed, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_RESTORE, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

const VD_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

/// Read current Windows 11 Virtual Desktop index & total count from HKCU registry (zero COM, update-safe).
pub fn poll_virtual_desktops() -> VirtualDesktopSnapshot {
    unsafe {
        let path_w = to_wide(VD_REG_PATH);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return VirtualDesktopSnapshot::default();
        }
        let ids = read_reg_binary(hkey, "VirtualDesktopIDs").unwrap_or_default();
        let mut cur = read_reg_binary(hkey, "CurrentVirtualDesktop").unwrap_or_default();
        let _ = RegCloseKey(hkey);

        if cur.len() != 16 {
            let mut sid = 0u32;
            if ProcessIdToSessionId(GetCurrentProcessId(), &mut sid).is_ok() {
                let sess_path = format!(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{}\VirtualDesktops",
                    sid
                );
                let sp_w = to_wide(&sess_path);
                let mut skey = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(sp_w.as_ptr()),
                    0,
                    KEY_READ,
                    &mut skey,
                )
                .is_ok()
                {
                    if let Some(v) = read_reg_binary(skey, "CurrentVirtualDesktop") {
                        cur = v;
                    }
                    let _ = RegCloseKey(skey);
                }
            }
        }
        parse_virtual_desktop_registry(&ids, &cur)
    }
}

unsafe fn read_reg_binary(hkey: HKEY, value_name: &str) -> Option<Vec<u8>> {
    let val_w = to_wide(value_name);
    let mut ty = REG_VALUE_TYPE::default();
    let mut len = 0u32;
    if RegQueryValueExW(
        hkey,
        PCWSTR(val_w.as_ptr()),
        None,
        Some(&mut ty),
        None,
        Some(&mut len),
    )
    .is_err()
        || ty != REG_BINARY
        || len == 0
        || len > 8192
    {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    if RegQueryValueExW(
        hkey,
        PCWSTR(val_w.as_ptr()),
        None,
        Some(&mut ty),
        Some(buf.as_mut_ptr()),
        Some(&mut len),
    )
    .is_ok()
        && ty == REG_BINARY
    {
        buf.truncate(len as usize);
        Some(buf)
    } else {
        None
    }
}

fn send_ctrl_win_key(vk: VIRTUAL_KEY) {
    let mk = |k: VIRTUAL_KEY, up: bool| {
        let mut flags = if up { KEYEVENTF_KEYUP } else { Default::default() };
        if k == VK_LEFT || k == VK_RIGHT || k == VK_LWIN {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let scan = unsafe { MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_VSC) as u16 };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: k,
                    wScan: scan,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        }
    };
    let seq = [
        mk(VK_LCONTROL, false),
        mk(VK_LWIN, false),
        mk(vk, false),
        mk(vk, true),
        mk(VK_LWIN, true),
        mk(VK_LCONTROL, true),
    ];
    unsafe {
        let _ = SendInput(&seq, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Switch Windows Virtual Desktop step-by-step via native `Ctrl+Win+Left/Right` (works across all Win11 builds).
pub fn switch_virtual_desktop_delta(delta: i32) {
    let steps = delta.unsigned_abs().min(8);
    let key = if delta < 0 { VK_LEFT } else { VK_RIGHT };
    for i in 0..steps {
        send_ctrl_win_key(key);
        if i + 1 < steps {
            std::thread::sleep(std::time::Duration::from_millis(55));
        }
    }
}

/// Create a new Windows Virtual Desktop via native `Ctrl+Win+D`.
pub fn create_virtual_desktop() {
    send_ctrl_win_key(VIRTUAL_KEY(b'D' as u16));
}

/// Return true if `hwnd` is a resizable normal user window eligible for opt-in Shift+Drag snapping.
pub fn is_snappable_user_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if !IsWindow(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool()
        {
            return false;
        }
        // Skip owned dialogs and tool windows / non-resizable windows
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
            if !owner.0.is_null() {
                return false;
            }
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_THICKFRAME.0) == 0 || (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        let mut cls_buf = [0u16; 128];
        let clen = GetClassNameW(hwnd, &mut cls_buf);
        let cls = String::from_utf16_lossy(&cls_buf[..clen.max(0) as usize]);
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "NotifyIconOverflowWindow"
        ) || cls.starts_with("IslandNativeV3")
        {
            return false;
        }
    }
    true
}

/// Get the work-area rectangle (physical pixels) for the monitor containing cursor point `(x, y)`.
pub fn get_monitor_work_rect_for_point(x: i32, y: i32) -> Option<ScreenRectI> {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            Some(ScreenRectI {
                left: mi.rcWork.left,
                top: mi.rcWork.top,
                right: mi.rcWork.right,
                bottom: mi.rcWork.bottom,
            })
        } else {
            None
        }
    }
}

/// Get the work-area rectangle (physical pixels) for the monitor containing `hwnd`.
pub fn get_monitor_work_rect_for_hwnd(hwnd: HWND) -> Option<ScreenRectI> {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            Some(ScreenRectI {
                left: mi.rcWork.left,
                top: mi.rcWork.top,
                right: mi.rcWork.right,
                bottom: mi.rcWork.bottom,
            })
        } else {
            None
        }
    }
}

/// Snap a single dragged window into the chosen opt-in Glass Snap Zone on `work` (with DWM border compensation).
pub fn apply_snap_zone_to_hwnd(hwnd: HWND, work: ScreenRectI, zone: SnapZoneKind) -> bool {
    if !is_snappable_user_window(hwnd) {
        return false;
    }
    unsafe {
        if zone == SnapZoneKind::Maximize {
            // If targeting another monitor, move onto target monitor before maximizing
            if get_monitor_work_rect_for_hwnd(hwnd) != Some(work) {
                if IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    work.left + 40,
                    work.top + 40,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            return true;
        }
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let target = compute_snap_zone_rect(work, zone, 8);
        // Compensate Windows 11 DWM invisible resize borders (~7px left/right/bottom)
        let mut wr = RECT::default();
        let mut ext = RECT::default();
        let (dl, dt, dr, db) = if GetWindowRect(hwnd, &mut wr).is_ok()
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut ext as *mut RECT as *mut c_void,
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok()
        {
            (
                (ext.left - wr.left).clamp(0, 16),
                (ext.top - wr.top).clamp(0, 16),
                (wr.right - ext.right).clamp(0, 16),
                (wr.bottom - ext.bottom).clamp(0, 16),
            )
        } else {
            (0, 0, 0, 0)
        };

        let x = target.left - dl;
        let y = target.top - dt;
        let w = (target.width() + dl + dr).max(160);
        let h = (target.height() + dt + db).max(120);
        SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
    }
}

/// Detect running local AI coding agent windows (`Antigravity`, `DeepSeek`, `Claude`, `Codex`, `ZCode`, `Cursor`)
/// so the Multi-Session AI Agent Hub can jump straight to any active agent window in 1 click.
pub fn detect_running_ai_agent_windows() -> Vec<AgentSessionItem> {
    let ts = now_unix_ms();
    let mut out = Vec::new();
    for (hwnd, title, exe) in enumerate_visible_windows() {
        let stem = Path::new(&exe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_browser_or_shell = matches!(
            stem.as_str(),
            "chrome" | "msedge" | "firefox" | "brave" | "opera" | "vivaldi" | "arc" | "explorer"
        );
        let title_l = title.to_ascii_lowercase();
        let label = if stem.contains("antigravity") {
            Some("Antigravity")
        } else if stem.contains("deepseek")
            || (!is_browser_or_shell && title_l.contains("deepseek harness"))
        {
            Some("DeepSeek Harness")
        } else if stem.contains("zcode") {
            Some("ZCode")
        } else if stem.contains("cursor") {
            Some("Cursor")
        } else if stem.contains("windsurf") {
            Some("Windsurf")
        } else if stem == "claude" || (!is_browser_or_shell && title_l.contains("claude code")) {
            Some("Claude Code")
        } else if stem == "codex" || (!is_browser_or_shell && title_l.contains("codex")) {
            Some("Codex")
        } else {
            None
        };
        if let Some(agent_name) = label {
            out.push(AgentSessionItem {
                id: format!("win:{}", hwnd),
                name: agent_name.to_string(),
                summary: title.chars().take(42).collect(),
                state: AgentRunState::Idle,
                hwnd,
                updated_ms: ts,
            });
        }
    }
    out
}

/// Focus an agent session's window directly by HWND (validated live), or search visible windows by agent name fallback.
pub fn focus_agent_session_window(hwnd: isize, agent_name: &str) -> bool {
    if hwnd != 0 {
        let h = HWND(hwnd as *mut c_void);
        if unsafe { IsWindow(h).as_bool() } {
            focus_hwnd(h);
            return true;
        }
    }
    let needle = agent_name.to_ascii_lowercase();
    for (h, title, exe) in enumerate_visible_windows() {
        if title.to_ascii_lowercase().contains(&needle)
            || exe.to_ascii_lowercase().contains(&needle)
        {
            focus_hwnd(HWND(h as *mut c_void));
            return true;
        }
    }
    false
}
