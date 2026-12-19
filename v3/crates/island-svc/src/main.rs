//! `IslandNativeSvc.exe` — optional privileged Windows Service helper for IslandNative.
//! Single persistent `FILE_FLAG_OVERLAPPED` pipe instance (`nMaxInstances = 1`),
//! canonical SDDL DACL, stop event (no lost-wakeup hang), and per-connection I/O deadlines.

mod acl;
mod handlers;
mod protocol;

use acl::{
    build_pipe_sddl, create_security_descriptor_from_sddl, free_security_descriptor,
    read_authorized_sid_from_hklm, to_wide, verify_pipe_client,
};
use island_core::ops_opt::{
    SvcResponse, MAX_IPC_FRAME_BYTES, SVC_PIPE_NAME, SVC_PROTOCOL_VERSION, SVC_SERVICE_NAME,
};
use protocol::dispatch_raw_frame;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, NO_ERROR,
    WAIT_OBJECT_0,
};
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::Storage::FileSystem::{
    ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
    SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP,
    SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS, SERVICE_STATUS_HANDLE,
    SERVICE_STOPPED, SERVICE_STOP_PENDING, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS,
};
use windows::Win32::System::Threading::{
    CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects,
};

static STOP_FLAG: AtomicBool = AtomicBool::new(false);
static STATUS_HANDLE: OnceLock<isize> = OnceLock::new();
static STOP_EVENT: OnceLock<isize> = OnceLock::new();

const IO_DEADLINE_MS: u64 = 2500;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--console-selftest") {
        run_console_selftest();
        return;
    }
    if args.iter().any(|a| a == "--service") {
        let mut svc_name = to_wide(SVC_SERVICE_NAME);
        let table = [
            SERVICE_TABLE_ENTRYW {
                lpServiceName: PWSTR(svc_name.as_mut_ptr()),
                lpServiceProc: Some(service_main),
            },
            SERVICE_TABLE_ENTRYW::default(),
        ];
        unsafe {
            let _ = StartServiceCtrlDispatcherW(table.as_ptr());
        }
        return;
    }
    eprintln!(
        "{SVC_SERVICE_NAME} (protocol v{SVC_PROTOCOL_VERSION}). Run with --service (SCM) or --console-selftest."
    );
}

fn run_console_selftest() {
    let sample_sid = "S-1-5-21-1000-2000-3000-1001";
    let sddl = build_pipe_sddl(sample_sid).expect("SDDL build");
    let sd = create_security_descriptor_from_sddl(&sddl).expect("SD convert");
    free_security_descriptor(sd);
    let pong = dispatch_raw_frame(br#"{"op":"ping","version":1}"#, std::process::id());
    let blocked = dispatch_raw_frame(
        br#"{"op":"set_service_state","version":1,"name":"RpcSs","action":"stop"}"#,
        std::process::id(),
    );
    println!(
        "selftest ok: sddl_valid=true pong={} blocked_rejected={}",
        matches!(pong, SvcResponse::Pong { .. }),
        matches!(blocked, SvcResponse::Err { .. })
    );
}

fn set_status(state: u32, controls: u32) {
    let Some(&raw_h) = STATUS_HANDLE.get() else {
        return;
    };
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: windows::Win32::System::Services::SERVICE_STATUS_CURRENT_STATE(state),
        dwControlsAccepted: controls,
        dwWin32ExitCode: NO_ERROR.0,
        ..Default::default()
    };
    unsafe {
        let _ = SetServiceStatus(SERVICE_STATUS_HANDLE(raw_h as *mut c_void), &status);
    }
}

unsafe extern "system" fn service_ctrl_handler(
    ctrl: u32,
    _event_type: u32,
    _event_data: *mut c_void,
    _ctx: *mut c_void,
) -> u32 {
    if ctrl == SERVICE_CONTROL_STOP || ctrl == SERVICE_CONTROL_SHUTDOWN {
        STOP_FLAG.store(true, Ordering::SeqCst);
        set_status(SERVICE_STOP_PENDING.0, 0);
        if let Some(&ev_raw) = STOP_EVENT.get() {
            let _ = SetEvent(HANDLE(ev_raw as *mut c_void));
        }
    }
    NO_ERROR.0
}

