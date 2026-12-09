#![windows_subsystem = "windows"]

use island_core::parsers::{extract_tdlib_message_text, parse_tdlib_incoming_message, KnownChat};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::{c_char, c_double, c_int, CStr, CString, OsStr};
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};

type TdCreateClientId = unsafe extern "C" fn() -> c_int;
type TdSend = unsafe extern "C" fn(c_int, *const c_char);
type TdReceive = unsafe extern "C" fn(c_double) -> *const c_char;
type TdExecute = unsafe extern "C" fn(*const c_char) -> *const c_char;

struct TdApi {
    _hmod: HMODULE,
    create_client_id: TdCreateClientId,
    send: TdSend,
    receive: TdReceive,
    execute: TdExecute,
}

unsafe impl Send for TdApi {}
unsafe impl Sync for TdApi {}

impl TdApi {
    fn load() -> Result<Self, String> {
        let candidates = tdjson_candidate_paths();
        for p in &candidates {
            if !p.is_file() {
                continue;
            }
            let wide: Vec<u16> = OsStr::new(p).encode_wide().chain(Some(0)).collect();
            unsafe {
                if let Ok(hmod) =
                    LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH)
                {
                    if let Some(api) = Self::resolve(hmod) {
                        return Ok(api);
                    }
                }
            }
        }
        Err(format!(
            "tdjson.dll tidak ditemukan (dicari di {} lokasi)",
            candidates.len()
        ))
    }

    unsafe fn resolve(hmod: HMODULE) -> Option<Self> {
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let p = GetProcAddress(hmod, PCSTR(concat!($name, "\0").as_ptr()))?;
                std::mem::transmute::<_, $ty>(p)
            }};
        }
        Some(Self {
            _hmod: hmod,
            create_client_id: sym!("td_create_client_id", TdCreateClientId),
            send: sym!("td_send", TdSend),
            receive: sym!("td_receive", TdReceive),
            execute: sym!("td_execute", TdExecute),
        })
    }

    fn execute_json(&self, req: &str) -> Option<String> {
        let c = CString::new(req).ok()?;
        unsafe {
            let ptr = (self.execute)(c.as_ptr());
            if ptr.is_null() {
                None
            } else {
                Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
            }
        }
    }

    fn send_json(&self, client_id: i32, req: &str) {
        if client_id < 0 {
            return;
        }
        if let Ok(c) = CString::new(req) {
            unsafe {
                (self.send)(client_id, c.as_ptr());
            }
        }
    }

    fn receive_json(&self, timeout_sec: f64) -> Option<String> {
        unsafe {
            let ptr = (self.receive)(timeout_sec);
            if ptr.is_null() {
                None
            } else {
                Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
            }
        }
    }
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("IslandNative")
}

fn tdjson_candidate_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("tdjson.dll"));
        }
    }
    let dd = data_dir();
    out.push(dd.join("v3").join("tdjson.dll"));
    out.push(dd.join("v2").join("tdjson.dll"));
    out
}

fn now_unix_sec() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum InCmd {
    Start,
    LoginPhone {
        api_id: i32,
        api_hash: String,
        phone: String,
    },
    LoginQr {
        api_id: i32,
        api_hash: String,
    },
    Code {
        code: String,
    },
    Password {
        password: String,
    },
    Send {
        chat_id: i64,
        #[serde(default)]
        sender: String,
        text: String,
    },
    ResetSession,
    Shutdown,
}

#[derive(Debug, Clone, Serialize)]
struct StatusPayload {
    event: &'static str,
    state: String,
    status: String,
    ready: bool,
    api_id: i32,
    api_hash: String,
    phone: String,
    qr_link: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChatScope {
    Private,
    Group,
    Channel,
}

#[derive(Debug, Clone, Default)]
struct ScopeMuteDefaults {
    private_muted: bool,
    group_muted: bool,
    channel_muted: bool,
}

impl ScopeMuteDefaults {
    fn is_muted(&self, scope: ChatScope) -> bool {
        match scope {
            ChatScope::Private => self.private_muted,
            ChatScope::Group => self.group_muted,
            ChatScope::Channel => self.channel_muted,
        }
    }
}

#[derive(Debug, Clone)]
struct ChatTrack {
    scope: ChatScope,
    use_default_mute_for: bool,
    mute_for: i64,
    unread_count: u32,
    unread_mention_count: u32,
    /// Latest incoming message snapshot: `(msg_id, ts_ms, text)`.
    last_incoming: Option<(i64, i64, String)>,
}

struct SharedTdState {
    client_id: i32,
    auth_state: String,
    status: String,
    qr_link: String,
    params_sent: bool,
    prefer_qr: bool,
    api_id: i32,
    api_hash: String,
    phone: String,
    chats: HashMap<i64, KnownChat>,
    chat_tracks: HashMap<i64, ChatTrack>,
    scope_mutes: ScopeMuteDefaults,
    load_chats_pages: u8,
    send_seq: u64,
}

impl SharedTdState {
    fn is_ready(&self) -> bool {
        self.auth_state == "authorizationStateReady"
    }

    fn effective_is_muted(&self, track: &ChatTrack) -> bool {
        if track.use_default_mute_for {
            self.scope_mutes.is_muted(track.scope)
        } else {
            track.mute_for > 0
        }
    }

