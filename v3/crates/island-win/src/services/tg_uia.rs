use crate::services::launcher::enumerate_visible_windows;
use crate::system::now_unix_ms;
use island_core::parsers::{parse_telegram_chat_row, qualifies_for_chat_banner};
use island_core::state_machine::NotificationItem;
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, IUIAutomationSelectionItemPattern,
    IUIAutomationValuePattern, TreeScope_Children, TreeScope_Descendants, UIA_ButtonControlTypeId,
    UIA_ControlTypePropertyId, UIA_EditControlTypeId, UIA_InvokePatternId, UIA_NamePropertyId,
    UIA_SelectionItemPatternId, UIA_ValuePatternId,
};

/// Native COM UIAutomation fallback for Telegram Desktop (when TDLib is not logged in/ready).
pub struct TelegramUiaScanner {
    seen: HashMap<String, (i32, bool, String)>,
    primed: bool,
    seq: u64,
}

impl TelegramUiaScanner {
    pub fn new() -> Self {
        Self {
            seen: HashMap::new(),
            primed: false,
            seq: 0,
        }
    }

    pub fn poll_once(&mut self, skip_private: bool) -> Vec<NotificationItem> {
        let Some(tg_hwnd) = find_telegram_hwnd() else {
            return Vec::new();
        };
        unsafe {
            let Ok(uia): windows::core::Result<IUIAutomation> =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            else {
                return Vec::new();
            };
            let Ok(root) = uia.ElementFromHandle(tg_hwnd) else {
                return Vec::new();
            };
            let Ok(cond) =
                uia.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from("Chats"))
            else {
                return Vec::new();
            };
            let Ok(chats) = root.FindFirst(TreeScope_Descendants, &cond) else {
                return Vec::new();
            };
            let Ok(true_cond) = uia.CreateTrueCondition() else {
                return Vec::new();
            };
            let Ok(rows) = chats.FindAll(TreeScope_Children, &true_cond) else {
                return Vec::new();
            };
            let count = rows.Length().unwrap_or(0).min(60);

            let mut found = Vec::new();
            let now_ms = now_unix_ms();
            for i in 0..count {
                let Ok(el) = rows.GetElement(i) else { continue };
                let raw_name = el
                    .CurrentName()
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let Some(parsed) = parse_telegram_chat_row(&raw_name) else {
                    continue;
                };
                let key = parsed.chat_name.to_ascii_lowercase();
                let prev = self.seen.insert(
                    key.clone(),
                    (parsed.unread_count, parsed.has_mention, parsed.preview.clone()),
                );
                if self.seen.len() > 1000 {
                    if let Some(evict) = self.seen.keys().find(|k| *k != &key).cloned() {
                        self.seen.remove(&evict);
                    }
                }
                if !self.primed || parsed.is_muted {
                    continue;
                }
                let prev_lower = parsed.preview.trim().to_ascii_lowercase();
                let is_transient_typing = prev_lower.contains("typing")
                    || prev_lower.contains("mengetik")
                    || prev_lower.contains("recording")
                    || prev_lower.contains("merekam");
                let triggered = match prev {
                    None => parsed.unread_count >= 1,
                    Some((old_badge, old_mention, old_preview)) => {
                        parsed.unread_count > old_badge
                            || (parsed.has_mention && !old_mention)
                            || (parsed.unread_count >= 1
                                && parsed.unread_count >= old_badge
                                && !is_transient_typing
                                && !parsed.preview.is_empty()
                                && parsed.preview != old_preview)
                    }
                };
                if triggered
                    && qualifies_for_chat_banner(
                        &parsed.chat_name,
                        &parsed.chat_type,
                        &parsed.sender_name,
                        parsed.has_mention,
                        skip_private,
                    )
                {
                    self.seq = self.seq.wrapping_add(1);
                    found.push(NotificationItem {
                        id: format!("uia_{}_{}_{}", parsed.chat_name, parsed.unread_count, self.seq),
                        app_name: "Telegram".into(),
                        primary_app_id: "Telegram.TelegramDesktop".into(),
                        sender: parsed.chat_name,
                        message: parsed.preview,
                        timestamp_unix_ms: now_ms,
                        is_chat: true,
                        accent_hex: "#38BDF8".into(),
                        chat_id: 0,
                    });
                }
            }
            if count > 0 || !self.seen.is_empty() {
                self.primed = true;
            }
            found
        }
    }
}

/// Try to send a reply directly into Telegram Desktop via UIAutomation ValuePattern + Send button.
pub fn try_send_telegram_reply_uia(chat_name: &str, reply_text: &str) -> bool {
    let txt = reply_text.trim();
    if txt.is_empty() {
        return false;
    }
    let Some(tg_hwnd) = find_telegram_hwnd() else {
        return false;
    };
    unsafe {
        let Ok(uia): windows::core::Result<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let Ok(root) = uia.ElementFromHandle(tg_hwnd) else {
            return false;
        };

        // Select matching chat if chat_name provided
        if !chat_name.trim().is_empty() {
            if let Ok(cond) = uia.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from("Chats"))
            {
                if let Ok(chats) = root.FindFirst(TreeScope_Descendants, &cond) {
                    if let Ok(tc) = uia.CreateTrueCondition() {
                        if let Ok(rows) = chats.FindAll(TreeScope_Children, &tc) {
                            let count = rows.Length().unwrap_or(0).min(40);
                            let needle = chat_name.to_ascii_lowercase();
                            for i in 0..count {
                                if let Ok(el) = rows.GetElement(i) {
                                    let name = el
                                        .CurrentName()
                                        .map(|b| b.to_string().replace('\u{200e}', ""))
                                        .unwrap_or_default();
                                    if name.to_ascii_lowercase().contains(&needle) {
                                        if let Ok(inv) =
                                            el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(
                                                UIA_InvokePatternId,
                                            )
                                        {
                                            let _ = inv.Invoke();
                                        } else if let Ok(sel) = el
                                            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                                                UIA_SelectionItemPatternId,
                                            )
                                        {
                                            let _ = sel.Select();
                                        }
                                        std::thread::sleep(std::time::Duration::from_millis(180));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Fill message edit box
        let Ok(edit_cond) = uia.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_EditControlTypeId.0 as i32),
        ) else {
            return false;
        };
        let Ok(edit) = root.FindFirst(TreeScope_Descendants, &edit_cond) else {
            return false;
        };
        let Ok(vp) = edit.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        else {
            return false;
        };
        if vp.SetValue(&BSTR::from(txt)).is_err() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));

        // Click Send button
        if let (Ok(btn_c), Ok(name_c)) = (
            uia.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0 as i32),
            ),
            uia.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from("Send")),
        ) {
            if let Ok(and_c) = uia.CreateAndCondition(&btn_c, &name_c) {
                if let Ok(send_btn) = root.FindFirst(TreeScope_Descendants, &and_c) {
                    if let Ok(inv) = send_btn
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    {
                        return inv.Invoke().is_ok();
                    }
                }
            }
        }
        false
    }
}

fn find_telegram_hwnd() -> Option<HWND> {
    for (hwnd, _title, exe) in enumerate_visible_windows() {
        let low = exe.to_ascii_lowercase();
        if low.ends_with("\\telegram.exe") || low.ends_with("/telegram.exe") {
            return Some(HWND(hwnd as *mut c_void));
        }
    }
    None
}