unsafe extern "system" fn service_main(_argc: u32, _argv: *mut PWSTR) {
    let wname = to_wide(SVC_SERVICE_NAME);
    if let Ok(h) = RegisterServiceCtrlHandlerExW(
        PCWSTR(wname.as_ptr()),
        Some(service_ctrl_handler),
        None,
    ) {
        let _ = STATUS_HANDLE.set(h.0 as isize);
    }
    set_status(SERVICE_START_PENDING.0, 0);

    let Ok(stop_ev) = CreateEventW(None, true, false, None) else {
        set_status(SERVICE_STOPPED.0, 0);
        return;
    };
    let _ = STOP_EVENT.set(stop_ev.0 as isize);

    let Some(authorized_sid) = read_authorized_sid_from_hklm() else {
        let _ = CloseHandle(stop_ev);
        set_status(SERVICE_STOPPED.0, 0);
        return;
    };
    let Ok(sddl) = build_pipe_sddl(&authorized_sid) else {
        let _ = CloseHandle(stop_ev);
        set_status(SERVICE_STOPPED.0, 0);
        return;
    };
    let Ok(sd) = create_security_descriptor_from_sddl(&sddl) else {
        let _ = CloseHandle(stop_ev);
        set_status(SERVICE_STOPPED.0, 0);
        return;
    };

    set_status(
        SERVICE_RUNNING.0,
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
    );

    pipe_server_loop(&authorized_sid, sd, stop_ev);

    free_security_descriptor(sd);
    let _ = CloseHandle(stop_ev);
    set_status(SERVICE_STOPPED.0, 0);
}

fn wait_io_or_stop(io_ev: HANDLE, stop_ev: HANDLE, timeout_ms: u32) -> Option<bool> {
    let handles = [stop_ev, io_ev];
    let res = unsafe { WaitForMultipleObjects(&handles, false, timeout_ms) };
    if res == WAIT_OBJECT_0 {
        Some(false) // stop requested
    } else if res.0 == WAIT_OBJECT_0.0 + 1 {
        Some(true) // io ready
    } else {
        None // timeout / error
    }
}

