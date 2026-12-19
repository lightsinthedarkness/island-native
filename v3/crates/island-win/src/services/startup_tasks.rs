//! Startup Apps (`HKCU`/`HKLM` Run, Startup folders) and non-system Scheduled Tasks
//! enumerator + safe non-admin toggles for `HKCU` Run and User Startup folder.

use crate::system::to_wide;
use island_core::ops_opt::{
    classify_startup_risk, classify_task_risk, validate_run_value_name, StartupItem, StartupSource,
};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ,
    KEY_SET_VALUE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
const DISABLED_SUFFIX: &str = ".island-disabled";

pub const HKCU_RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const HKCU_DISABLED_PATH: &str = r"Software\IslandNative\DisabledRun";
pub const HKLM_RUN_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
pub const HKLM_WOW64_RUN_PATH: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
pub const HKLM_DISABLED_PATH: &str = r"SOFTWARE\IslandNative\DisabledRun";
pub const HKLM_DISABLED32_PATH: &str = r"SOFTWARE\IslandNative\DisabledRun32";

fn is_reparse_or_symlink(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

fn enum_reg_run_key(root: HKEY, subkey: &str, source: StartupSource, enabled: bool, out: &mut Vec<StartupItem>) {
    unsafe {
        let mut hkey = HKEY::default();
        let wsub = to_wide(subkey);
        if RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return;
        }
        let mut idx = 0u32;
        let mut name_buf = vec![0u16; 512];
        let mut data_buf = vec![0u8; 4096];
        loop {
            if out.len() >= 400 {
                break;
            }
            let mut name_len = name_buf.len() as u32;
            let mut data_len = data_buf.len() as u32;
            let mut val_type = 0u32;
            let st = RegEnumValueW(
                hkey,
                idx,
                windows::core::PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            );
            idx += 1;
            if st == ERROR_NO_MORE_ITEMS {
                break;
            }
            if st == ERROR_MORE_DATA {
                continue;
            }
            if st != ERROR_SUCCESS {
                break;
            }
            if val_type != REG_SZ.0 && val_type != REG_EXPAND_SZ.0 {
                continue;
            }
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize])
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let u16_count = (data_len as usize) / 2;
            let words: Vec<u16> = data_buf[..u16_count * 2]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
            let target = String::from_utf16_lossy(&words[..end]).trim().to_string();
            let risk = classify_startup_risk(source, &name, &target);
            out.push(StartupItem {
                id: format!("{}:{}", source.short_label(), name),
                name: name.clone(),
                target,
                source,
                enabled,
                risk,
                key_ref: name,
            });
        }
        let _ = RegCloseKey(hkey);
    }
}

fn user_startup_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| {
        PathBuf::from(a)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
    })
}

fn common_startup_folder() -> Option<PathBuf> {
    std::env::var_os("ProgramData").map(|p| {
        PathBuf::from(p)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
    })
}

fn enum_startup_folder(dir: &Path, source: StartupSource, out: &mut Vec<StartupItem>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        if out.len() >= 400 {
            break;
        }
        let path = ent.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || is_reparse_or_symlink(&meta) {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if fname.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let (display, enabled) = if let Some(stripped) = fname.strip_suffix(DISABLED_SUFFIX) {
            (stripped.to_string(), false)
        } else {
            (fname.to_string(), true)
        };
        let target = path.to_string_lossy().into_owned();
        let risk = classify_startup_risk(source, &display, &target);
        out.push(StartupItem {
            id: format!("{}:{}", source.short_label(), display),
            name: display,
            target,
            source,
            enabled,
            risk,
            key_ref: fname.to_string(),
        });
    }
}

fn decode_task_xml_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let words: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&words)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let low = xml.to_ascii_lowercase();
    let start = low.find(&open.to_ascii_lowercase())? + open.len();
    let rest = &xml[start..];
    let end = rest.to_ascii_lowercase().find(&close.to_ascii_lowercase())?;
    Some(rest[..end].trim().to_string())
}

