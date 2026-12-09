use crate::state_machine::{DeviceAlertEvent, DeviceAlertKind, NotificationItem};
use serde_json::Value;
use std::collections::HashMap;

// ============================================================
// 1. Windows Toast XML & Universal Notification Parser
// ============================================================

pub fn friendly_app_name(primary_id: &str) -> String {
    let lower = primary_id.to_ascii_lowercase();
    if lower.contains("telegram") {
        return "Telegram".into();
    }
    if lower.contains("whatsapp") {
        return "WhatsApp".into();
    }
    if lower.contains("discord") {
        return "Discord".into();
    }
    if lower.contains("slack") {
        return "Slack".into();
    }
    if lower.contains("teams") {
        return "Teams".into();
    }
    if lower.contains("outlook") || lower.contains("mail") {
        return "Mail".into();
    }
    if lower.contains("brave") {
        return "Brave".into();
    }
    if lower.contains("chrome") {
        return "Chrome".into();
    }
    if lower.contains("edge") {
        return "Edge".into();
    }
    if lower.contains("spotify") {
        return "Spotify".into();
    }
    if lower.contains("screensketch") {
        return "Snipping Tool".into();
    }
    if lower.contains("immersivecontrolpanel") {
        return "Windows Settings".into();
    }
    if lower.contains("securitycenter") {
        return "Windows Security".into();
    }
    if lower.contains("egui") {
        return "ESET Security".into();
    }
    let trimmed = primary_id.trim();
    if trimmed.is_empty() {
        return "Windows".into();
    }
    let before_bang = trimmed.split('!').next().unwrap_or(trimmed);
    let before_us = before_bang.split('_').next().unwrap_or(before_bang);
    let after_dot = before_us.rsplit('.').next().unwrap_or(before_us).trim();
    if !after_dot.is_empty() {
        after_dot.to_string()
    } else {
        "Windows".into()
    }
}

pub fn is_chat_app(app_name: &str) -> bool {
    matches!(
        app_name,
        "Telegram" | "WhatsApp" | "Discord" | "Slack" | "Teams"
    )
}

pub fn accent_for_app(app_name: &str) -> &'static str {
    match app_name {
        "Telegram" => "#38BDF8",
        "WhatsApp" => "#30D158",
        "Discord" => "#818CF8",
        "Spotify" => "#30D158",
        "Slack" => "#BF5AF2",
        "Teams" => "#5E5CE6",
        "Mail" => "#0A84FF",
        _ => "#0A84FF",
    }
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Extract `<text ...>...</text>` nodes from Windows Toast XML without heavyweight XML crates.
pub fn extract_toast_texts(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start_tag) = rest.find("<text") {
        let after_start = &rest[start_tag + 5..];
        // Make sure next char is whitespace, '>', or '/' (not e.g. <textbox>)
        let first = after_start.chars().next();
        if !matches!(first, Some(' ' | '\t' | '\r' | '\n' | '>' | '/')) {
            rest = after_start;
            continue;
        }
        let Some(tag_end) = after_start.find('>') else {
            break;
        };
        if tag_end > 0 && after_start.as_bytes()[tag_end - 1] == b'/' {
            rest = &after_start[tag_end + 1..];
            continue;
        }
        let content_start = &after_start[tag_end + 1..];
        let Some(close_idx) = content_start.find("</text>") else {
            break;
        };
        let raw_val = &content_start[..close_idx];
        let cleaned = xml_unescape(raw_val).trim().to_string();
        if !cleaned.is_empty() {
            out.push(cleaned);
        }
        rest = &content_start[close_idx + 7..];
    }
    out
}

pub fn parse_toast_xml(
    id: &str,
    primary_app_id: &str,
    xml_payload: &str,
    timestamp_unix_ms: i64,
) -> Option<NotificationItem> {
    if xml_payload.trim().is_empty() {
        return None;
    }
    let texts = extract_toast_texts(xml_payload);
    if texts.is_empty() {
        return None;
    }
    let app_name = friendly_app_name(primary_app_id);
    let sender = texts[0].clone();
    let message = if texts.len() > 1 {
        texts[1..].join(" · ")
    } else {
        app_name.clone()
    };
    let is_chat = is_chat_app(&app_name);
    let accent = accent_for_app(&app_name).to_string();
    Some(NotificationItem {
        id: id.to_string(),
        app_name,
        primary_app_id: primary_app_id.to_string(),
        sender,
        message,
        timestamp_unix_ms,
        is_chat,
        accent_hex: accent,
        chat_id: 0,
    })
}

