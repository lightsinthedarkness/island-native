use crate::system::to_wide;
use island_core::parsers::{evaluate_active_consent, ConsentUsageEntry};
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_READ, REG_QWORD, REG_VALUE_TYPE,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrivacySnapshot {
    pub is_mic_active: bool,
    pub mic_app: String,
    pub is_cam_active: bool,
    pub cam_app: String,
}

const CONSENT_BASE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

pub fn poll_privacy_consent() -> PrivacySnapshot {
    let (mic_active, mic_app) = read_consent_category("microphone");
    let (cam_active, cam_app) = read_consent_category("webcam");
    PrivacySnapshot {
        is_mic_active: mic_active,
        mic_app,
        is_cam_active: cam_active,
        cam_app,
    }
}

fn read_consent_category(category: &str) -> (bool, String) {
    let mut entries = Vec::new();
    let root_path = format!(r"{}\{}", CONSENT_BASE, category);
    collect_from_path(&root_path, &mut entries);
    let non_packaged = format!(r"{}\NonPackaged", root_path);
    collect_from_path(&non_packaged, &mut entries);
    evaluate_active_consent(&entries)
}

fn collect_from_path(subkey: &str, out: &mut Vec<ConsentUsageEntry>) {
    unsafe {
        let wpath = to_wide(subkey);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wpath.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }

        let mut idx = 0u32;
        let mut name_buf = [0u16; 260];
        loop {
            let mut name_len = name_buf.len() as u32;
            let res = RegEnumKeyExW(
                hkey,
                idx,
                windows::core::PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            );
            if res.is_err() {
                break;
            }
            idx += 1;
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if name.eq_ignore_ascii_case("NonPackaged") {
                continue;
            }
            let child_w = to_wide(&name);
            let mut child = HKEY::default();
            if RegOpenKeyExW(hkey, PCWSTR(child_w.as_ptr()), 0, KEY_READ, &mut child).is_ok() {
                let start = read_reg_qword(child, "LastUsedTimeStart");
                let stop = read_reg_qword(child, "LastUsedTimeStop");
                let _ = RegCloseKey(child);
                if let (Some(st), Some(sp)) = (start, stop) {
                    if st > 0 {
                        out.push(ConsentUsageEntry {
                            raw_key_name: name,
                            last_used_stop: sp,
                        });
                    }
                }
            }
        }

        let _ = RegCloseKey(hkey);
    }
}

unsafe fn read_reg_qword(hkey: HKEY, value_name: &str) -> Option<i64> {
    let wname = to_wide(value_name);
    let mut ty = REG_VALUE_TYPE::default();
    let mut val: i64 = 0;
    let mut size = std::mem::size_of::<i64>() as u32;
    if RegQueryValueExW(
        hkey,
        PCWSTR(wname.as_ptr()),
        None,
        Some(&mut ty),
        Some(&mut val as *mut i64 as *mut u8),
        Some(&mut size),
    )
    .is_ok()
        && ty == REG_QWORD
    {
        Some(val)
    } else {
        None
    }
}
