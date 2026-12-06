use crate::notch_draw::TrayIconView;
use crate::services::launcher::{
    enumerate_visible_windows, extract_exe_icon_png, focus_hwnd, launch_app, launch_with_args,
    open_shell_uri, query_process_exe_path,
};
use crate::system::{to_wide, track_popup_menu_safely, write_clipboard_text};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, MF_SEPARATOR,
    MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_CLOSE,
};

const IGNORED_EXES: &[&str] = &[
    "explorer.exe",
    "islandnative.exe",
    "islandnativev3.exe",
    "islandnativetg.exe",
    "officeclicktorun.exe",
];

/// Scan real active background tray icons from HKCU `Control Panel\NotifyIconSettings`
/// cross-referenced against currently running processes (100% parity with v2 `TrayPanelService`).
pub fn scan_real_tray_icons() -> Vec<TrayIconView> {
    let mut by_exe: HashMap<String, (isize, u32)> = HashMap::new();
    let mut by_name: HashMap<String, (isize, String, u32)> = HashMap::new();

    // Map visible windows first so we grab real HWNDs
    for (hwnd, _title, exe) in enumerate_visible_windows() {
        let exe_l = exe.to_ascii_lowercase();
        let stem = Path::new(&exe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        by_exe.insert(exe_l, (hwnd, 0));
        by_name.insert(stem, (hwnd, exe, 0));
    }

    // Enumerate all running processes (including background tray-only processes with no visible window)
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let end = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    let fname = String::from_utf16_lossy(&pe.szExeFile[..end]);
                    let stem = Path::new(&fname)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&fname)
                        .to_ascii_lowercase();
                    let full = query_process_exe_path(pe.th32ProcessID);
                    if !full.is_empty() {
                        by_exe
                            .entry(full.to_ascii_lowercase())
                            .or_insert((0, pe.th32ProcessID));
                    }
                    by_name
                        .entry(stem)
                        .or_insert((0, full, pe.th32ProcessID));
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    unsafe {
        let root_w = to_wide(r"Control Panel\NotifyIconSettings");
        let mut hroot = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(root_w.as_ptr()),
            0,
            KEY_READ,
            &mut hroot,
        )
        .is_err()
        {
            return out;
        }

        let mut idx = 0u32;
        let mut sub_buf = [0u16; 260];
        loop {
            let mut sub_len = sub_buf.len() as u32;
            if RegEnumKeyExW(
                hroot,
                idx,
                PWSTR(sub_buf.as_mut_ptr()),
                &mut sub_len,
                None,
                PWSTR::null(),
                None,
                None,
            )
            .is_err()
            {
                break;
            }
            idx += 1;
            let sub = String::from_utf16_lossy(&sub_buf[..sub_len as usize]);
            let sub_w = to_wide(&sub);
            let mut hsub = HKEY::default();
            if RegOpenKeyExW(hroot, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hsub).is_err() {
                continue;
            }
            let raw_exe = read_reg_string(hsub, "ExecutablePath").unwrap_or_default();
            let tooltip = read_reg_string(hsub, "InitialTooltip")
                .unwrap_or_default()
                .replace(['\r', '\n'], " ")
                .trim()
                .to_string();
            let _ = RegCloseKey(hsub);

            if raw_exe.trim().is_empty() {
                continue;
            }
            let exe_path = expand_known_folder_path(&raw_exe);
            let fname = Path::new(&exe_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if fname.is_empty() || IGNORED_EXES.iter().any(|&ig| ig.eq_ignore_ascii_case(fname)) {
                continue;
            }
            let stem = Path::new(fname)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let stem_l = stem.to_ascii_lowercase();
            let exe_l = exe_path.to_ascii_lowercase();

            let hwnd = if let Some(&(h, _)) = by_exe.get(&exe_l) {
                h
            } else if let Some((h, known_exe, _)) = by_name.get(&stem_l) {
                if known_exe.is_empty() || known_exe.eq_ignore_ascii_case(&exe_path) {
                    *h
                } else {
                    continue;
                }
            } else {
                continue;
            };

            let dedupe_key = format!("{}|{}", exe_l, tooltip.to_ascii_lowercase());
            if !seen.insert(dedupe_key) {
                continue;
            }

            let label = friendly_tray_label(stem, &tooltip);
            let icon_png = extract_exe_icon_png(&exe_path);
            out.push(TrayIconView {
                name: label,
                tooltip,
                exe_path,
                hwnd,
                icon_png,
            });
            if out.len() >= 12 {
                break;
            }
        }
        let _ = RegCloseKey(hroot);
    }

    out
}