// ============================================================
// 2. TDLib Incoming Private Message Filter (exact v2 parity)
// ============================================================

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownChat {
    pub title: String,
    pub is_private: bool,
    pub is_muted: bool,
}

pub fn extract_tdlib_message_text(content: &Value) -> Option<String> {
    let ctype = content.get("@type").and_then(Value::as_str)?;
    let caption = content
        .get("caption")
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let text = match ctype {
        "messageText" => content
            .get("text")
            .and_then(|t| t.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "messagePhoto" => {
            if caption.is_empty() {
                "[Foto]".to_string()
            } else {
                format!("[Foto] {}", caption)
            }
        }
        "messageVideo" => {
            if caption.is_empty() {
                "[Video]".to_string()
            } else {
                format!("[Video] {}", caption)
            }
        }
        "messageVideoNote" => "[Video Bulat]".to_string(),
        "messageDocument" => {
            if caption.is_empty() {
                "[Dokumen]".to_string()
            } else {
                format!("[Dokumen] {}", caption)
            }
        }
        "messageAnimation" => {
            if caption.is_empty() {
                "[GIF]".to_string()
            } else {
                format!("[GIF] {}", caption)
            }
        }
        "messageAudio" => {
            if caption.is_empty() {
                "[Audio]".to_string()
            } else {
                format!("[Audio] {}", caption)
            }
        }
        "messageVoiceNote" => "[Pesan Suara]".to_string(),
        "messageSticker" => "[Stiker]".to_string(),
        "messageAnimatedEmoji" => content
            .get("emoji")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "[Emoji]".to_string()),
        "messagePoll" => {
            let q = content
                .get("poll")
                .and_then(|p| p.get("question"))
                .and_then(|q| q.get("text").and_then(Value::as_str).or_else(|| q.as_str()))
                .map(str::trim)
                .unwrap_or("");
            if q.is_empty() {
                "[Polling]".to_string()
            } else {
                format!("[Polling] {}", q)
            }
        }
        "messageCall" => "[Panggilan]".to_string(),
        "messageLocation" | "messageVenue" => "[Lokasi]".to_string(),
        "messageContact" => "[Kontak]".to_string(),
        "messageStory" => "[Story]".to_string(),
        "messageInvoice" => "[Tagihan]".to_string(),
        _ => {
            if !caption.is_empty() {
                caption.to_string()
            } else {
                return None;
            }
        }
    };
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Parse a live incoming TDLib `updateNewMessage` into a `NotificationItem`.
/// Accepts all unmuted Telegram chats (private, group, bot, channel, and service),
/// plus mentions inside muted chats. Only rejects outgoing, stale (>120s), and muted non-mention messages.
pub fn parse_tdlib_incoming_message(
    msg: &Value,
    known_chats: &HashMap<i64, KnownChat>,
    now_unix_seconds: Option<i64>,
) -> Option<NotificationItem> {
    if msg.get("is_outgoing").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let chat_id = msg.get("chat_id").and_then(Value::as_i64)?;
    if let (Some(now), Some(date)) = (now_unix_seconds, msg.get("date").and_then(Value::as_i64)) {
        if date > 0 && (now - date).abs() > 120 {
            return None;
        }
    }
    let has_mention = msg
        .get("contains_unread_mention")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let known = known_chats.get(&chat_id);
    if known.map(|c| c.is_muted).unwrap_or(false) && !has_mention {
        return None;
    }
    let title = known
        .map(|c| c.title.as_str())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or("Telegram")
        .to_string();
    let content = msg.get("content")?;
    let text = extract_tdlib_message_text(content)?;
    let msg_date = msg.get("date").and_then(Value::as_i64).unwrap_or(0);
    let ts_ms = if msg_date > 0 {
        msg_date.saturating_mul(1000)
    } else {
        now_unix_seconds.unwrap_or(0).saturating_mul(1000)
    };
    let msg_id = msg.get("id").and_then(Value::as_i64).unwrap_or(ts_ms);
    Some(NotificationItem {
        id: format!("td_{}_{}", chat_id, msg_id),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: title,
        message: text,
        timestamp_unix_ms: ts_ms,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id,
    })
}

/// Parse a TDLib `chat` object (from `updateNewChat`) with an explicit effective mute flag
/// (accounting for `use_default_mute_for` + `updateScopeNotificationSettings`).
pub fn parse_tdlib_unread_chat_with_mute(
    chat: &Value,
    effective_is_muted: bool,
) -> Option<(NotificationItem, u32)> {
    let chat_id = chat.get("id").and_then(Value::as_i64)?;
    let unread_count = chat
        .get("unread_count")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;
    if unread_count == 0 {
        return None;
    }
    let unread_mentions = chat
        .get("unread_mention_count")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if effective_is_muted && unread_mentions == 0 {
        return None;
    }
    let last_msg = chat.get("last_message")?;
    if last_msg.get("is_outgoing").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let content = last_msg.get("content")?;
    let text = extract_tdlib_message_text(content)?;
    let title = chat
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or("Telegram")
        .to_string();
    let msg_date = last_msg.get("date").and_then(Value::as_i64).unwrap_or(0);
    let ts_ms = msg_date.saturating_mul(1000);
    let msg_id = last_msg.get("id").and_then(Value::as_i64).unwrap_or(ts_ms);
    Some((
        NotificationItem {
            id: format!("td_{}_{}", chat_id, msg_id),
            app_name: "Telegram".into(),
            primary_app_id: "Telegram.TelegramDesktop".into(),
            sender: title,
            message: text,
            timestamp_unix_ms: ts_ms,
            is_chat: true,
            accent_hex: "#38BDF8".into(),
            chat_id,
        },
        unread_count,
    ))
}

/// Parse a TDLib `chat` object using its inline `notification_settings.mute_for`.
pub fn parse_tdlib_unread_chat(chat: &Value) -> Option<(NotificationItem, u32)> {
    let is_muted = chat
        .get("notification_settings")
        .and_then(|ns| ns.get("mute_for"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        > 0;
    parse_tdlib_unread_chat_with_mute(chat, is_muted)
}

// ============================================================
// 3. Telegram UIA Chat Row Parser (exact v2 anti-bug parity)
// ============================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedChatRow {
    pub chat_type: String,
    pub chat_name: String,
    pub sender_name: String,
    pub preview: String,
    pub unread_count: i32,
    pub has_mention: bool,
    pub is_muted: bool,
}

pub fn is_bot_name(name: &str) -> bool {
    let t = name.trim().to_ascii_lowercase();
    if t.is_empty() {
        return false;
    }
    t.ends_with("bot") || t.contains("_bot")
}

pub fn is_timestamp_token(token: &str) -> bool {
    let t = token.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "yesterday"
            | "today"
            | "kemarin"
            | "hari ini"
            | "mon"
            | "tue"
            | "wed"
            | "thu"
            | "fri"
            | "sat"
            | "sun"
    ) {
        return true;
    }
    // Check HH:MM [AM|PM]
    let stripped_ampm = lower
        .strip_suffix("am")
        .or_else(|| lower.strip_suffix("pm"))
        .map(str::trim)
        .unwrap_or(&lower);
    if let Some((h, m)) = stripped_ampm.split_once(':') {
        if (1..=2).contains(&h.len())
            && m.len() == 2
            && h.chars().all(|c| c.is_ascii_digit())
            && m.chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    // Check DD.MM(.YYYY), DD/MM(/YYYY), DD-MM(-YYYY)
    for sep in ['.', '/', '-'] {
        let parts: Vec<&str> = t.split(sep).collect();
        if (2..=3).contains(&parts.len())
            && (1..=2).contains(&parts[0].len())
            && (1..=2).contains(&parts[1].len())
            && parts[0].chars().all(|c| c.is_ascii_digit())
            && parts[1].chars().all(|c| c.is_ascii_digit())
            && (parts.len() == 2
                || ((2..=4).contains(&parts[2].len())
                    && parts[2].chars().all(|c| c.is_ascii_digit())))
        {
            return true;
        }
    }
    false
}

fn parse_unread_token(s: &str) -> Option<i32> {
    let lower = s.to_ascii_lowercase();
    let idx = lower.find("new message")?;
    let prefix = lower[..idx].trim_end();
    let digits = prefix
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or("");
    if digits.is_empty() {
        None
    } else {
        digits.parse::<i32>().ok()
    }
}

pub fn parse_telegram_chat_row(raw_row_name: &str) -> Option<ParsedChatRow> {
    let cleaned = raw_row_name
        .replace(['\u{200e}', '\u{200f}'], "")
        .trim()
        .to_string();
    if cleaned.is_empty() {
        return None;
    }
    let parts: Vec<&str> = cleaned
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let chat_type = parts[0].to_string();
    let chat_name = parts[1].to_string();
    let has_mention = parts
        .iter()
        .any(|p| p.to_ascii_lowercase().contains("mentioned"));
    let is_muted = parts.iter().any(|p| p.eq_ignore_ascii_case("muted"));
    let unread_count = parse_unread_token(&cleaned).unwrap_or(0);

    let mut preview = String::new();
    for p in parts[2..].iter().rev() {
        if !is_timestamp_token(p)
            && parse_unread_token(p).is_none()
            && !p.eq_ignore_ascii_case("mentioned")
            && !p.eq_ignore_ascii_case("muted")
            && !p.eq_ignore_ascii_case("pinned")
            && !p.eq_ignore_ascii_case("draft")
        {
            preview = (*p).to_string();
            break;
        }
    }

    let mut sender_name = chat_name.clone();
    if !preview.is_empty() && !is_timestamp_token(&preview) {
        if let Some((left, right)) = preview.split_once(':') {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && l.parse::<i32>().is_err() && !r.is_empty() {
                sender_name = l.to_string();
                preview = r.to_string();
            }
        }
    }

    if preview.trim().is_empty() {
        preview = "Pesan baru".to_string();
    }

    Some(ParsedChatRow {
        chat_type,
        chat_name,
        sender_name,
        preview,
        unread_count,
        has_mention,
        is_muted,
    })
}

pub fn qualifies_for_chat_banner(
    chat_name: &str,
    chat_type: &str,
    sender_name: &str,
    has_mention_badge: bool,
    skip_private: bool,
) -> bool {
    if chat_type.eq_ignore_ascii_case("bot")
        || is_bot_name(chat_name)
        || is_bot_name(sender_name)
        || chat_type.eq_ignore_ascii_case("channel")
        || chat_name.eq_ignore_ascii_case("saved messages")
    {
        return false;
    }
    if chat_type.eq_ignore_ascii_case("chat")
        || chat_type.eq_ignore_ascii_case("private")
        || chat_type.eq_ignore_ascii_case("user")
    {
        return !skip_private;
    }
    if chat_type.eq_ignore_ascii_case("group") {
        return has_mention_badge;
    }
    false
}

// ============================================================
// 4. LRC Lyrics Parser
// ============================================================

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    pub time_sec: f64,
    pub text: String,
}

pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let trimmed = raw.trim();
        let Some(open) = trimmed.find('[') else {
            continue;
        };
        let Some(close) = trimmed[open + 1..].find(']') else {
            continue;
        };
        let tag = &trimmed[open + 1..open + 1 + close];
        let Some((min_s, sec_s)) = tag.split_once(':') else {
            continue;
        };
        let (Ok(mins), Ok(secs)) = (min_s.parse::<u32>(), sec_s.parse::<f64>()) else {
            continue;
        };
        let text = trimmed[open + 1 + close + 1..].trim();
        if !text.is_empty() {
            lines.push(LyricLine {
                time_sec: (mins as f64) * 60.0 + secs,
                text: text.to_string(),
            });
        }
    }
    lines.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    lines
}

