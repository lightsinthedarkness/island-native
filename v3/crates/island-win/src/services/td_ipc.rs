use island_core::state_machine::NotificationItem;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default)]
pub struct TdStatusSnapshot {
    pub state: String,
    pub status: String,
    pub ready: bool,
    pub api_id: i32,
    pub api_hash: String,
    pub phone: String,
    pub qr_link: String,
}

#[derive(Debug, Clone)]
pub enum TdIpcEvent {
    Status(TdStatusSnapshot),
    Message(NotificationItem),
}

pub struct TdIpcClient {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    stop: Arc<AtomicBool>,
    pub status: Arc<Mutex<TdStatusSnapshot>>,
}

impl TdIpcClient {
    pub fn start(event_tx: Sender<TdIpcEvent>) -> Self {
        let stdin = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(TdStatusSnapshot {
            status: "memulai layanan Telegram…".into(),
            ..Default::default()
        }));

        let stdin_bg = stdin.clone();
        let stop_bg = stop.clone();
        let status_bg = status.clone();

        let _ = std::thread::Builder::new()
            .name("island-tg-supervisor".into())
            .spawn(move || {
                supervisor_loop(stdin_bg, stop_bg, status_bg, event_tx);
            });

        Self {
            stdin,
            stop,
            status,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.status.lock().map(|g| g.ready).unwrap_or(false)
    }

    pub fn send_login_phone(&self, api_id: i32, api_hash: &str, phone: &str) {
        self.write_cmd(&json!({
            "cmd": "login_phone",
            "api_id": api_id,
            "api_hash": api_hash,
            "phone": phone
        }));
    }

    pub fn send_login_qr(&self, api_id: i32, api_hash: &str) {
        self.write_cmd(&json!({
            "cmd": "login_qr",
            "api_id": api_id,
            "api_hash": api_hash
        }));
    }

    pub fn send_code(&self, code: &str) {
        self.write_cmd(&json!({ "cmd": "code", "code": code }));
    }

    pub fn send_password(&self, password: &str) {
        self.write_cmd(&json!({ "cmd": "password", "password": password }));
    }

    pub fn send_text(&self, chat_id: i64, text: &str) -> bool {
        if !self.is_ready() || chat_id == 0 || text.trim().is_empty() {
            return false;
        }
        self.write_cmd(&json!({
            "cmd": "send",
            "chat_id": chat_id,
            "text": text.trim()
        }));
        true
    }

    pub fn reset_session(&self) {
        self.write_cmd(&json!({ "cmd": "reset_session" }));
    }

    fn write_cmd(&self, val: &Value) {
        if let Ok(line) = serde_json::to_string(val) {
            if let Ok(mut guard) = self.stdin.lock() {
                if let Some(s) = guard.as_mut() {
                    let _ = writeln!(s, "{}", line);
                    let _ = s.flush();
                }
            }
        }
    }
}

impl Drop for TdIpcClient {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.write_cmd(&json!({ "cmd": "shutdown" }));
        if let Ok(mut guard) = self.stdin.lock() {
            *guard = None; // Closes stdin pipe -> child exits cleanly
        }
    }
}

fn find_helper_exe() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("IslandNativeTg.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let dd = crate::data_dir();
    let p = dd.join("v3").join("IslandNativeTg.exe");
    if p.is_file() {
        return Some(p);
    }
    None
}

fn supervisor_loop(
    stdin_slot: Arc<Mutex<Option<ChildStdin>>>,
    stop: Arc<AtomicBool>,
    status_slot: Arc<Mutex<TdStatusSnapshot>>,
    event_tx: Sender<TdIpcEvent>,
) {
    let mut backoff_ms = 1000u64;
    while !stop.load(Ordering::Relaxed) {
        let Some(helper_path) = find_helper_exe() else {
            if let Ok(mut g) = status_slot.lock() {
                g.status = "IslandNativeTg.exe tidak ditemukan".into();
                let _ = event_tx.send(TdIpcEvent::Status(g.clone()));
            }
            return;
        };

        let spawned: Result<Child, _> = Command::new(&helper_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        let Ok(mut child) = spawned else {
            std::thread::sleep(Duration::from_millis(backoff_ms));
            backoff_ms = (backoff_ms * 2).min(30_000);
            continue;
        };

        backoff_ms = 1000;
        let child_stdin = child.stdin.take();
        let child_stdout = child.stdout.take();
        if let Ok(mut g) = stdin_slot.lock() {
            *g = child_stdin;
        }

        if let Some(stdout) = child_stdout {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(raw) = line else { break };
                let Ok(val) = serde_json::from_str::<Value>(raw.trim()) else {
                    continue;
                };
                match val.get("event").and_then(Value::as_str) {
                    Some("status") => {
                        let snap = TdStatusSnapshot {
                            state: val
                                .get("state")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                            status: val
                                .get("status")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                            ready: val.get("ready").and_then(Value::as_bool).unwrap_or(false),
                            api_id: val.get("api_id").and_then(Value::as_i64).unwrap_or(0) as i32,
                            api_hash: val
                                .get("api_hash")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                            phone: val
                                .get("phone")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                            qr_link: val
                                .get("qr_link")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                        };
                        if let Ok(mut g) = status_slot.lock() {
                            *g = snap.clone();
                        }
                        let _ = event_tx.send(TdIpcEvent::Status(snap));
                    }
                    Some("message") => {
                        let item = NotificationItem {
                            id: val
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("td")
                                .into(),
                            app_name: val
                                .get("app_name")
                                .and_then(Value::as_str)
                                .unwrap_or("Telegram")
                                .into(),
                            primary_app_id: val
                                .get("primary_app_id")
                                .and_then(Value::as_str)
                                .unwrap_or("Telegram.TelegramDesktop")
                                .into(),
                            sender: val
                                .get("sender")
                                .and_then(Value::as_str)
                                .unwrap_or("Telegram")
                                .into(),
                            message: val
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .into(),
                            timestamp_unix_ms: val
                                .get("timestamp_unix_ms")
                                .and_then(Value::as_i64)
                                .unwrap_or(0),
                            is_chat: val.get("is_chat").and_then(Value::as_bool).unwrap_or(true),
                            accent_hex: val
                                .get("accent_hex")
                                .and_then(Value::as_str)
                                .unwrap_or("#38BDF8")
                                .into(),
                            chat_id: val.get("chat_id").and_then(Value::as_i64).unwrap_or(0),
                        };
                        if !item.message.trim().is_empty() {
                            let _ = event_tx.send(TdIpcEvent::Message(item));
                        }
                    }
                    _ => {}
                }
            }
        }

        if let Ok(mut g) = stdin_slot.lock() {
            *g = None;
        }
        let _ = child.kill();
        let _ = child.wait();

        if stop.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(backoff_ms));
        backoff_ms = (backoff_ms * 2).min(30_000);
    }
}