pub fn activate_tray_entry(entry: &TrayIconView) {
    if entry.hwnd != 0 {
        focus_hwnd(HWND(entry.hwnd as *mut c_void));
    } else if !entry.exe_path.is_empty() {
        launch_app(&entry.exe_path);
    }
}

pub fn quit_tray_entry(entry: &TrayIconView) {
    if entry.hwnd != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(entry.hwnd as *mut c_void),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        return;
    }
    let stem = Path::new(&entry.exe_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if stem.is_empty() {
        return;
    }
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let end = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    let fname = String::from_utf16_lossy(&pe.szExeFile[..end]);
                    let pstem = Path::new(&fname)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("");
                    if pstem.eq_ignore_ascii_case(stem) {
                        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pe.th32ProcessID) {
                            let _ = TerminateProcess(h, 0);
                            let _ = CloseHandle(h);
                        }
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
}

/// Show native Win32 context menu for a Tray tile with full v2 per-app actions!
/// Returns `true` if the tray icon list should be refreshed afterward.
pub fn show_tray_tile_context_menu(owner: HWND, entry: &TrayIconView) -> bool {
    let stem = Path::new(&entry.exe_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    #[derive(Clone)]
    enum Act {
        Activate,
        TailscaleUp,
        TailscaleDown,
        TailscaleCopyIp,
        OpenUri(String),
        Launch(String),
        LaunchArgs(String, String),
        RevealFile,
        Restart,
        Quit,
    }

    let mut actions: Vec<(Option<String>, Option<Act>)> = Vec::new();
    actions.push((Some(format!("Buka / Fokus {}", entry.name)), Some(Act::Activate)));
    actions.push((None, None));

    if stem.starts_with("tailscale") {
        actions.push((Some("Sambungkan Tailscale (Up)".into()), Some(Act::TailscaleUp)));
        actions.push((Some("Putuskan Tailscale (Down)".into()), Some(Act::TailscaleDown)));
        actions.push((
            Some("Salin IP Tailscale ke Clipboard".into()),
            Some(Act::TailscaleCopyIp),
        ));
        actions.push((
            Some("Buka Tailscale Admin Console".into()),
            Some(Act::OpenUri("https://login.tailscale.com/admin/machines".into())),
        ));
        actions.push((None, None));
    } else if stem == "eguiproxy" || stem == "egui" {
        let egui = Path::new(&entry.exe_path)
            .parent()
            .map(|p| p.join("egui.exe"))
            .filter(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| entry.exe_path.clone());
        actions.push((Some("Buka Dasbor ESET Security".into()), Some(Act::Launch(egui))));
        actions.push((None, None));
    } else if stem == "pangpa" {
        actions.push((
            Some("Pengaturan VPN Windows".into()),
            Some(Act::OpenUri("ms-settings:network-vpn".into())),
        ));
        actions.push((None, None));
    } else if stem == "securityhealthsystray" {
        actions.push((
            Some("Buka Windows Security".into()),
            Some(Act::OpenUri("windowsdefender:".into())),
        ));
        actions.push((
            Some("Perlindungan Virus & Ancaman".into()),
            Some(Act::OpenUri("windowsdefender://threat".into())),
        ));
        actions.push((None, None));
    } else if stem == "radeonsoftware" {
        actions.push((
            Some("Pengaturan Tampilan Windows".into()),
            Some(Act::OpenUri("ms-settings:display".into())),
        ));
        actions.push((None, None));
    } else if matches!(stem.as_str(), "brave" | "chrome" | "msedge") {
        let priv_flag = if stem == "msedge" {
            "--inprivate"
        } else {
            "--incognito"
        };
        actions.push((
            Some("Jendela Baru".into()),
            Some(Act::LaunchArgs(entry.exe_path.clone(), "--new-window".into())),
        ));
        actions.push((
            Some("Jendela Privat / Incognito".into()),
            Some(Act::LaunchArgs(entry.exe_path.clone(), priv_flag.into())),
        ));
        actions.push((None, None));
    }

    if !entry.exe_path.is_empty() && Path::new(&entry.exe_path).is_file() {
        actions.push((Some("Buka Lokasi Berkas".into()), Some(Act::RevealFile)));
        actions.push((Some(format!("Mulai Ulang {}", entry.name)), Some(Act::Restart)));
        actions.push((None, None));
    }
    actions.push((Some(format!("Tutup / Keluar {}", entry.name)), Some(Act::Quit)));

    let picked = unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return false;
        };
        for (i, (label, _)) in actions.iter().enumerate() {
            if let Some(txt) = label {
                let w = to_wide(txt);
                let _ = AppendMenuW(hmenu, MF_STRING, i + 1, PCWSTR(w.as_ptr()));
            } else {
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            }
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let cmd = track_popup_menu_safely(
            owner,
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
        );
        let _ = DestroyMenu(hmenu);
        cmd
    };

    if picked == 0 || picked > actions.len() {
        return false;
    }
    let Some(act) = actions[picked - 1].1.clone() else {
        return false;
    };

    match act {
        Act::Activate => {
            activate_tray_entry(entry);
            false
        }
        Act::TailscaleUp => {
            let _ = std::thread::spawn(|| {
                let _ = Command::new("tailscale").arg("up").status();
            });
            false
        }
        Act::TailscaleDown => {
            let _ = std::thread::spawn(|| {
                let _ = Command::new("tailscale").arg("down").status();
            });
            false
        }
        Act::TailscaleCopyIp => {
            let _ = std::thread::spawn(|| {
                if let Ok(out) = Command::new("tailscale").args(["ip", "-4"]).output() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        let _ = write_clipboard_text(&s);
                    }
                }
            });
            false
        }
        Act::OpenUri(u) => {
            open_shell_uri(&u);
            false
        }
        Act::Launch(p) => {
            launch_app(&p);
            false
        }
        Act::LaunchArgs(p, a) => {
            launch_with_args(&p, &a);
            false
        }
        Act::RevealFile => {
            let _ = Command::new("explorer.exe")
                .arg(format!("/select,\"{}\"", entry.exe_path))
                .spawn();
            false
        }
        Act::Restart => {
            quit_tray_entry(entry);
            let exe = entry.exe_path.clone();
            let _ = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(700));
                launch_app(&exe);
            });
            true
        }
        Act::Quit => {
            quit_tray_entry(entry);
            true
        }
    }
}