pub fn current_lyric_line(lines: &[LyricLine], position_sec: f64) -> &str {
    let mut current = "";
    for line in lines {
        if line.time_sec <= position_sec {
            current = &line.text;
        } else {
            break;
        }
    }
    current
}

// ============================================================
// 5. WMO Weather Code Description
// ============================================================

pub fn describe_wmo_code(code: i32) -> &'static str {
    match code {
        0 => "Cerah",
        1 | 2 => "Cerah Berawan",
        3 => "Berawan",
        45 | 48 => "Berkabut",
        51 | 53 | 55 => "Gerimis",
        61 | 63 => "Hujan Ringan",
        65 => "Hujan Lebat",
        80 | 81 | 82 => "Hujan Lokal",
        95 | 96 | 99 => "Badai Petir",
        _ => "Berawan",
    }
}

// ============================================================
// 6. Privacy ConsentStore Evaluator
// ============================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentUsageEntry {
    pub raw_key_name: String,
    pub last_used_stop: i64,
}

pub fn clean_consent_app_name(raw: &str) -> String {
    let normalized = raw.replace('#', "\\");
    let file_part = normalized.rsplit('\\').next().unwrap_or(&normalized);
    let stem = match file_part.rfind('.') {
        Some(dot) if file_part[dot + 1..].eq_ignore_ascii_case("exe") => &file_part[..dot],
        _ => file_part,
    };
    let stem = stem.trim();
    if stem.is_empty() {
        return raw.to_string();
    }
    let before_us = stem.split('_').next().unwrap_or(stem);
    let after_dot = before_us.rsplit('.').next().unwrap_or(before_us);
    after_dot.to_string()
}

