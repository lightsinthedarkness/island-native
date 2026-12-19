//! Named Pipe client for optional `IslandNativeSvc` + hardened opt-in script launcher.

use crate::services::services_mgr::query_island_svc_status_and_pid;
use crate::system::to_wide;
use island_core::ops_opt::{
    SvcRequest, SvcResponse, MAX_IPC_FRAME_BYTES, SVC_PIPE_NAME, SVC_PROTOCOL_VERSION,
};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_NONE, OPEN_EXISTING,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
const PIPE_CLIENT_RIGHTS: u32 = 0x0012_019B; // READ|WRITE|ATTRS|SYNCHRONIZE (no FILE_CREATE_PIPE_INSTANCE)
const SQOS_IDENTIFICATION: u32 = 0x0010_0000 | 0x0001_0000; // SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PIPE_IO_TIMEOUT_MS: u32 = 2500;

struct EventGuard(HANDLE);
impl Drop for EventGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

unsafe fn write_all_overlapped(pipe: HANDLE, mut data: &[u8], ev: HANDLE) -> Result<(), String> {
    while !data.is_empty() {
        let mut ov = OVERLAPPED {
            hEvent: ev,
            ..Default::default()
        };
        let mut written = 0u32;
        let ok = WriteFile(pipe, Some(data), Some(&mut written), Some(&mut ov));
        if let Err(_) = ok {
            if GetLastError() != ERROR_IO_PENDING {
                return Err("Gagal menulis ke pipe IslandNativeSvc".into());
            }
            if WaitForSingleObject(ev, PIPE_IO_TIMEOUT_MS) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(pipe, Some(&ov));
                return Err("Timeout menulis ke pipe IslandNativeSvc".into());
            }
            if GetOverlappedResult(pipe, &ov, &mut written, false).is_err() {
                return Err("WriteFile overlapped gagal".into());
            }
        }
        if written == 0 {
            return Err("Pipe tertutup saat menulis".into());
        }
        data = &data[written as usize..];
    }
    Ok(())
}

unsafe fn read_line_overlapped(pipe: HANDLE, ev: HANDLE) -> Result<Vec<u8>, String> {
    let mut buf = [0u8; 4096];
    let mut total = Vec::new();
    loop {
        let mut ov = OVERLAPPED {
            hEvent: ev,
            ..Default::default()
        };
        let mut read = 0u32;
        let ok = ReadFile(pipe, Some(&mut buf), Some(&mut read), Some(&mut ov));
        if let Err(_) = ok {
            if GetLastError() != ERROR_IO_PENDING {
                break;
            }
            if WaitForSingleObject(ev, PIPE_IO_TIMEOUT_MS) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(pipe, Some(&ov));
                return Err("Timeout membaca respons IslandNativeSvc".into());
            }
            if GetOverlappedResult(pipe, &ov, &mut read, false).is_err() {
                break;
            }
        }
        if read == 0 {
            break;
        }
        if total.len().saturating_add(read as usize) > 4 * 1024 * 1024 {
            return Err("Respons service terlalu besar".into());
        }
        total.extend_from_slice(&buf[..read as usize]);
        if total.contains(&b'\n') {
            break;
        }
    }
    Ok(total)
}

/// Send one versioned whitelist JSON-line request to `IslandNativeSvc`,
/// verifying server PID matches SCM and enforcing bounded overlapped I/O timeouts.
pub fn call_island_svc(req: &SvcRequest) -> Result<SvcResponse, String> {
    let (_inst, running, expected_pid) = query_island_svc_status_and_pid();
    if !running || expected_pid <= 4 {
        return Err("IslandNativeSvc tidak berjalan atau belum terpasang".into());
    }
    let mut payload = serde_json::to_string(req).map_err(|e| format!("Serialize gagal: {e}"))?;
    payload.push('\n');
    if payload.len() > MAX_IPC_FRAME_BYTES {
        return Err("Request melebihi batas 16 KiB".into());
    }
    let wname = to_wide(SVC_PIPE_NAME);
    unsafe {
        let _ = WaitNamedPipeW(PCWSTR(wname.as_ptr()), 1200);
        let pipe = CreateFileW(
            PCWSTR(wname.as_ptr()),
            PIPE_CLIENT_RIGHTS,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(FILE_FLAG_OVERLAPPED.0 | SQOS_IDENTIFICATION),
            None,
        )
        .map_err(|_| "Gagal membuka pipe IslandNativeSvc".to_string())?;

        let mut server_pid = 0u32;
        if GetNamedPipeServerProcessId(pipe, &mut server_pid).is_err()
            || server_pid != expected_pid
        {
            let _ = CloseHandle(pipe);
            return Err("Verifikasi PID server pipe gagal (kemungkinan pipe spoof)".into());
        }

        let ev_raw = CreateEventW(None, true, false, None)
            .map_err(|_| {
                let _ = CloseHandle(pipe);
                "CreateEventW gagal".to_string()
            })?;
        let _ev_guard = EventGuard(ev_raw);

        let io_res = (|| -> Result<Vec<u8>, String> {
            write_all_overlapped(pipe, payload.as_bytes(), ev_raw)?;
            read_line_overlapped(pipe, ev_raw)
        })();
        let _ = CloseHandle(pipe);

        let total = io_res?;
        let line = std::str::from_utf8(&total)
            .map_err(|_| "Respons service bukan UTF-8 valid".to_string())?
            .trim();
        serde_json::from_str::<SvcResponse>(line)
            .map_err(|e| format!("Format respons service tidak valid: {e}"))
    }
}

pub fn ping_island_svc() -> Option<(u32, bool)> {
    match call_island_svc(&SvcRequest::Ping {
        version: SVC_PROTOCOL_VERSION,
    }) {
        Ok(SvcResponse::Pong { version, elevated }) => Some((version, elevated)),
        _ => None,
    }
}

/// Resolve installer/uninstaller ONLY relative to `current_exe()` (never CWD or `%LOCALAPPDATA%` fallback).
fn locate_svc_script(file_name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let candidates = [
        dir.join(file_name),
        dir.parent()?.join("scripts").join(file_name),
        dir.parent()?.parent()?.join("scripts").join(file_name),
    ];
    for c in candidates {
        let Ok(meta) = std::fs::symlink_metadata(&c) else {
            continue;
        };
        if !meta.is_file() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            continue;
        }
        let s = c.to_string_lossy();
        if s.contains('"') || s.contains('\n') || s.contains('\r') || s.ends_with('\\') {
            continue;
        }
        return Some(c);
    }
    None
}

pub fn launch_svc_script(install: bool) -> Result<(), String> {
    let fname = if install {
        "install-svc.ps1"
    } else {
        "uninstall-svc.ps1"
    };
    let script = locate_svc_script(fname)
        .ok_or_else(|| format!("Script {fname} tidak ditemukan di lokasi tepercaya dekat executable"))?;
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let ps_exe = PathBuf::from(windir)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    if !ps_exe.is_file() {
        return Err("Windows PowerShell tidak ditemukan".into());
    }
    let script_str = script.to_string_lossy().into_owned();
    Command::new(ps_exe)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &script_str])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Gagal meluncurkan {fname}: {e}"))
}