fn walk_scheduled_tasks(
    root: &Path,
    cur: &Path,
    depth: u8,
    visited: &mut usize,
    out: &mut Vec<StartupItem>,
) {
    if depth > 4 || *visited >= 600 || out.len() >= 400 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(cur) else {
        return;
    };
    for ent in entries.flatten() {
        if *visited >= 600 || out.len() >= 400 {
            break;
        }
        *visited += 1;
        let path = ent.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_or_symlink(&meta) {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let task_path = format!(r"\{}", rel.to_string_lossy().replace('/', "\\"));
        let tp_low = task_path.to_ascii_lowercase();
        if tp_low == r"\microsoft\windows"
            || tp_low.starts_with(r"\microsoft\windows\")
            || tp_low == r"\microsoft\defender"
            || tp_low.starts_with(r"\microsoft\defender\")
            || tp_low == r"\microsoft\windows defender"
            || tp_low.starts_with(r"\microsoft\windows defender\")
        {
            continue;
        }
        if meta.is_dir() {
            walk_scheduled_tasks(root, &path, depth + 1, visited, out);
        } else if meta.is_file() && meta.len() <= 256 * 1024 {
            let xml = std::fs::read(&path)
                .map(|b| decode_task_xml_bytes(&b))
                .unwrap_or_default();
            let enabled = extract_xml_tag(&xml, "Enabled")
                .map(|v| !v.eq_ignore_ascii_case("false"))
                .unwrap_or(true);
            let cmd = extract_xml_tag(&xml, "Command").unwrap_or_else(|| "Task Scheduler".into());
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&task_path)
                .to_string();
            let risk = classify_task_risk(&task_path);
            out.push(StartupItem {
                id: format!("Task:{task_path}"),
                name,
                target: cmd,
                source: StartupSource::ScheduledTask,
                enabled,
                risk,
                key_ref: task_path,
            });
        }
    }
}

/// Enumerate `HKCU`/`HKLM` Run entries, Startup folders, and non-system Scheduled Tasks.
pub fn list_startup_and_tasks() -> Vec<StartupItem> {
    let mut out = Vec::new();
    enum_reg_run_key(HKEY_CURRENT_USER, HKCU_RUN_PATH, StartupSource::HkcuRun, true, &mut out);
    enum_reg_run_key(HKEY_CURRENT_USER, HKCU_DISABLED_PATH, StartupSource::HkcuRun, false, &mut out);
    enum_reg_run_key(HKEY_LOCAL_MACHINE, HKLM_RUN_PATH, StartupSource::HklmRun, true, &mut out);
    enum_reg_run_key(HKEY_LOCAL_MACHINE, HKLM_DISABLED_PATH, StartupSource::HklmRun, false, &mut out);
    enum_reg_run_key(
        HKEY_LOCAL_MACHINE,
        HKLM_WOW64_RUN_PATH,
        StartupSource::HklmWow64Run,
        true,
        &mut out,
    );
    enum_reg_run_key(
        HKEY_LOCAL_MACHINE,
        HKLM_DISABLED32_PATH,
        StartupSource::HklmWow64Run,
        false,
        &mut out,
    );

    if let Some(dir) = user_startup_folder() {
        enum_startup_folder(&dir, StartupSource::UserFolder, &mut out);
    }
    if let Some(dir) = common_startup_folder() {
        enum_startup_folder(&dir, StartupSource::CommonFolder, &mut out);
    }

    if let Ok(windir) = std::env::var("WINDIR") {
        let tasks_root = PathBuf::from(windir).join("System32").join("Tasks");
        if tasks_root.is_dir() {
            let mut visited = 0usize;
            walk_scheduled_tasks(&tasks_root, &tasks_root, 0, &mut visited, &mut out);
        }
    }

    out.sort_by(|a, b| {
        (a.source as u8)
            .cmp(&(b.source as u8))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out
}

/// Move a `HKCU\...\Run` entry cleanly to/from `HKCU\Software\IslandNative\DisabledRun` (non-admin).
/// Returns `(previous_enabled, command_value)` for rollback snapshot recording.
pub fn set_hkcu_run_enabled(value_name: &str, enable: bool) -> Result<(bool, String), String> {
    validate_run_value_name(value_name).map_err(String::from)?;
    let (src_sub, dst_sub, prev_enabled) = if enable {
        (HKCU_DISABLED_PATH, HKCU_RUN_PATH, false)
    } else {
        (HKCU_RUN_PATH, HKCU_DISABLED_PATH, true)
    };
    move_reg_string_value(HKEY_CURRENT_USER, src_sub, dst_sub, value_name)
        .map(|val| (prev_enabled, val))
}

fn move_reg_string_value(
    root: HKEY,
    src_sub: &str,
    dst_sub: &str,
    value_name: &str,
) -> Result<String, String> {
    unsafe {
        let mut hsrc = HKEY::default();
        let wsrc = to_wide(src_sub);
        if RegOpenKeyExW(
            root,
            PCWSTR(wsrc.as_ptr()),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut hsrc,
        ) != ERROR_SUCCESS
        {
            return Err("Gagal membuka registry startup sumber".into());
        }
        let wname = to_wide(value_name);
        let mut val_type = REG_VALUE_TYPE(0);
        let mut len = 0u32;
        let q1 = RegQueryValueExW(
            hsrc,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut len),
        );
        if q1 != ERROR_SUCCESS || len == 0 || len > 16 * 1024 {
            let _ = RegCloseKey(hsrc);
            return Err("Entri startup tidak ditemukan".into());
        }
        if val_type != REG_SZ && val_type != REG_EXPAND_SZ {
            let _ = RegCloseKey(hsrc);
            return Err("Tipe nilai registry startup tidak didukung".into());
        }
        let mut buf = vec![0u8; len as usize];
        let q2 = RegQueryValueExW(
            hsrc,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        );
        if q2 != ERROR_SUCCESS
            || (val_type != REG_SZ && val_type != REG_EXPAND_SZ)
            || (len as usize) > buf.len()
        {
            let _ = RegCloseKey(hsrc);
            return Err("Gagal membaca nilai startup".into());
        }

        let words: Vec<u16> = buf[..(len as usize / 2) * 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
        let target_str = String::from_utf16_lossy(&words[..end]);

        // Re-check target risk before mutating
        let risk = classify_startup_risk(StartupSource::HkcuRun, value_name, &target_str);
        if risk == island_core::ops_opt::RiskLevel::Blocked {
            let _ = RegCloseKey(hsrc);
            return Err("Entri startup ini dilindungi sistem".into());
        }

        let mut hdst = HKEY::default();
        let wdst = to_wide(dst_sub);
        let mut disp = windows::Win32::System::Registry::REG_CREATE_KEY_DISPOSITION(0);
        if RegCreateKeyExW(
            root,
            PCWSTR(wdst.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hdst,
            Some(&mut disp),
        ) != ERROR_SUCCESS
        {
            let _ = RegCloseKey(hsrc);
            return Err("Gagal membuat subkey tujuan startup".into());
        }
        let set_st = RegSetValueExW(
            hdst,
            PCWSTR(wname.as_ptr()),
            0,
            val_type,
            Some(&buf[..len as usize]),
        );
        if set_st != ERROR_SUCCESS {
            let _ = RegCloseKey(hdst);
            let _ = RegCloseKey(hsrc);
            return Err("Gagal menulis entri startup ke lokasi tujuan".into());
        }
        let del_st = RegDeleteValueW(hsrc, PCWSTR(wname.as_ptr()));
        if del_st != ERROR_SUCCESS {
            let _ = RegDeleteValueW(hdst, PCWSTR(wname.as_ptr()));
            let _ = RegCloseKey(hdst);
            let _ = RegCloseKey(hsrc);
            return Err("Gagal menghapus entri lama setelah penyalinan (kompensasi dilakukan)".into());
        }
        let _ = RegCloseKey(hdst);
        let _ = RegCloseKey(hsrc);
        Ok(target_str)
    }
}

fn is_safe_startup_filename(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(' ')
        || name.ends_with('.')
        || name.starts_with(' ')
        || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(|c| c.is_control() || c == '\0')
        || name.eq_ignore_ascii_case("desktop.ini")
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5"
            | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4"
            | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    ) {
        return false;
    }
    let mut comps = Path::new(name).components();
    matches!(comps.next(), Some(std::path::Component::Normal(_))) && comps.next().is_none()
}

/// Toggle a file in the current user's Startup folder by adding/removing `.island-disabled`.
pub fn set_user_startup_folder_enabled(key_ref: &str, enable: bool) -> Result<(bool, String), String> {
    if !is_safe_startup_filename(key_ref) {
        return Err("Nama file startup tidak valid".into());
    }
    let base_name = key_ref.strip_suffix(DISABLED_SUFFIX).unwrap_or(key_ref);
    if classify_startup_risk(StartupSource::UserFolder, base_name, key_ref)
        == island_core::ops_opt::RiskLevel::Blocked
    {
        return Err("Item startup ini dilindungi sistem".into());
    }
    let dir = user_startup_folder().ok_or_else(|| "Folder Startup user tidak ditemukan".to_string())?;
    let src = dir.join(key_ref);
    let meta = std::fs::symlink_metadata(&src).map_err(|_| "File startup tidak ditemukan".to_string())?;
    if !meta.is_file() || is_reparse_or_symlink(&meta) {
        return Err("Hanya file biasa (bukan symlink) yang didukung".into());
    }
    let dst_name = if enable {
        key_ref
            .strip_suffix(DISABLED_SUFFIX)
            .ok_or_else(|| "Item sudah aktif".to_string())?
            .to_string()
    } else if key_ref.ends_with(DISABLED_SUFFIX) {
        return Err("Item sudah nonaktif".into());
    } else {
        format!("{key_ref}{DISABLED_SUFFIX}")
    };
    let dst = dir.join(&dst_name);
    if std::fs::symlink_metadata(&dst).is_ok() {
        return Err("File tujuan atau symlink dengan nama sama sudah ada".into());
    }
    std::fs::rename(&src, &dst).map_err(|e| format!("Gagal memindahkan file startup: {e}"))?;
    Ok((!enable, dst_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_enumeration_succeeds_read_only() {
        let items = list_startup_and_tasks();
        assert!(items.len() <= 400);
        for it in &items {
            assert!(!it.name.is_empty());
            if it.source == StartupSource::ScheduledTask {
                let low = it.key_ref.to_ascii_lowercase();
                assert!(!low.starts_with(r"\microsoft\windows\"));
                assert!(!low.starts_with(r"\microsoft\defender\"));
            }
        }
    }

    #[test]
    fn xml_helpers_handle_utf16le_and_utf8() {
        let utf8 = b"<Task><Settings><Enabled>false</Enabled></Settings><Actions><Exec><Command>foo.exe</Command></Exec></Actions></Task>";
        let s = decode_task_xml_bytes(utf8);
        assert_eq!(extract_xml_tag(&s, "Enabled").as_deref(), Some("false"));
        assert_eq!(extract_xml_tag(&s, "Command").as_deref(), Some("foo.exe"));

        let mut utf16 = vec![0xFFu8, 0xFE];
        for cu in "<Enabled>true</Enabled>".encode_utf16() {
            utf16.extend_from_slice(&cu.to_le_bytes());
        }
        let s16 = decode_task_xml_bytes(&utf16);
        assert_eq!(extract_xml_tag(&s16, "Enabled").as_deref(), Some("true"));
    }
}