pub fn evaluate_active_consent(entries: &[ConsentUsageEntry]) -> (bool, String) {
    for entry in entries {
        if entry.last_used_stop == 0 && !entry.raw_key_name.trim().is_empty() {
            return (true, clean_consent_app_name(&entry.raw_key_name));
        }
    }
    (false, String::new())
}

// ============================================================
// 7. Device Power Transition Evaluator
// ============================================================

#[derive(Debug, Clone, Default)]
pub struct PowerMonitorState {
    baseline_ready: bool,
    last_charging: bool,
    low_battery_notified: bool,
    full_battery_notified: bool,
}

impl PowerMonitorState {
    pub fn evaluate_transition(
        &mut self,
        is_charging: bool,
        battery_percent: i32,
        has_battery: bool,
        now_ms: i64,
    ) -> Option<DeviceAlertEvent> {
        let pct = battery_percent.clamp(0, 100);
        if !self.baseline_ready {
            self.baseline_ready = true;
            self.last_charging = is_charging;
            self.low_battery_notified = !is_charging && pct <= 20;
            self.full_battery_notified = is_charging && pct >= 100;
            return None;
        }
        if is_charging != self.last_charging {
            self.last_charging = is_charging;
            if is_charging {
                self.low_battery_notified = false;
                return Some(DeviceAlertEvent {
                    kind: DeviceAlertKind::ChargerConnected,
                    title: "Mengisi Daya".into(),
                    subtitle: if has_battery {
                        format!("Baterai {}% · Charger terpasang", pct)
                    } else {
                        "Daya AC terhubung".into()
                    },
                    battery_percent: if has_battery { Some(pct) } else { None },
                    accent_hex: "#30D158".into(),
                    duration_seconds: 3.2,
                    timestamp_ms: now_ms,
                });
            }
            self.full_battery_notified = false;
            return Some(DeviceAlertEvent {
                kind: DeviceAlertKind::ChargerDisconnected,
                title: "Mode Baterai".into(),
                subtitle: if has_battery {
                    format!("Sisa daya {}% · Charger dicabut", pct)
                } else {
                    "Charger dicabut".into()
                },
                battery_percent: if has_battery { Some(pct) } else { None },
                accent_hex: "#0A84FF".into(),
                duration_seconds: 3.0,
                timestamp_ms: now_ms,
            });
        }
        if has_battery {
            if !is_charging && pct <= 20 && !self.low_battery_notified {
                self.low_battery_notified = true;
                return Some(DeviceAlertEvent {
                    kind: DeviceAlertKind::BatteryLow,
                    title: format!("Baterai Lemah · {}%", pct),
                    subtitle: "Segera hubungkan charger Anda".into(),
                    battery_percent: Some(pct),
                    accent_hex: "#FF9F0A".into(),
                    duration_seconds: 4.0,
                    timestamp_ms: now_ms,
                });
            }
            if pct > 25 {
                self.low_battery_notified = false;
            }
            if is_charging && pct >= 100 && !self.full_battery_notified {
                self.full_battery_notified = true;
                return Some(DeviceAlertEvent {
                    kind: DeviceAlertKind::BatteryFull,
                    title: "Baterai Penuh · 100%".into(),
                    subtitle: "Charger sudah bisa dicabut".into(),
                    battery_percent: Some(100),
                    accent_hex: "#30D158".into(),
                    duration_seconds: 3.6,
                    timestamp_ms: now_ms,
                });
            }
            if pct < 98 {
                self.full_battery_notified = false;
            }
        }
        None
    }
}

