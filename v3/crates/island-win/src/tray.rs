use crate::system::{to_wide, track_popup_menu_safely};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, IDI_APPLICATION,
    MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD,
};

pub const WM_TRAY_ICON: u32 = 0x8000 + 42; // WM_APP + 42

pub const CMD_TEST_CHAT: u32 = 1001;
pub const CMD_TEST_GENERAL: u32 = 1002;
pub const CMD_TOGGLE_NOTCH: u32 = 1003;
pub const CMD_TOGGLE_TASKBAR: u32 = 1004;
pub const CMD_OPEN_SETTINGS: u32 = 1005;
pub const CMD_LOCK_SCREEN: u32 = 1006;
pub const CMD_TEST_BURST: u32 = 1007;
pub const CMD_PREVIEW_LOGIN_INTRO: u32 = 1008;
pub const CMD_QUIT: u32 = 1099;

pub struct AppTrayIcon {
    hwnd: HWND,
    uid: u32,
    added: bool,
}

impl AppTrayIcon {
    pub fn create(hwnd: HWND) -> Self {
        let uid = 0x494E_5633; // "INV3"
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: uid,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            ..Default::default()
        };
        unsafe {
            if let Ok(icon) = LoadIconW(None, IDI_APPLICATION) {
                nid.hIcon = icon;
            }
            let tip = to_wide("IslandNative v3 (Rust · Dynamic Island)");
            let n = tip.len().min(nid.szTip.len());
            nid.szTip[..n].copy_from_slice(&tip[..n]);
            let added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
            Self { hwnd, uid, added }
        }
    }

    /// Displays the native Win32 tray context menu and returns the chosen command ID (if any).
    pub fn show_context_menu(&self) -> Option<u32> {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return None;
            };
            let items: &[(u32, Option<&str>)] = &[
                (CMD_TEST_CHAT, Some("Test Push Notif (Chat)")),
                (CMD_TEST_BURST, Some("Tes Burst 3 Chat (Antrean)")),
                (CMD_TEST_GENERAL, Some("Test Push Notif (Umum)")),
                (0, None),
                (CMD_TOGGLE_NOTCH, Some("Tampilkan / Sembunyikan Notch")),
                (CMD_TOGGLE_TASKBAR, Some("Toggle Taskbar Windows (Ctrl+Alt+T)")),
                (CMD_LOCK_SCREEN, Some("Mode Kunci Animasi (Ctrl+Alt+L)")),
                (CMD_PREVIEW_LOGIN_INTRO, Some("Preview Intro Login (Retro CRT)")),
                (CMD_OPEN_SETTINGS, Some("Pengaturan IslandNative v3…")),
                (0, None),
                (CMD_QUIT, Some("Keluar")),
            ];
            for &(id, label) in items {
                match label {
                    Some(text) => {
                        let w = to_wide(text);
                        let _ = AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(w.as_ptr()));
                    }
                    None => {
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    }
                }
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let cmd = track_popup_menu_safely(
                self.hwnd,
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
            );
            let _ = DestroyMenu(menu);
            if cmd > 0 {
                Some(cmd as u32)
            } else {
                None
            }
        }
    }
}

impl Drop for AppTrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: self.uid,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
    }
}
