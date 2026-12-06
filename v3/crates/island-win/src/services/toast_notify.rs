//! Native Windows Toast Notifications for unpackaged desktop apps (inspired by `cpui-notify`).
//! Registers `HKCU\Software\Classes\AppUserModelId\IslandNative.v3` once and displays Windows
//! Action Center toasts via WinRT `ToastNotificationManager` with safe XML escaping & tag hashing.

use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};

const APP_AUMID: &str = "IslandNative.v3";
const APP_DISPLAY_NAME: &str = "IslandNative v3";
const TOAST_GROUP: &str = "island-v3";
const MAX_TAG_UTF16: usize = 64;

static AUMID_REGISTERED: AtomicBool = AtomicBool::new(false);

/// Produce a Windows-safe <=64 UTF-16 toast tag (FNV-1a hashed when too long or prefixed with `#`).
pub fn toast_tag(key: &str) -> String {
    if !key.is_empty() && key.encode_utf16().count() <= MAX_TAG_UTF16 && !key.starts_with('#') {
        return key.to_owned();
    }
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |acc, b| {
        (acc ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("#{:016x}", hash)
}

/// Escape text safely for Windows Toast XML payloads, dropping invalid control chars.
pub fn escape_toast_xml(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' if attribute => out.push_str("&#9;"),
            '\n' if attribute => out.push_str("&#10;"),
            '\r' if attribute => out.push_str("&#13;"),
            '\t' | '\n' | '\r' => out.push(c),
            ch if ch < ' ' || ch == '\u{fffe}' || ch == '\u{ffff}' => {}
            ch => out.push(ch),
        }
    }
    out
}

pub fn build_toast_xml(key: &str, title: &str, body: Option<&str>, silent: bool) -> String {
    let mut xml = String::from("<toast launch=\"");
    xml.push_str(&escape_toast_xml(key, true));
    xml.push_str("\"><visual><binding template=\"ToastGeneric\"><text>");
    xml.push_str(&escape_toast_xml(title, false));
    xml.push_str("</text>");
    if let Some(b) = body.filter(|s| !s.trim().is_empty()) {
        xml.push_str("<text>");
        xml.push_str(&escape_toast_xml(b, false));
        xml.push_str("</text>");
    }
    xml.push_str("</binding></visual>");
    if silent {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}

fn ensure_aumid_registered() -> bool {
    if AUMID_REGISTERED.load(Ordering::Relaxed) {
        return true;
    }
    let reg_path = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{}", APP_AUMID));
    let val_bytes: Vec<u8> = APP_DISPLAY_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let val_name = HSTRING::from("DisplayName");
    let mut hkey = HKEY::default();
    let ok = unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &reg_path,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            let res = RegSetValueExW(hkey, &val_name, 0, REG_SZ, Some(&val_bytes)).is_ok();
            let _ = RegCloseKey(hkey);
            res
        } else {
            false
        }
    };
    if ok {
        AUMID_REGISTERED.store(true, Ordering::Relaxed);
    }
    ok
}

/// Dispatch a native Windows Toast notification asynchronously on a lightweight background thread.
pub fn spawn_native_windows_toast(key: String, title: String, body: Option<String>, silent: bool) {
    std::thread::spawn(move || {
        let _ = send_native_windows_toast(&key, &title, body.as_deref(), silent);
    });
}

/// Synchronously display a native Windows Toast notification using WinRT `ToastNotificationManager`.
pub fn send_native_windows_toast(
    key: &str,
    title: &str,
    body: Option<&str>,
    silent: bool,
) -> bool {
    if !ensure_aumid_registered() {
        return false;
    }
    let doc = match XmlDocument::new() {
        Ok(d) => d,
        Err(_) => return false,
    };
    let xml = build_toast_xml(key, title, body, silent);
    if doc.LoadXml(&HSTRING::from(xml)).is_err() {
        return false;
    }
    let toast = match ToastNotification::CreateToastNotification(&doc) {
        Ok(t) => t,
        Err(_) => return false,
    };
    let _ = toast.SetTag(&HSTRING::from(toast_tag(key)));
    let _ = toast.SetGroup(&HSTRING::from(TOAST_GROUP));
    let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_AUMID)) else {
        return false;
    };
    notifier.Show(&toast).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{build_toast_xml, toast_tag};

    #[test]
    fn toast_tag_and_xml_escaping_work() {
        assert_eq!(toast_tag("timer_done"), "timer_done");
        let hashed = toast_tag(&"x".repeat(80));
        assert!(hashed.starts_with('#') && hashed.len() == 17);
        assert_eq!(hashed, toast_tag(&"x".repeat(80)));

        let xml = build_toast_xml(
            "k<1>",
            "Focus & Rest",
            Some("5'm \"break\"\u{0007}"),
            true,
        );
        assert!(xml.contains("launch=\"k&lt;1&gt;\""));
        assert!(xml.contains("Focus &amp; Rest"));
        assert!(xml.contains("5&apos;m &quot;break&quot;"));
        assert!(!xml.contains('\u{0007}'));
        assert!(xml.contains("<audio silent=\"true\"/>"));
    }
}