    fn status_payload(&self) -> StatusPayload {
        StatusPayload {
            event: "status",
            state: self.auth_state.clone(),
            status: self.status.clone(),
            ready: self.is_ready(),
            api_id: self.api_id,
            api_hash: self.api_hash.clone(),
            phone: self.phone.clone(),
            qr_link: self.qr_link.clone(),
        }
    }
}

fn emit_unread_sync_if_eligible(
    out_lock: &Mutex<io::Stdout>,
    st: &SharedTdState,
    cid: i64,
    allow_emit_read: bool,
) {
    let Some(track) = st.chat_tracks.get(&cid) else {
        return;
    };
    let is_muted = st.effective_is_muted(track);
    if track.unread_count == 0 || (is_muted && track.unread_mention_count == 0) {
        if allow_emit_read {
            emit_json(
                out_lock,
                &json!({
                    "event": "chat_read",
                    "chat_id": cid,
                }),
            );
        }
        return;
    }
    let Some((msg_id, ts_ms, text)) = &track.last_incoming else {
        return;
    };
    let title = st
        .chats
        .get(&cid)
        .map(|c| c.title.as_str())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or("Telegram");
    emit_json(
        out_lock,
        &json!({
            "event": "unread_sync",
            "id": format!("td_{}_{}", cid, msg_id),
            "app_name": "Telegram",
            "primary_app_id": "Telegram.TelegramDesktop",
            "sender": title,
            "message": text,
            "timestamp_unix_ms": ts_ms,
            "is_chat": true,
            "accent_hex": "#38BDF8",
            "chat_id": cid,
            "unread_count": track.unread_count,
        }),
    );
}

fn parse_incoming_last_msg(msg: &Value) -> Option<(i64, i64, String)> {
    if msg.get("is_outgoing").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let content = msg.get("content")?;
    let text = extract_tdlib_message_text(content)?;
    let msg_date = msg.get("date").and_then(Value::as_i64).unwrap_or(0);
    let ts_ms = msg_date.saturating_mul(1000);
    let msg_id = msg.get("id").and_then(Value::as_i64).unwrap_or(ts_ms);
    Some((msg_id, ts_ms, text))
}

fn chat_scope_from_td_chat(chat: &Value) -> ChatScope {
    let ty = chat.get("type");
    match ty.and_then(|t| t.get("@type")).and_then(Value::as_str) {
        Some("chatTypePrivate") | Some("chatTypeSecret") => ChatScope::Private,
        Some("chatTypeSupergroup") => {
            if ty.and_then(|t| t.get("is_channel")).and_then(Value::as_bool) == Some(true) {
                ChatScope::Channel
            } else {
                ChatScope::Group
            }
        }
        _ => ChatScope::Group,
    }
}

fn emit_json(out_lock: &Mutex<io::Stdout>, val: &impl Serialize) {
    if let Ok(line) = serde_json::to_string(val) {
        if let Ok(mut out) = out_lock.lock() {
            let _ = writeln!(out, "{}", line);
            let _ = out.flush();
        }
    }
}

fn load_legacy_creds(dd: &Path) -> (i32, String, String) {
    let mut api_id = 0;
    let mut api_hash = String::new();
    let mut phone = String::new();
    let path = dd.join("config.txt");
    if let Ok(text) = fs::read_to_string(&path) {
        for raw in text.lines() {
            let line = raw.trim();
            if let Some((k, v)) = line.split_once('=') {
                let k_low = k.trim().to_ascii_lowercase();
                let val = v.trim();
                match k_low.as_str() {
                    "tg.api_id" => {
                        if let Ok(n) = val.parse::<i32>() {
                            api_id = n;
                        }
                    }
                    "tg.api_hash" => api_hash = val.to_string(),
                    "tg.phone" => phone = val.to_string(),
                    _ => {}
                }
            }
        }
    }
    (api_id, api_hash, phone)
}

fn save_legacy_creds(dd: &Path, api_id: i32, api_hash: &str, phone: &str) {
    let _ = fs::create_dir_all(dd);
    let path = dd.join("config.txt");
    let mut lines: Vec<String> = fs::read_to_string(&path)
        .map(|s| s.lines().map(|l| l.to_string()).collect())
        .unwrap_or_default();
    let mut upsert = |key: &str, val: &str| {
        let prefix = format!("{}=", key);
        if let Some(pos) = lines
            .iter()
            .position(|l| l.to_ascii_lowercase().starts_with(&prefix))
        {
            lines[pos] = format!("{}={}", key, val);
        } else {
            lines.push(format!("{}={}", key, val));
        }
    };
    upsert("tg.api_id", &api_id.to_string());
    upsert("tg.api_hash", api_hash);
    upsert("tg.phone", phone);
    let _ = fs::write(&path, lines.join("\r\n") + "\r\n");
}

fn send_tdlib_parameters(api: &TdApi, st: &mut SharedTdState, dd: &Path) {
    if st.client_id < 0 || st.params_sent || st.api_id <= 0 || st.api_hash.trim().is_empty() {
        return;
    }
    let td_dir = dd.join("td");
    let _ = fs::create_dir_all(&td_dir);
    let dir_str = td_dir.to_string_lossy().into_owned();
    let req = json!({
        "@type": "setTdlibParameters",
        "use_test_dc": false,
        "database_directory": dir_str,
        "files_directory": dir_str,
        "database_encryption_key": "",
        "use_file_database": false,
        "use_chat_info_database": false,
        "use_message_database": false,
        "use_secret_chats": false,
        "api_id": st.api_id,
        "api_hash": st.api_hash,
        "system_language_code": "id",
        "device_model": "IslandNative",
        "system_version": "Windows",
        "application_version": "3.0.0"
    });
    st.params_sent = true;
    st.status = "mengirim parameter TDLib…".into();
    api.send_json(st.client_id, &req.to_string());
}

fn send_phone(api: &TdApi, st: &mut SharedTdState) {
    let req = json!({
        "@type": "setAuthenticationPhoneNumber",
        "phone_number": st.phone,
        "settings": { "@type": "phoneNumberAuthenticationSettings" }
    });
    st.status = "mengirim nomor ke Telegram…".into();
    api.send_json(st.client_id, &req.to_string());
}

fn strip_unread_count_suffix(raw: &str) -> &str {
    let s = raw.trim();
    if let Some(open) = s.rfind(" (") {
        if let Some(inner) = s[open + 2..].strip_suffix(')') {
            let low = inner.trim().to_ascii_lowercase();
            if let Some((num_part, unit)) = low.split_once(' ') {
                if !num_part.is_empty()
                    && num_part.chars().all(|c| c.is_ascii_digit())
                    && matches!(unit.trim(), "pesan" | "message" | "messages" | "unread")
                {
                    return s[..open].trim();
                }
            }
        }
    }
    s
}

fn resolve_chat_id_by_sender(chats: &HashMap<i64, KnownChat>, sender: &str) -> i64 {
    let clean = strip_unread_count_suffix(sender);
    let needle = clean.to_lowercase();
    if needle.is_empty() {
        return 0;
    }
    // 1. Unique exact match on private chats (refuse ambiguous duplicate display names!)
    let mut priv_matches: Vec<i64> = chats
        .iter()
        .filter(|(_, c)| c.is_private && c.title.trim().to_lowercase() == needle)
        .map(|(&cid, _)| cid)
        .collect();
    if priv_matches.len() == 1 {
        return priv_matches.remove(0);
    }
    if priv_matches.len() > 1 {
        return 0;
    }
    // 2. Unique exact match on any chat (e.g. group mention)
    let mut any_matches: Vec<i64> = chats
        .iter()
        .filter(|(_, c)| c.title.trim().to_lowercase() == needle)
        .map(|(&cid, _)| cid)
        .collect();
    if any_matches.len() == 1 {
        return any_matches.remove(0);
    }
    0
}

fn start_client_locked(api: &TdApi, st: &mut SharedTdState) {
    if st.client_id >= 0 {
        return;
    }
    let _ = api.execute_json("{\"@type\":\"setLogVerbosityLevel\",\"new_verbosity_level\":1}");
    st.client_id = unsafe { (api.create_client_id)() };
    st.params_sent = false;
    st.status = "menghubungkan…".into();
    api.send_json(st.client_id, "{\"@type\":\"getAuthorizationState\"}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Safe non-destructive probe for automated tests: loads tdjson.dll & reads version without touching `td\`.
    if let Some(pos) = args
        .iter()
        .position(|a| a.eq_ignore_ascii_case("--probe-version"))
    {
        let report_path = args.get(pos + 1).map(PathBuf::from);
        let msg = match TdApi::load() {
            Ok(api) => {
                let ver = api
                    .execute_json("{\"@type\":\"getOption\",\"name\":\"version\"}")
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .and_then(|v| v.get("value").and_then(Value::as_str).map(|s| s.to_string()))
                    .unwrap_or_else(|| "unknown".into());
                format!("TDLIB_PROBE_OK version={}", ver)
            }
            Err(e) => format!("TDLIB_PROBE_ERR {}", e),
        };
        if let Some(p) = report_path {
            let _ = fs::write(p, &msg);
        } else {
            println!("{}", msg);
        }
        std::process::exit(if msg.starts_with("TDLIB_PROBE_OK") { 0 } else { 1 });
    }

    let dd = data_dir();
    let (api_id, api_hash, phone) = load_legacy_creds(&dd);
    let out_lock = Arc::new(Mutex::new(io::stdout()));

    let state = Arc::new(Mutex::new(SharedTdState {
        client_id: -1,
        auth_state: String::new(),
        status: if api_id > 0 && !api_hash.is_empty() {
            "siap menghubungkan…".into()
        } else {
            "belum disetel".into()
        },
        qr_link: String::new(),
        params_sent: false,
        prefer_qr: false,
        api_id,
        api_hash,
        phone,
        chats: HashMap::new(),
        chat_tracks: HashMap::new(),
        scope_mutes: ScopeMuteDefaults::default(),
        load_chats_pages: 0,
        send_seq: 0,
    }));

    let api = match TdApi::load() {
        Ok(a) => Arc::new(a),
        Err(err) => {
            if let Ok(mut st) = state.lock() {
                st.status = err;
                emit_json(&out_lock, &st.status_payload());
            }
            // Wait until stdin closes so parent doesn't tight-loop restarts
            let mut line = String::new();
            let _ = io::stdin().read_line(&mut line);
            return;
        }
    };

    let stop = Arc::new(AtomicBool::new(false));

    // Auto-connect if legacy credentials exist (preserves user's live logged-in `td\` session!)
    if let Ok(mut st) = state.lock() {
        if st.api_id > 0 && !st.api_hash.trim().is_empty() {
            start_client_locked(&api, &mut st);
        }
        emit_json(&out_lock, &st.status_payload());
    }

    // Background TDLib receive loop
    let api_rx = api.clone();
    let st_rx = state.clone();
    let out_rx = out_lock.clone();
    let stop_rx = stop.clone();
    let dd_rx = dd.clone();
    let rx_thread = std::thread::Builder::new()
        .name("tdlib-receive".into())
        .spawn(move || {
            while !stop_rx.load(Ordering::Relaxed) {
                let Some(raw) = api_rx.receive_json(0.4) else {
                    continue;
                };
                let Ok(val) = serde_json::from_str::<Value>(&raw) else {
                    continue;
                };
                let ty = val.get("@type").and_then(Value::as_str).unwrap_or("");
                let msg_client = val.get("@client_id").and_then(Value::as_i64).map(|x| x as i32);

                let Ok(mut st) = st_rx.lock() else {
                    continue;
                };
                if let Some(cid) = msg_client {
                    if st.client_id >= 0 && cid != st.client_id {
                        continue;
                    }
                }

                match ty {
                    "updateAuthorizationState" => {
                        let astate = val
                            .get("authorization_state")
                            .and_then(|a| a.get("@type"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        st.auth_state = astate.clone();
                        match astate.as_str() {
                            "authorizationStateWaitTdlibParameters" => {
                                send_tdlib_parameters(&api_rx, &mut st, &dd_rx);
                            }
                            "authorizationStateWaitPhoneNumber" => {
                                if st.prefer_qr {
                                    api_rx.send_json(
                                        st.client_id,
                                        "{\"@type\":\"requestQrCodeAuthentication\",\"other_user_ids\":[]}",
                                    );
                                    st.status = "meminta QR Code dari Telegram…".into();
                                } else if !st.phone.trim().is_empty() {
                                    st.status =
                                        "siap login — klik 'Login via QR' atau 'Hubungkan'".into();
                                } else {
                                    st.status = "isi nomor telepon atau pilih Login via QR".into();
                                }
                            }
                            "authorizationStateWaitOtherDeviceConfirmation" => {
                                let link = val
                                    .get("authorization_state")
                                    .and_then(|a| a.get("link"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                st.qr_link = link;
                                st.status =
                                    "Scan QR di HP: Telegram → Pengaturan → Perangkat → Tautkan"
                                        .into();
                            }
                            "authorizationStateReady" => {
                                st.prefer_qr = false;
                                st.qr_link.clear();
                                st.load_chats_pages = 1;
                                for scope in [
                                    "notificationSettingsScopePrivateChats",
                                    "notificationSettingsScopeGroupChats",
                                    "notificationSettingsScopeChannelChats",
                                ] {
                                    api_rx.send_json(
                                        st.client_id,
                                        &json!({
                                            "@type": "getScopeNotificationSettings",
                                            "scope": { "@type": scope },
                                            "@extra": format!("scope_mute:{}", scope),
                                        })
                                        .to_string(),
                                    );
                                }
                                api_rx.send_json(
                                    st.client_id,
                                    "{\"@type\":\"loadChats\",\"limit\":50,\"@extra\":\"load_chats\"}",
                                );
                                st.status = "siap (terhubung)".into();
                            }
                            "authorizationStateWaitCode" => {
                                st.status = "perlu kode OTP — cek pesan dari Telegram".into();
                            }
                            "authorizationStateWaitPassword" => {
                                st.status = "perlu sandi 2FA — masukkan sandi lalu klik Kirim 2FA"
                                    .into();
                            }
                            "authorizationStateClosed" => {
                                st.client_id = -1;
                                st.params_sent = false;
                                st.chats.clear();
                                st.chat_tracks.clear();
                                st.load_chats_pages = 0;
                            }
                            _ => {}
                        }
                        emit_json(&out_rx, &st.status_payload());
                    }
                    "ok" => {
                        let extra = val.get("@extra").and_then(Value::as_str).unwrap_or("");
                        if extra == "load_chats"
                            && st.is_ready()
                            && st.chats.len() < 200
                            && st.load_chats_pages < 8
                        {
                            st.load_chats_pages += 1;
                            api_rx.send_json(
                                st.client_id,
                                "{\"@type\":\"loadChats\",\"limit\":50,\"@extra\":\"load_chats\"}",
                            );
                        }
                    }
                    "message" => {
                        let extra = val.get("@extra").and_then(Value::as_str).unwrap_or("");
                        if let Some(rest) = extra.strip_prefix("send_reply:") {
                            let cid = rest
                                .rsplit_once(':')
                                .and_then(|(_, c)| c.parse::<i64>().ok())
                                .unwrap_or(0);
                            emit_json(
                                &out_rx,
                                &json!({
                                    "event": "send_result",
                                    "chat_id": cid,
                                    "ok": true,
                                    "error": "",
                                }),
                            );
                        }
                    }
                    "error" => {
                        let extra = val.get("@extra").and_then(Value::as_str).unwrap_or("");
                        let code = val.get("code").and_then(Value::as_i64).unwrap_or(0);
                        let emsg = val
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        // TDLib returns 404 Not Found when loadChats reaches the end of the chat list
                        if extra == "load_chats" && code == 404 {
                            continue;
                        }
                        if let Some(rest) = extra.strip_prefix("send_reply:") {
                            let cid = rest
                                .rsplit_once(':')
                                .and_then(|(_, c)| c.parse::<i64>().ok())
                                .unwrap_or(0);
                            emit_json(
                                &out_rx,
                                &json!({
                                    "event": "send_result",
                                    "chat_id": cid,
                                    "ok": false,
                                    "error": format!("TDLib {} — {}", code, emsg),
                                }),
                            );
                            continue;
                        }
                        st.status = format!("galat: {}", emsg);
                        emit_json(&out_rx, &st.status_payload());
                    }
                    "updateChatTitle" => {
                        if let (Some(cid), Some(title)) = (
                            val.get("chat_id").and_then(Value::as_i64),
                            val.get("title").and_then(Value::as_str),
                        ) {
                            if let Some(entry) = st.chats.get_mut(&cid) {
                                entry.title = title.to_string();
                            }
                        }
                    }
                    "scopeNotificationSettings" => {
                        let extra = val.get("@extra").and_then(Value::as_str).unwrap_or("");
                        if let Some(scope_ty) = extra.strip_prefix("scope_mute:") {
                            let muted = val.get("mute_for").and_then(Value::as_i64).unwrap_or(0) > 0;
                            let target_scope = match scope_ty {
                                "notificationSettingsScopePrivateChats" => {
                                    st.scope_mutes.private_muted = muted;
                                    Some(ChatScope::Private)
                                }
                                "notificationSettingsScopeGroupChats" => {
                                    st.scope_mutes.group_muted = muted;
                                    Some(ChatScope::Group)
                                }
                                "notificationSettingsScopeChannelChats" => {
                                    st.scope_mutes.channel_muted = muted;
                                    Some(ChatScope::Channel)
                                }
                                _ => None,
                            };
                            if let Some(sc) = target_scope {
                                let affected: Vec<i64> = st
                                    .chat_tracks
                                    .iter()
                                    .filter(|(_, t)| t.scope == sc && t.use_default_mute_for)
                                    .map(|(&cid, _)| cid)
                                    .collect();
                                for cid in affected {
                                    if let Some(track) = st.chat_tracks.get(&cid).cloned() {
                                        let eff = st.effective_is_muted(&track);
                                        if let Some(kc) = st.chats.get_mut(&cid) {
                                            kc.is_muted = eff;
                                        }
                                        emit_unread_sync_if_eligible(&out_rx, &st, cid, eff);
                                    }
                                }
                            }
                        }
                    }
                    "updateScopeNotificationSettings" => {
                        let scope_ty = val
                            .get("scope")
                            .and_then(|s| s.get("@type"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let muted = val
                            .get("notification_settings")
                            .and_then(|ns| ns.get("mute_for"))
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                            > 0;
                        let target_scope = match scope_ty {
                            "notificationSettingsScopePrivateChats" => {
                                st.scope_mutes.private_muted = muted;
                                Some(ChatScope::Private)
                            }
                            "notificationSettingsScopeGroupChats" => {
                                st.scope_mutes.group_muted = muted;
                                Some(ChatScope::Group)
                            }
                            "notificationSettingsScopeChannelChats" => {
                                st.scope_mutes.channel_muted = muted;
                                Some(ChatScope::Channel)
                            }
                            _ => None,
                        };
                        if let Some(sc) = target_scope {
                            let affected: Vec<i64> = st
                                .chat_tracks
                                .iter()
                                .filter(|(_, t)| t.scope == sc && t.use_default_mute_for)
                                .map(|(&cid, _)| cid)
                                .collect();
                            for cid in affected {
                                if let Some(track) = st.chat_tracks.get(&cid).cloned() {
                                    let eff = st.effective_is_muted(&track);
                                    if let Some(kc) = st.chats.get_mut(&cid) {
                                        kc.is_muted = eff;
                                    }
                                    emit_unread_sync_if_eligible(&out_rx, &st, cid, eff);
                                }
                            }
                        }
                    }
                    "updateChatNotificationSettings" => {
                        if let Some(cid) = val.get("chat_id").and_then(Value::as_i64) {
                            let ns = val.get("notification_settings");
                            let use_default = ns
                                .and_then(|n| n.get("use_default_mute_for"))
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let mute_for = ns
                                .and_then(|n| n.get("mute_for"))
                                .and_then(Value::as_i64)
                                .unwrap_or(0);
                            if let Some(track) = st.chat_tracks.get_mut(&cid) {
                                track.use_default_mute_for = use_default;
                                track.mute_for = mute_for;
                                let snapshot = track.clone();
                                let eff = st.effective_is_muted(&snapshot);
                                if let Some(kc) = st.chats.get_mut(&cid) {
                                    kc.is_muted = eff;
                                }
                                // Only emit chat_read when a chat becomes muted (never because unread_count == 0)
                                emit_unread_sync_if_eligible(&out_rx, &st, cid, eff);
                            } else if let Some(kc) = st.chats.get_mut(&cid) {
                                kc.is_muted = mute_for > 0;
                            }
                        }
                    }
                    "updateChatLastMessage" => {
                        if let Some(cid) = val.get("chat_id").and_then(Value::as_i64) {
                            let next_last = val
                                .get("last_message")
                                .and_then(parse_incoming_last_msg);
                            if let Some(track) = st.chat_tracks.get_mut(&cid) {
                                track.last_incoming = next_last;
                                // NEVER emit chat_read from updateChatLastMessage! TDLib fires this
                                // right after updateNewMessage before updateChatReadInbox updates unread_count.
                                emit_unread_sync_if_eligible(&out_rx, &st, cid, false);
                            }
                        }
                    }
                    "updateChatReadInbox" => {
                        if let Some(cid) = val.get("chat_id").and_then(Value::as_i64) {
                            let unread = val
                                .get("unread_count")
                                .and_then(Value::as_u64)
                                .unwrap_or(0)
                                .min(u32::MAX as u64) as u32;
                            if let Some(track) = st.chat_tracks.get_mut(&cid) {
                                track.unread_count = unread;
                                emit_unread_sync_if_eligible(&out_rx, &st, cid, unread == 0);
                            } else if unread == 0 {
                                emit_json(
                                    &out_rx,
                                    &json!({
                                        "event": "chat_read",
                                        "chat_id": cid,
                                    }),
                                );
                            }
                        }
                    }
                    "updateChatUnreadMentionCount" => {
                        if let Some(cid) = val.get("chat_id").and_then(Value::as_i64) {
                            let mentions = val
                                .get("unread_mention_count")
                                .and_then(Value::as_u64)
                                .unwrap_or(0)
                                .min(u32::MAX as u64) as u32;
                            if let Some(track) = st.chat_tracks.get_mut(&cid) {
                                track.unread_mention_count = mentions;
                                emit_unread_sync_if_eligible(&out_rx, &st, cid, false);
                            }
                        }
                    }
                    "updateNewChat" => {
                        if let Some(chat) = val.get("chat") {
                            if let Some(cid) = chat.get("id").and_then(Value::as_i64) {
                                let title = chat
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Telegram")
                                    .to_string();
                                let scope = chat_scope_from_td_chat(chat);
                                let is_private = scope == ChatScope::Private;
                                let ns = chat.get("notification_settings");
                                let use_default_mute_for = ns
                                    .and_then(|n| n.get("use_default_mute_for"))
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false);
                                let mute_for = ns
                                    .and_then(|n| n.get("mute_for"))
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0);
                                let unread_count = chat
                                    .get("unread_count")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0)
                                    .min(u32::MAX as u64) as u32;
                                let unread_mention_count = chat
                                    .get("unread_mention_count")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0)
                                    .min(u32::MAX as u64) as u32;
                                let last_incoming = chat
                                    .get("last_message")
                                    .and_then(parse_incoming_last_msg);
                                let track = ChatTrack {
                                    scope,
                                    use_default_mute_for,
                                    mute_for,
                                    unread_count,
                                    unread_mention_count,
                                    last_incoming,
                                };
                                let is_muted = st.effective_is_muted(&track);
                                st.chats.insert(
                                    cid,
                                    KnownChat {
                                        title,
                                        is_private,
                                        is_muted,
                                    },
                                );
                                st.chat_tracks.insert(cid, track);
                                if unread_count > 0 {
                                    emit_unread_sync_if_eligible(&out_rx, &st, cid, false);
                                }
                            }
                        }
                    }
                    "updateNewMessage" => {
                        if let Some(msg) = val.get("message") {
                            let is_outgoing =
                                msg.get("is_outgoing").and_then(Value::as_bool) == Some(true);
                            let cid = msg.get("chat_id").and_then(Value::as_i64).unwrap_or(0);
                            if !is_outgoing && cid != 0 {
                                if let Some(track) = st.chat_tracks.get_mut(&cid) {
                                    if let Some(last) = parse_incoming_last_msg(msg) {
                                        track.last_incoming = Some(last);
                                    }
                                    track.unread_count = track.unread_count.saturating_add(1);
                                }
                            }
                            let now_s = now_unix_sec();
                            if let Some(item) =
                                parse_tdlib_incoming_message(msg, &st.chats, Some(now_s))
                            {
                                emit_json(
                                    &out_rx,
                                    &json!({
                                        "event": "message",
                                        "id": item.id,
                                        "app_name": item.app_name,
                                        "primary_app_id": item.primary_app_id,
                                        "sender": item.sender,
                                        "message": item.message,
                                        "timestamp_unix_ms": item.timestamp_unix_ms,
                                        "is_chat": item.is_chat,
                                        "accent_hex": item.accent_hex,
                                        "chat_id": item.chat_id,
                                    }),
                                );
                            } else if !is_outgoing && cid != 0 {
                                let date = msg.get("date").and_then(Value::as_i64).unwrap_or(0);
                                let muted = st.chats.get(&cid).map(|c| c.is_muted).unwrap_or(false);
                                let ctype = msg
                                    .get("content")
                                    .and_then(|c| c.get("@type"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("none");
                                emit_json(
                                    &out_rx,
                                    &json!({
                                        "event": "diag",
                                        "msg": format!(
                                            "TDLib skipped chat_id={} muted={} age_s={} ctype={}",
                                            cid,
                                            muted,
                                            if date > 0 { now_s - date } else { -1 },
                                            ctype
                                        ),
                                    }),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        });

    // Stdin command loop — automatically terminates cleanly when parent process closes pipe / crashes!
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let Ok(raw) = line else { break };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(cmd) = serde_json::from_str::<InCmd>(trimmed) else {
            continue;
        };
        match cmd {
            InCmd::Shutdown => break,
            InCmd::Start => {
                if let Ok(mut st) = state.lock() {
                    if st.api_id > 0 && !st.api_hash.trim().is_empty() {
                        start_client_locked(&api, &mut st);
                    }
                    emit_json(&out_lock, &st.status_payload());
                }
            }
            InCmd::LoginPhone {
                api_id,
                api_hash,
                phone,
            } => {
                if let Ok(mut st) = state.lock() {
                    st.prefer_qr = false;
                    st.api_id = api_id;
                    st.api_hash = api_hash.trim().to_string();
                    st.phone = phone.trim().to_string();
                    save_legacy_creds(&dd, st.api_id, &st.api_hash, &st.phone);
                    if st.client_id < 0 {
                        start_client_locked(&api, &mut st);
                    } else if st.is_ready() {
                        st.status = "siap (sudah terhubung!)".into();
                    } else if st.auth_state == "authorizationStateWaitPhoneNumber" {
                        if !st.phone.is_empty() {
                            send_phone(&api, &mut st);
                        } else {
                            st.status = "isi Nomor Telepon (+62…) dulu".into();
                        }
                    } else if st.auth_state == "authorizationStateWaitCode" {
                        api.send_json(st.client_id, "{\"@type\":\"resendAuthenticationCode\"}");
                        st.status = "mengirim ulang kode OTP…".into();
                    } else {
                        send_tdlib_parameters(&api, &mut st, &dd);
                    }
                    emit_json(&out_lock, &st.status_payload());
                }
            }
            InCmd::LoginQr { api_id, api_hash } => {
                if let Ok(mut st) = state.lock() {
                    if api_id > 0 {
                        st.api_id = api_id;
                    }
                    if !api_hash.trim().is_empty() {
                        st.api_hash = api_hash.trim().to_string();
                    }
                    if st.api_id <= 0 || st.api_hash.trim().is_empty() {
                        st.status = "API ID dan API Hash belum diisi".into();
                        emit_json(&out_lock, &st.status_payload());
                        continue;
                    }
                    if st.is_ready() {
                        st.status = "siap (sudah terhubung!)".into();
                        emit_json(&out_lock, &st.status_payload());
                        continue;
                    }
                    save_legacy_creds(&dd, st.api_id, &st.api_hash, &st.phone);
                    st.prefer_qr = true;
                    st.qr_link.clear();
                    if st.client_id < 0 {
                        start_client_locked(&api, &mut st);
                    } else {
                        api.send_json(
                            st.client_id,
                            "{\"@type\":\"requestQrCodeAuthentication\",\"other_user_ids\":[]}",
                        );
                        st.status = "meminta QR Code dari Telegram…".into();
                    }
                    emit_json(&out_lock, &st.status_payload());
                }
            }
            InCmd::Code { code } => {
                if let Ok(mut st) = state.lock() {
                    let c = code.trim();
                    if !c.is_empty() && st.client_id >= 0 {
                        let req = json!({
                            "@type": "checkAuthenticationCode",
                            "code": c
                        });
                        api.send_json(st.client_id, &req.to_string());
                        st.status = "memeriksa kode OTP…".into();
                        emit_json(&out_lock, &st.status_payload());
                    }
                }
            }
            InCmd::Password { password } => {
                if let Ok(mut st) = state.lock() {
                    if !password.is_empty() && st.client_id >= 0 {
                        let req = json!({
                            "@type": "checkAuthenticationPassword",
                            "password": password
                        });
                        api.send_json(st.client_id, &req.to_string());
                        st.status = "memeriksa sandi 2FA…".into();
                        emit_json(&out_lock, &st.status_payload());
                    }
                }
            }
            InCmd::Send {
                chat_id,
                sender,
                text,
            } => {
                let err_opt = if let Ok(mut st) = state.lock() {
                    if st.client_id < 0 || !st.is_ready() {
                        Some("Sesi Telegram belum siap (login di Pengaturan)".to_string())
                    } else if text.trim().is_empty() {
                        Some("Pesan kosong".to_string())
                    } else {
                        let cid = if chat_id != 0 {
                            chat_id
                        } else {
                            resolve_chat_id_by_sender(&st.chats, &sender)
                        };
                        if cid != 0 {
                            st.send_seq = st.send_seq.wrapping_add(1);
                            let req = json!({
                                "@type": "sendMessage",
                                "@extra": format!("send_reply:{}:{}", st.send_seq, cid),
                                "chat_id": cid,
                                "input_message_content": {
                                    "@type": "inputMessageText",
                                    "text": {
                                        "@type": "formattedText",
                                        "text": text.trim()
                                    }
                                }
                            });
                            api.send_json(st.client_id, &req.to_string());
                            None
                        } else {
                            Some("Chat belum ditemukan di daftar chat TDLib".to_string())
                        }
                    }
                } else {
                    Some("State TDLib terkunci".to_string())
                };
                // Only emit synchronously on local failure; real ok/error comes asynchronously from TDLib
                if let Some(err_msg) = err_opt {
                    emit_json(
                        &out_lock,
                        &json!({
                            "event": "send_result",
                            "chat_id": chat_id,
                            "ok": false,
                            "error": err_msg,
                        }),
                    );
                }
            }
            InCmd::ResetSession => {
                if let Ok(mut st) = state.lock() {
                    st.chats.clear();
                    st.chat_tracks.clear();
                    st.load_chats_pages = 0;
                    if st.client_id >= 0 {
                        api.send_json(st.client_id, "{\"@type\":\"logOut\"}");
                        st.status = "keluar dari sesi Telegram…".into();
                        emit_json(&out_lock, &st.status_payload());
                    }
                }
            }
        }
    }

    // Graceful TDLib close so `%LOCALAPPDATA%\IslandNative\td\` is flushed cleanly!
    if let Ok(st) = state.lock() {
        if st.client_id >= 0 {
            api.send_json(st.client_id, "{\"@type\":\"close\"}");
        }
    }
    std::thread::sleep(Duration::from_millis(250));
    stop.store(true, Ordering::Relaxed);
    if let Ok(h) = rx_thread {
        let _ = h.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_chat_id_by_sender_prefers_private_and_avoids_ambiguity() {
        let mut chats = HashMap::new();
        chats.insert(
            101,
            KnownChat {
                title: "Rina".into(),
                is_private: true,
                is_muted: false,
            },
        );
        chats.insert(
            -202,
            KnownChat {
                title: "Rina".into(),
                is_private: false,
                is_muted: false,
            },
        );
        chats.insert(
            303,
            KnownChat {
                title: "Budi Dev".into(),
                is_private: true,
                is_muted: false,
            },
        );
        chats.insert(
            404,
            KnownChat {
                title: "Al".into(),
                is_private: true,
                is_muted: false,
            },
        );
        chats.insert(
            505,
            KnownChat {
                title: "Dup".into(),
                is_private: true,
                is_muted: false,
            },
        );
        chats.insert(
            606,
            KnownChat {
                title: "Dup".into(),
                is_private: true,
                is_muted: false,
            },
        );
        // Exact private match wins over group with same name
        assert_eq!(resolve_chat_id_by_sender(&chats, "rina"), 101);
        // Safe unread-count suffix stripped cleanly
        assert_eq!(resolve_chat_id_by_sender(&chats, "Budi Dev (2 pesan)"), 303);
        // Never collide prefix ("Al" != "Alex") or group suffix ("Rina (Dev Team)" != private "Rina")
        assert_eq!(resolve_chat_id_by_sender(&chats, "Alex"), 0);
        assert_eq!(resolve_chat_id_by_sender(&chats, "Rina (Dev Team)"), 0);
        // Never pick randomly between two contacts with identical display name
        assert_eq!(resolve_chat_id_by_sender(&chats, "Dup"), 0);
        assert_eq!(resolve_chat_id_by_sender(&chats, ""), 0);
    }

    #[test]
    fn effective_is_muted_ignores_stale_mute_for_when_use_default_is_true() {
        let st = SharedTdState {
            client_id: -1,
            auth_state: String::new(),
            status: String::new(),
            qr_link: String::new(),
            params_sent: false,
            prefer_qr: false,
            api_id: 0,
            api_hash: String::new(),
            phone: String::new(),
            chats: HashMap::new(),
            chat_tracks: HashMap::new(),
            scope_mutes: ScopeMuteDefaults {
                private_muted: false,
                group_muted: true,
                channel_muted: false,
            },
            load_chats_pages: 0,
            send_seq: 0,
        };
        let private_default_with_stale_mute = ChatTrack {
            scope: ChatScope::Private,
            use_default_mute_for: true,
            mute_for: 2_147_483_647,
            unread_count: 1,
            unread_mention_count: 0,
            last_incoming: None,
        };
        assert!(!st.effective_is_muted(&private_default_with_stale_mute));

        let group_default = ChatTrack {
            scope: ChatScope::Group,
            use_default_mute_for: true,
            mute_for: 0,
            unread_count: 1,
            unread_mention_count: 0,
            last_incoming: None,
        };
        assert!(st.effective_is_muted(&group_default));

        let group_override_unmuted = ChatTrack {
            scope: ChatScope::Group,
            use_default_mute_for: false,
            mute_for: 0,
            unread_count: 1,
            unread_mention_count: 0,
            last_incoming: None,
        };
        assert!(!st.effective_is_muted(&group_override_unmuted));
    }
}