fn expand_known_folder_path(raw: &str) -> String {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix('{') {
        if let Some(end) = rest.find('}') {
            let guid = format!("{{{}}}", &rest[..end]).to_ascii_uppercase();
            let sub = rest[end + 1..].trim_start_matches('\\');
            let base = match guid.as_str() {
                "{6D809377-6AF0-444B-8957-A3773F02200E}" => std::env::var("ProgramFiles").ok(),
                "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}" => {
                    std::env::var("ProgramFiles(x86)").ok()
                }
                "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}" => {
                    Some(r"C:\Windows\System32".to_string())
                }
                "{F38BF404-1D43-42F2-9305-67DE0B28FC23}" => std::env::var("SystemRoot").ok(),
                "{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}" => {
                    Some(r"C:\Windows\SysWOW64".to_string())
                }
                _ => None,
            };
            if let Some(b) = base {
                return format!(r"{}\{}", b.trim_end_matches('\\'), sub);
            }
        }
    }
    t.to_string()
}

fn friendly_tray_label(stem: &str, tooltip: &str) -> String {
    match stem.to_ascii_lowercase().as_str() {
        "telegram" => "Telegram".into(),
        "eguiproxy" | "egui" => "ESET".into(),
        "pangpa" => "GlobalPrt".into(),
        "radeonsoftware" => "AMD".into(),
        "securityhealthsystray" => "Security".into(),
        "brave" => "Brave".into(),
        "chatgpt" => "ChatGPT".into(),
        s if s.starts_with("tailscale") => "Tailscale".into(),
        "powershell" if !tooltip.is_empty() => {
            tooltip.split('-').next().unwrap_or(tooltip).trim().into()
        }
        _ => stem.to_string(),
    }
}

unsafe fn read_reg_string(hkey: HKEY, name: &str) -> Option<String> {
    let wname = to_wide(name);
    let mut ty = REG_VALUE_TYPE::default();
    let mut bytes = 0u32;
    if RegQueryValueExW(
        hkey,
        PCWSTR(wname.as_ptr()),
        None,
        Some(&mut ty),
        None,
        Some(&mut bytes),
    )
    .is_err()
        || ty != REG_SZ
        || bytes < 2
    {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize / 2) + 1];
    if RegQueryValueExW(
        hkey,
        PCWSTR(wname.as_ptr()),
        None,
        Some(&mut ty),
        Some(buf.as_mut_ptr() as *mut u8),
        Some(&mut bytes),
    )
    .is_err()
    {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}
