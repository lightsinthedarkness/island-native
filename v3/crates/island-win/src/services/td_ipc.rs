use crate::system::to_wide;
use island_core::state_machine::NotificationItem;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;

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
    UnreadSync {
        item: NotificationItem,
        unread_count: u32,
    },
    ChatRead {
        chat_id: i64,
    },
    Diag(String),
    SendResult {
        chat_id: i64,
        ok: bool,
        error: String,
    },
}

pub struct TdIpcClient {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    stop: Arc<AtomicBool>,
    wake: Arc<(Mutex<u64>, Condvar)>,
    event_tx: Sender<TdIpcEvent>,
    pub status: Arc<Mutex<TdStatusSnapshot>>,
}

impl TdIpcClient {
    pub fn start(event_tx: Sender<TdIpcEvent>) -> Self {
        let stdin = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((Mutex::new(0u64), Condvar::new()));
        let status = Arc::new(Mutex::new(TdStatusSnapshot {
            status: "memulai layanan Telegram…".into(),
            ..Default::default()
        }));

        let stdin_bg = stdin.clone();
        let stop_bg = stop.clone();
        let wake_bg = wake.clone();
        let status_bg = status.clone();
        let tx_bg = event_tx.clone();

        let _ = std::thread::Builder::new()
            .name("island-tg-supervisor".into())
            .spawn(move || {
                supervisor_loop(stdin_bg, stop_bg, wake_bg, status_bg, tx_bg);
            });

        Self {
            stdin,
            stop,
            wake,
            event_tx,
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

    pub fn send_text(&self, chat_id: i64, sender: &str, text: &str) -> bool {
        let clean = text.trim();
        if !self.is_ready() || (chat_id == 0 && sender.trim().is_empty()) || clean.is_empty() {
            return false;
        }
        self.write_cmd(&json!({
            "cmd": "send",
            "chat_id": chat_id,
            "sender": sender.trim(),
            "text": clean
        }))
    }

    pub fn reset_session(&self) {
        self.write_cmd(&json!({ "cmd": "reset_session" }));
    }

    /// Gracefully cycle the isolated `IslandNativeTg.exe` helper so newly installed `tdjson.dll` loads immediately.
    pub fn restart_helper(&self) {
        if let Ok(mut g) = self.status.lock() {
            g.ready = false;
            g.status = "memuat ulang layanan Telegram…".into();
            let _ = self.event_tx.send(TdIpcEvent::Status(g.clone()));
        }
        self.write_cmd(&json!({ "cmd": "shutdown" }));
        if let Ok(mut guard) = self.stdin.lock() {
            *guard = None;
        }
        let (lock, cvar) = &*self.wake;
        if let Ok(mut gen) = lock.lock() {
            *gen = gen.wrapping_add(1);
            cvar.notify_all();
        }
    }

    fn write_cmd(&self, val: &Value) -> bool {
        if let Ok(line) = serde_json::to_string(val) {
            if let Ok(mut guard) = self.stdin.lock() {
                if let Some(s) = guard.as_mut() {
                    if writeln!(s, "{}", line).is_ok() && s.flush().is_ok() {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl Drop for TdIpcClient {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.write_cmd(&json!({ "cmd": "shutdown" }));
        if let Ok(mut guard) = self.stdin.lock() {
            *guard = None; // Closes stdin pipe -> child exits cleanly
        }
        let (lock, cvar) = &*self.wake;
        if let Ok(mut gen) = lock.lock() {
            *gen = gen.wrapping_add(1);
            cvar.notify_all();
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

fn sweep_old_tdlib_dlls() {
    let dir = tdlib_install_dir();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".dll.old") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn supervisor_loop(
    stdin_slot: Arc<Mutex<Option<ChildStdin>>>,
    stop: Arc<AtomicBool>,
    wake: Arc<(Mutex<u64>, Condvar)>,
    status_slot: Arc<Mutex<TdStatusSnapshot>>,
    event_tx: Sender<TdIpcEvent>,
) {
    let mut backoff_ms = 1000u64;
    let mut seen_gen = wake.0.lock().map(|g| *g).unwrap_or(0);
    while !stop.load(Ordering::Relaxed) {
        let Some(helper_path) = find_helper_exe() else {
            if let Ok(mut g) = status_slot.lock() {
                g.ready = false;
                g.status = "IslandNativeTg.exe tidak ditemukan".into();
                let _ = event_tx.send(TdIpcEvent::Status(g.clone()));
            }
            let (lock, cvar) = &*wake;
            if let Ok(guard) = lock.lock() {
                let (next_guard, _) = cvar.wait_timeout(guard, Duration::from_secs(5)).unwrap_or_else(|e| e.into_inner());
                seen_gen = *next_guard;
            }
            continue;
        };

        let spawn_gen = wake.0.lock().map(|g| *g).unwrap_or(seen_gen);
        seen_gen = spawn_gen;

        let spawned: Result<Child, _> = Command::new(&helper_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        let Ok(mut child) = spawned else {
            let (lock, cvar) = &*wake;
            if let Ok(guard) = lock.lock() {
                let (next_guard, _) = cvar
                    .wait_timeout(guard, Duration::from_millis(backoff_ms))
                    .unwrap_or_else(|e| e.into_inner());
                if *next_guard != seen_gen {
                    seen_gen = *next_guard;
                    backoff_ms = 1000;
                    continue;
                }
            }
            backoff_ms = (backoff_ms * 2).min(30_000);
            continue;
        };

        backoff_ms = 1000;
        let child_stdin = child.stdin.take();
        let child_stdout = child.stdout.take();
        if let Ok(mut g) = stdin_slot.lock() {
            *g = child_stdin;
        }
        // Catch any restart requested mid-spawn
        if wake.0.lock().map(|g| *g != spawn_gen).unwrap_or(false) {
            if let Ok(mut g) = stdin_slot.lock() {
                *g = None;
            }
            let _ = child.kill();
            let _ = child.wait();
            sweep_old_tdlib_dlls();
            continue;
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
                    Some("message") | Some("unread_sync") => {
                        let is_unread_sync =
                            val.get("event").and_then(Value::as_str) == Some("unread_sync");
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
                            if is_unread_sync {
                                let unread_count = val
                                    .get("unread_count")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(1)
                                    .clamp(1, u32::MAX as u64)
                                    as u32;
                                let _ = event_tx.send(TdIpcEvent::UnreadSync { item, unread_count });
                            } else {
                                let _ = event_tx.send(TdIpcEvent::Message(item));
                            }
                        }
                    }
                    Some("chat_read") => {
                        let cid = val.get("chat_id").and_then(Value::as_i64).unwrap_or(0);
                        if cid != 0 {
                            let _ = event_tx.send(TdIpcEvent::ChatRead { chat_id: cid });
                        }
                    }
                    Some("diag") => {
                        if let Some(m) = val.get("msg").and_then(Value::as_str) {
                            let _ = event_tx.send(TdIpcEvent::Diag(m.to_string()));
                        }
                    }
                    Some("send_result") => {
                        let cid = val.get("chat_id").and_then(Value::as_i64).unwrap_or(0);
                        let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                        let error = val
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let _ = event_tx.send(TdIpcEvent::SendResult {
                            chat_id: cid,
                            ok,
                            error,
                        });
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
        sweep_old_tdlib_dlls();

        if stop.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(mut g) = status_slot.lock() {
            if g.ready {
                g.ready = false;
                g.status = "menyambung ulang layanan Telegram…".into();
                let _ = event_tx.send(TdIpcEvent::Status(g.clone()));
            }
        }
        // Wake immediately if restart_helper() was explicitly requested; otherwise backoff gently
        let (lock, cvar) = &*wake;
        if let Ok(guard) = lock.lock() {
            if *guard != seen_gen {
                seen_gen = *guard;
                backoff_ms = 1000;
                continue;
            }
            let (next_guard, _) = cvar
                .wait_timeout(guard, Duration::from_millis(backoff_ms))
                .unwrap_or_else(|e| e.into_inner());
            if *next_guard != seen_gen {
                seen_gen = *next_guard;
                backoff_ms = 1000;
                continue;
            }
        }
        backoff_ms = (backoff_ms * 2).min(30_000);
    }
}

/// Target directory where `IslandNativeTg.exe` looks for `tdjson.dll` first.
pub fn tdlib_install_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("IslandNativeTg.exe").is_file() {
                return dir.to_path_buf();
            }
        }
    }
    crate::data_dir().join("v3")
}

/// Returns `true` if `tdjson.dll` is present in any candidate path checked by `IslandNativeTg.exe`.
pub fn is_tdjson_installed() -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("tdjson.dll").is_file() {
                return true;
            }
        }
    }
    let dd = crate::data_dir();
    dd.join("v3").join("tdjson.dll").is_file() || dd.join("v2").join("tdjson.dll").is_file()
}

/// Native Windows file picker for importing `tdjson.dll`.
pub fn pick_tdjson_dll_dialog(owner: HWND) -> Option<String> {
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut file_buf = [0u16; 520];
    let filter: Vec<u16> = "TDLib Library (tdjson.dll)\0tdjson.dll\0DLL Files (*.dll)\0*.dll\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Pilih File tdjson.dll (TDLib Windows x64)");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let s = String::from_utf16_lossy(&file_buf[..end]).trim().to_string();
            if !s.is_empty() && Path::new(&s).is_file() {
                return Some(s);
            }
        }
    }
    None
}

fn same_canonical_path(a: &Path, b: &Path) -> bool {
    matches!(
        (std::fs::canonicalize(a), std::fs::canonicalize(b)),
        (Ok(ca), Ok(cb)) if ca == cb
    )
}

/// Replace an existing (possibly memory-mapped) Windows DLL safely by renaming it to `*.dll.old`
/// on the same volume before copying the replacement into place.
fn replace_dll_safely(src: &Path, dst: &Path, label: &str) -> Result<(), String> {
    if same_canonical_path(src, dst) {
        return Ok(());
    }
    if dst.is_file() {
        let old_path = dst.with_extension("dll.old");
        let _ = std::fs::remove_file(&old_path);
        // Windows permits renaming an active mapped DLL even while a child process holds it open
        if let Err(rename_err) = std::fs::rename(dst, &old_path) {
            // Fall back to direct overwrite if rename fails (e.g. non-locked edge case)
            return std::fs::copy(src, dst)
                .map(|_| ())
                .map_err(|e| format!("Gagal memperbarui {} ({}; {})", label, rename_err, e));
        }
    }
    std::fs::copy(src, dst)
        .map(|_| ())
        .map_err(|e| format!("Gagal menyalin {}: {}", label, e))
}

/// Copy `tdjson.dll` and any matching sibling runtime DLLs (`libcrypto-*`, `libssl-*`,
/// `z.dll`, `zlib1.dll`, `zlib.dll`) from the same folder into `dst_dir`.
pub fn import_tdjson_bundle(src_dll: &Path, dst_dir: &Path) -> Result<usize, String> {
    let fname = src_dll
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Path file tidak valid".to_string())?;
    if !fname.eq_ignore_ascii_case("tdjson.dll") {
        return Err("File yang dipilih harus bernama tdjson.dll".to_string());
    }
    if !src_dll.is_file() {
        return Err("File tdjson.dll tidak ditemukan".to_string());
    }
    std::fs::create_dir_all(dst_dir).map_err(|e| format!("Gagal membuat folder tujuan: {}", e))?;

    let mut copied = 0usize;
    let dst_main = dst_dir.join("tdjson.dll");
    replace_dll_safely(src_dll, &dst_main, "tdjson.dll")?;
    copied += 1;

    if let Some(src_dir) = src_dll.parent() {
        for dep in [
            "libcrypto-3-x64.dll",
            "libssl-3-x64.dll",
            "libcrypto-1_1-x64.dll",
            "libssl-1_1-x64.dll",
            "z.dll",
            "zlib1.dll",
            "zlib.dll",
        ] {
            let dep_src = src_dir.join(dep);
            if dep_src.is_file() {
                let dep_dst = dst_dir.join(dep);
                replace_dll_safely(&dep_src, &dep_dst, dep)?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::import_tdjson_bundle;
    use std::fs;

    #[test]
    fn import_tdjson_bundle_validates_filename_replaces_and_copies_siblings() {
        let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join(format!("island_td_import_test_{}", std::process::id()));
        let src_dir = base.join("src");
        let dst_dir = base.join("dst");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&src_dir).unwrap();

        let wrong = src_dir.join("other.dll");
        fs::write(&wrong, b"x").unwrap();
        assert!(import_tdjson_bundle(&wrong, &dst_dir).is_err());

        let main_dll = src_dir.join("tdjson.dll");
        let crypto_dll = src_dir.join("libcrypto-3-x64.dll");
        let z_dll = src_dir.join("z.dll");
        fs::write(&main_dll, b"td-v1").unwrap();
        fs::write(&crypto_dll, b"cr-v1").unwrap();
        fs::write(&z_dll, b"z-v1").unwrap();

        let count = import_tdjson_bundle(&main_dll, &dst_dir).unwrap();
        assert_eq!(count, 3);
        assert_eq!(fs::read(dst_dir.join("tdjson.dll")).unwrap(), b"td-v1");

        // Re-importing over existing DLLs rotates old files to *.dll.old and writes v2 cleanly
        fs::write(&main_dll, b"td-v2").unwrap();
        let count2 = import_tdjson_bundle(&main_dll, &dst_dir).unwrap();
        assert_eq!(count2, 3);
        assert_eq!(fs::read(dst_dir.join("tdjson.dll")).unwrap(), b"td-v2");
        assert!(dst_dir.join("tdjson.dll.old").is_file());

        // Importing from dst_dir onto itself is a safe no-op
        let count_same = import_tdjson_bundle(&dst_dir.join("tdjson.dll"), &dst_dir).unwrap();
        assert_eq!(count_same, 3);

        let _ = fs::remove_dir_all(&base);
    }
}