pub fn create_wellness_reminder(now_ms: i64) -> DeviceAlertEvent {
    DeviceAlertEvent {
        kind: DeviceAlertKind::WellnessReminder,
        title: "Waktunya Istirahat & Minum Air".into(),
        subtitle: "Alihkan pandangan 20 detik agar mata tetap segar".into(),
        battery_percent: None,
        accent_hex: "#30D158".into(),
        duration_seconds: 10.0,
        timestamp_ms: now_ms,
    }
}

// ============================================================
// 8. Agent Pipe Hook Payload Parser + Packaged App Helpers
// ============================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentHookPayload {
    pub event_name: String,
    pub tool_name: String,
    pub command_preview: String,
    pub cwd: String,
}

pub fn parse_agent_hook_payload(json: &str) -> AgentHookPayload {
    let Ok(val) = serde_json::from_str::<Value>(json) else {
        return AgentHookPayload {
            event_name: String::new(),
            tool_name: "Tool".into(),
            command_preview: String::new(),
            cwd: String::new(),
        };
    };
    let event_name = val
        .get("hook_event_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let tool_name = val
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("Tool")
        .to_string();
    let cwd = val
        .get("cwd")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let command_preview = match val.get("tool_input") {
        Some(Value::Object(map)) => map
            .get("command")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| Value::Object(map.clone()).to_string()),
        Some(other) => other.to_string(),
        None => String::new(),
    };
    AgentHookPayload {
        event_name,
        tool_name,
        command_preview,
        cwd,
    }
}