fn pipe_server_loop(
    authorized_sid: &str,
    sd: windows::Win32::Security::PSECURITY_DESCRIPTOR,
    stop_ev: HANDLE,
) {
    let wname = to_wide(SVC_PIPE_NAME);
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };

    let Ok(io_ev) = (unsafe { CreateEventW(None, true, false, None) }) else {
        return;
    };

    // Create the sole pipe instance with FILE_FLAG_FIRST_PIPE_INSTANCE and reuse it continuously
    // across DisconnectNamedPipe / ConnectNamedPipe so no zero-instance squat window exists.
    let mut pipe = HANDLE::default();
    while !STOP_FLAG.load(Ordering::SeqCst) {
        let created = unsafe {
            CreateNamedPipeW(
                PCWSTR(wname.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                MAX_IPC_FRAME_BYTES as u32,
                MAX_IPC_FRAME_BYTES as u32,
                2500,
                Some(&sa),
            )
        };
        if !created.is_invalid() {
            pipe = created;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if pipe.is_invalid() || pipe.0.is_null() {
        unsafe {
            let _ = CloseHandle(io_ev);
        }
        return;
    }

    while !STOP_FLAG.load(Ordering::SeqCst) {
        unsafe {
            let _ = ResetEvent(io_ev);
        }
        let mut ov = OVERLAPPED {
            hEvent: io_ev,
            ..Default::default()
        };
        let connected = unsafe {
            match ConnectNamedPipe(pipe, Some(&mut ov)) {
                Ok(()) => true,
                Err(_) => {
                    let err = GetLastError();
                    if err == ERROR_PIPE_CONNECTED {
                        true
                    } else if err == ERROR_IO_PENDING {
                        match wait_io_or_stop(io_ev, stop_ev, u32::MAX) {
                            Some(true) => {
                                let mut dummy = 0u32;
                                GetOverlappedResult(pipe, &ov, &mut dummy, false).is_ok()
                            }
                            _ => {
                                let _ = CancelIoEx(pipe, Some(&ov));
                                false
                            }
                        }
                    } else {
                        false
                    }
                }
            }
        };

        if connected && !STOP_FLAG.load(Ordering::SeqCst) {
            handle_connection_overlapped(pipe, authorized_sid, io_ev, stop_ev);
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
            }
        }
    }

    unsafe {
        let _ = CloseHandle(pipe);
        let _ = CloseHandle(io_ev);
    }
}

unsafe fn read_chunk_timeout(
    pipe: HANDLE,
    buf: &mut [u8],
    io_ev: HANDLE,
    stop_ev: HANDLE,
    deadline: Instant,
) -> Option<usize> {
    let rem_ms = deadline
        .saturating_duration_since(Instant::now())
        .as_millis()
        .min(IO_DEADLINE_MS as u128) as u32;
    if rem_ms == 0 {
        return None;
    }
    let _ = ResetEvent(io_ev);
    let mut ov = OVERLAPPED {
        hEvent: io_ev,
        ..Default::default()
    };
    let mut read = 0u32;
    match ReadFile(pipe, Some(buf), Some(&mut read), Some(&mut ov)) {
        Ok(()) => Some(read as usize),
        Err(_) => {
            if GetLastError() != ERROR_IO_PENDING {
                return None;
            }
            match wait_io_or_stop(io_ev, stop_ev, rem_ms) {
                Some(true) => {
                    if GetOverlappedResult(pipe, &ov, &mut read, false).is_ok() {
                        Some(read as usize)
                    } else {
                        None
                    }
                }
                _ => {
                    let _ = CancelIoEx(pipe, Some(&ov));
                    None
                }
            }
        }
    }
}

unsafe fn write_all_timeout(
    pipe: HANDLE,
    mut data: &[u8],
    io_ev: HANDLE,
    stop_ev: HANDLE,
    deadline: Instant,
) {
    while !data.is_empty() {
        let rem_ms = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(IO_DEADLINE_MS as u128) as u32;
        if rem_ms == 0 {
            return;
        }
        let _ = ResetEvent(io_ev);
        let mut ov = OVERLAPPED {
            hEvent: io_ev,
            ..Default::default()
        };
        let mut written = 0u32;
        match WriteFile(pipe, Some(data), Some(&mut written), Some(&mut ov)) {
            Ok(()) => {}
            Err(_) => {
                if GetLastError() != ERROR_IO_PENDING {
                    return;
                }
                match wait_io_or_stop(io_ev, stop_ev, rem_ms) {
                    Some(true) => {
                        if GetOverlappedResult(pipe, &ov, &mut written, false).is_err() {
                            return;
                        }
                    }
                    _ => {
                        let _ = CancelIoEx(pipe, Some(&ov));
                        return;
                    }
                }
            }
        }
        if written == 0 {
            return;
        }
        data = &data[written as usize..];
    }
}

fn handle_connection_overlapped(pipe: HANDLE, authorized_sid: &str, io_ev: HANDLE, stop_ev: HANDLE) {
    let deadline = Instant::now() + Duration::from_millis(IO_DEADLINE_MS);
    let mut total = Vec::with_capacity(512);
    let mut first_byte = [0u8; 1];

    // 1. Read 1 byte first (required by Windows before ImpersonateNamedPipeClient)
    let Some(n0) = (unsafe { read_chunk_timeout(pipe, &mut first_byte, io_ev, stop_ev, deadline) }) else {
        return;
    };
    if n0 == 0 {
        return;
    }

    // 2. Authenticate caller BEFORE buffering up to 16 KiB!
    let client_pid = match verify_pipe_client(pipe, authorized_sid) {
        Ok(pid) => pid,
        Err(code) => {
            let err = SvcResponse::Err {
                code: code.into(),
                message: "Akses pipe ditolak".into(),
            };
            if let Ok(mut json) = serde_json::to_string(&err) {
                json.push('\n');
                unsafe { write_all_timeout(pipe, json.as_bytes(), io_ev, stop_ev, deadline) };
            }
            return;
        }
    };

    total.push(first_byte[0]);
    let mut read_too_large = false;
    let mut buf = [0u8; 2048];
    if first_byte[0] != b'\n' {
        loop {
            let Some(n) = (unsafe { read_chunk_timeout(pipe, &mut buf, io_ev, stop_ev, deadline) }) else {
                return;
            };
            if n == 0 {
                break;
            }
            if total.len().saturating_add(n) > MAX_IPC_FRAME_BYTES {
                read_too_large = true;
                break;
            }
            total.extend_from_slice(&buf[..n]);
            if total.contains(&b'\n') {
                break;
            }
        }
    }

    let resp = if read_too_large {
        SvcResponse::Err {
            code: "frame_too_large".into(),
            message: "Ukuran request melewati batas 16 KiB".into(),
        }
    } else {
        dispatch_raw_frame(&total, client_pid)
    };

    if let Ok(mut json) = serde_json::to_string(&resp) {
        json.push('\n');
        unsafe { write_all_timeout(pipe, json.as_bytes(), io_ev, stop_ev, deadline) };
        // Wait briefly (stop_ev-aware, bounded) for the client to drain the response and close its handle.
        // Unlike blocking FlushFileBuffers, this cannot hang SCM shutdown on a stalled client.
        let drain_deadline = Instant::now() + Duration::from_millis(500);
        let mut drain_buf = [0u8; 64];
        while !STOP_FLAG.load(Ordering::SeqCst) {
            match unsafe { read_chunk_timeout(pipe, &mut drain_buf, io_ev, stop_ev, drain_deadline) } {
                Some(n) if n > 0 => continue,
                _ => break,
            }
        }
    }
}