pub fn is_packaged_path(exe_path: &str) -> bool {
    exe_path.to_ascii_lowercase().contains("\\windowsapps\\")
}

pub fn parse_package_family_name(package_dir_name: &str) -> Option<String> {
    let trimmed = package_dir_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let dbl = trimmed.find("__")?;
    if dbl == 0 || dbl + 2 >= trimmed.len() {
        return None;
    }
    let publisher_id = &trimmed[dbl + 2..];
    let first_us = trimmed.find('_')?;
    if first_us == 0 || first_us >= dbl {
        return None;
    }
    Some(format!("{}_{}", &trimmed[..first_us], publisher_id))
}

pub fn is_valid_tray_tile_bounds(width: i32, height: i32) -> bool {
    (10..=96).contains(&width) && (10..=96).contains(&height)
}

/// Compute seek target in seconds given a click x inside `[bar_left, bar_left + bar_width]`.
pub fn compute_seek_position_sec(
    click_x: f32,
    bar_left: f32,
    bar_width: f32,
    duration_sec: f64,
) -> f64 {
    if bar_width <= 0.0 || duration_sec <= 0.0 {
        return 0.0;
    }
    let ratio = ((click_x - bar_left) / bar_width).clamp(0.0, 1.0) as f64;
    ratio * duration_sec
}
