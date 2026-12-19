//! Hardened privileged Windows handlers executed by `IslandNativeSvc` strictly after whitelist validation.

use crate::acl::to_wide;
use island_core::ops_opt::{
    classify_service_risk, classify_startup_risk, display_proc_stem, extract_service_executable_path,
    is_protected_process_name, validate_run_value_name, validate_service_name, validate_task_path,
    validate_tcp_close, RiskLevel, ServiceAction, ServiceItem, ServiceRunState, ServiceStartType,
    StartupSource, TrimReport,
};
use std::collections::HashSet;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, NO_ERROR,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_CREATE_KEY_DISPOSITION,
    REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
use windows::Win32::System::Services::{
    ChangeServiceConfigW, CloseServiceHandle, ControlService, EnumServicesStatusExW,
    OpenSCManagerW, OpenServiceW, QueryServiceConfigW, QueryServiceStatus, StartServiceW,
    ENUM_SERVICE_STATUS_PROCESSW, QUERY_SERVICE_CONFIGW, SC_ENUM_PROCESS_INFO, SC_HANDLE,
    SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG,
    SERVICE_CONTROL_STOP, SERVICE_DEMAND_START, SERVICE_DISABLED, SERVICE_FILE_SYSTEM_DRIVER,
    SERVICE_KERNEL_DRIVER, SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_START_PENDING, SERVICE_STATE_ALL, SERVICE_STATUS,
    SERVICE_STOP, SERVICE_STOPPED, SERVICE_STOP_PENDING, SERVICE_WIN32,
};
use windows::Win32::System::SystemInformation::{
    GetSystemDirectoryW, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HKLM_RUN_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const HKLM_WOW64_RUN_PATH: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const HKLM_DISABLED_PATH: &str = r"SOFTWARE\IslandNative\DisabledRun";
const HKLM_DISABLED32_PATH: &str = r"SOFTWARE\IslandNative\DisabledRun32";

pub fn is_current_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

unsafe fn pwstr_lossy_bounded(ptr: *const u16, base: usize, end: usize) -> String {
    let addr = ptr as usize;
    if ptr.is_null() || addr < base || addr >= end || (addr % 2) != 0 {
        return String::new();
    }
    let max_u16 = ((end - addr) / 2).min(1024);
    let mut len = 0usize;
    while len < max_u16 && *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

fn query_image_name_from_handle(hproc: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(hproc, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .is_ok()
    };
    if ok && len > 0 {
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = display_proc_stem(&full);
        if stem.is_empty() { None } else { Some(stem) }
    } else {
        None
    }
}

fn resolve_service_path_for_risk(binary_path: &str) -> String {
    let exe = extract_service_executable_path(binary_path);
    if exe.is_empty() {
        return String::new();
    }
    let w_short = to_wide(exe);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetLongPathNameW(PCWSTR(w_short.as_ptr()), Some(&mut buf)) };
    if n > 0 && (n as usize) < buf.len() {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        exe.to_string()
    }
}

fn map_service_state(raw: u32) -> ServiceRunState {
    if raw == SERVICE_RUNNING.0 {
        ServiceRunState::Running
    } else if raw == SERVICE_STOPPED.0 {
        ServiceRunState::Stopped
    } else if raw == SERVICE_START_PENDING.0 || raw == SERVICE_STOP_PENDING.0 {
        ServiceRunState::Pending
    } else {
        ServiceRunState::Unknown
    }
}

fn map_start_type(raw: u32) -> ServiceStartType {
    if raw == SERVICE_AUTO_START.0 {
        ServiceStartType::Auto
    } else if raw == SERVICE_DEMAND_START.0 {
        ServiceStartType::Manual
    } else if raw == SERVICE_DISABLED.0 {
        ServiceStartType::Disabled
    } else {
        ServiceStartType::Other
    }
}

pub fn list_services() -> Result<Vec<ServiceItem>, String> {
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_ENUMERATE_SERVICE)
            .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
        let mut bytes_needed = 0u32;
        let mut count = 0u32;
        let mut resume = 0u32;
        let _ = EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            None,
            &mut bytes_needed,
            &mut count,
            Some(&mut resume),
            None,
        );
        if bytes_needed == 0 || bytes_needed > 8 * 1024 * 1024 {
            let _ = CloseServiceHandle(scm);
            return Err("Ukuran enumerasi service tidak valid".into());
        }
        let mut buf_words = vec![0u64; (bytes_needed as usize).div_ceil(8)];
        let buf_bytes_len = buf_words.len() * 8;
        let buf_slice =
            std::slice::from_raw_parts_mut(buf_words.as_mut_ptr() as *mut u8, buf_bytes_len);
        resume = 0;
        if EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(buf_slice),
            &mut bytes_needed,
            &mut count,
            Some(&mut resume),
            None,
        )
        .is_err()
        {
            let _ = CloseServiceHandle(scm);
            return Err("EnumServicesStatusExW gagal".into());
        }
        let row_sz = std::mem::size_of::<ENUM_SERVICE_STATUS_PROCESSW>();
        let take = (count as usize).min(buf_bytes_len / row_sz);
        let enum_base = buf_words.as_ptr() as usize;
        let enum_end = enum_base + buf_bytes_len;
        let rows = std::slice::from_raw_parts(
            buf_words.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
            take,
        );
        let mut items = Vec::with_capacity(take);
        let mut cfg_words = vec![0u64; 1024];
        let cfg_bytes_len = cfg_words.len() * 8;
        for row in rows {
            let name = pwstr_lossy_bounded(row.lpServiceName.0, enum_base, enum_end);
            let display_name = pwstr_lossy_bounded(row.lpDisplayName.0, enum_base, enum_end);
            let mut start_type = ServiceStartType::Other;
            let mut binary_path = String::new();
            let wname = to_wide(&name);
            if let Ok(hsvc) = OpenServiceW(scm, PCWSTR(wname.as_ptr()), SERVICE_QUERY_CONFIG) {
                let mut needed = 0u32;
                if QueryServiceConfigW(
                    hsvc,
                    Some(cfg_words.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
                    cfg_bytes_len as u32,
                    &mut needed,
                )
                .is_ok()
                    && cfg_bytes_len >= std::mem::size_of::<QUERY_SERVICE_CONFIGW>()
                {
                    let cfg_base = cfg_words.as_ptr() as usize;
                    let cfg_end = cfg_base + (needed as usize).min(cfg_bytes_len);
                    let cfg = &*(cfg_words.as_ptr() as *const QUERY_SERVICE_CONFIGW);
                    start_type = map_start_type(cfg.dwStartType.0);
                    binary_path = pwstr_lossy_bounded(cfg.lpBinaryPathName.0, cfg_base, cfg_end);
                }
                let _ = CloseServiceHandle(hsvc);
            }
            let resolved_path = resolve_service_path_for_risk(&binary_path);
            let risk = classify_service_risk(&name, &resolved_path);
            items.push(ServiceItem {
                name,
                display_name,
                state: map_service_state(row.ServiceStatusProcess.dwCurrentState.0),
                start_type,
                pid: row.ServiceStatusProcess.dwProcessId,
                risk,
            });
        }
        let _ = CloseServiceHandle(scm);
        items.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        Ok(items)
    }
}

/// Open service handle ONCE with `SERVICE_QUERY_CONFIG | action_rights` and validate on that same handle (zero TOCTOU).
fn open_and_verify_mutable_service(scm: SC_HANDLE, name: &str, rights: u32) -> Result<SC_HANDLE, String> {
    validate_service_name(name).map_err(String::from)?;
    unsafe {
        let wname = to_wide(name);
        let hsvc = OpenServiceW(scm, PCWSTR(wname.as_ptr()), SERVICE_QUERY_CONFIG | rights)
            .map_err(|e| format!("OpenServiceW failed: {e}"))?;
        let mut cfg_words = vec![0u64; 1024];
        let cfg_bytes_len = cfg_words.len() * 8;
        let mut needed = 0u32;
        if QueryServiceConfigW(
            hsvc,
            Some(cfg_words.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
            cfg_bytes_len as u32,
            &mut needed,
        )
        .is_err()
            || cfg_bytes_len < std::mem::size_of::<QUERY_SERVICE_CONFIGW>()
        {
            let _ = CloseServiceHandle(hsvc);
            return Err("Gagal memverifikasi konfigurasi service (fail-closed)".into());
        }
        let cfg_base = cfg_words.as_ptr() as usize;
        let cfg_end = cfg_base + (needed as usize).min(cfg_bytes_len);
        let cfg = &*(cfg_words.as_ptr() as *const QUERY_SERVICE_CONFIGW);
        let svc_ty = cfg.dwServiceType.0;
        if (svc_ty & (SERVICE_KERNEL_DRIVER.0 | SERVICE_FILE_SYSTEM_DRIVER.0)) != 0 {
            let _ = CloseServiceHandle(hsvc);
            return Err("Service kernel/filesystem driver ditolak".into());
        }
        let bin_path = pwstr_lossy_bounded(cfg.lpBinaryPathName.0, cfg_base, cfg_end);
        let resolved_path = resolve_service_path_for_risk(&bin_path);
        if classify_service_risk(name, &resolved_path) == RiskLevel::Blocked {
            let _ = CloseServiceHandle(hsvc);
            return Err("Service sistem kritis ditolak".into());
        }
        Ok(hsvc)
    }
}

pub fn set_service_state(name: &str, action: ServiceAction) -> Result<String, String> {
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
            .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
        let hsvc = match open_and_verify_mutable_service(
            scm,
            name,
            SERVICE_START | SERVICE_STOP | SERVICE_QUERY_STATUS,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = CloseServiceHandle(scm);
                return Err(e);
            }
        };
        let mut status = SERVICE_STATUS::default();
        let res = match action {
            ServiceAction::Start => StartServiceW(hsvc, None)
                .map(|_| format!("{name} started"))
                .map_err(|e| format!("StartServiceW failed: {e}")),
            ServiceAction::Stop => ControlService(hsvc, SERVICE_CONTROL_STOP, &mut status)
                .map(|_| format!("{name} stopped"))
                .map_err(|e| format!("ControlService(STOP) failed: {e}")),
            ServiceAction::Restart => {
                if let Err(e) = ControlService(hsvc, SERVICE_CONTROL_STOP, &mut status) {
                    let _ = CloseServiceHandle(hsvc);
                    let _ = CloseServiceHandle(scm);
                    return Err(format!("ControlService(STOP) failed: {e}"));
                }
                let deadline = Instant::now() + Duration::from_secs(5);
                while Instant::now() < deadline {
                    if QueryServiceStatus(hsvc, &mut status).is_ok()
                        && status.dwCurrentState == SERVICE_STOPPED
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
                StartServiceW(hsvc, None)
                    .map(|_| format!("{name} restarted"))
                    .map_err(|e| format!("StartServiceW restart failed: {e}"))
            }
        };
        let _ = CloseServiceHandle(hsvc);
        let _ = CloseServiceHandle(scm);
        res
    }
}

pub fn set_service_start_type(name: &str, start_type: ServiceStartType) -> Result<String, String> {
    let win_ty = match start_type {
        ServiceStartType::Auto => SERVICE_AUTO_START,
        ServiceStartType::Manual => SERVICE_DEMAND_START,
        ServiceStartType::Disabled => SERVICE_DISABLED,
        ServiceStartType::Other => return Err("Tipe startup tidak valid".into()),
    };
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
            .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
        let hsvc = match open_and_verify_mutable_service(scm, name, SERVICE_CHANGE_CONFIG) {
            Ok(h) => h,
            Err(e) => {
                let _ = CloseServiceHandle(scm);
                return Err(e);
            }
        };
        let res = ChangeServiceConfigW(
            hsvc,
            windows::Win32::System::Services::ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
            win_ty,
            windows::Win32::System::Services::SERVICE_ERROR(SERVICE_NO_CHANGE),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .map(|_| format!("{name} start_type={start_type:?}"))
        .map_err(|e| format!("ChangeServiceConfigW failed: {e}"));
        let _ = CloseServiceHandle(hsvc);
        let _ = CloseServiceHandle(scm);
        res
    }
}

pub fn set_hklm_run_enabled(value_name: &str, hive_64: bool, enabled: bool) -> Result<String, String> {
    validate_run_value_name(value_name).map_err(String::from)?;
    let (active_sub, disabled_sub, src_kind) = if hive_64 {
        (HKLM_RUN_PATH, HKLM_DISABLED_PATH, StartupSource::HklmRun)
    } else {
        (HKLM_WOW64_RUN_PATH, HKLM_DISABLED32_PATH, StartupSource::HklmWow64Run)
    };
    let (src_sub, dst_sub) = if enabled {
        (disabled_sub, active_sub)
    } else {
        (active_sub, disabled_sub)
    };
    unsafe {
        let mut hsrc = HKEY::default();
        let wsrc = to_wide(src_sub);
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(wsrc.as_ptr()),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut hsrc,
        ) != ERROR_SUCCESS
        {
            return Err("Subkey HKLM sumber tidak ditemukan".to_string());
        }
        let wname = to_wide(value_name);
        let mut ty = REG_VALUE_TYPE(0);
        let mut len = 0u32;
        if RegQueryValueExW(hsrc, PCWSTR(wname.as_ptr()), None, Some(&mut ty), None, Some(&mut len))
            != ERROR_SUCCESS
            || len == 0
            || len > 16 * 1024
            || (ty != REG_SZ && ty != REG_EXPAND_SZ)
        {
            let _ = RegCloseKey(hsrc);
            return Err("Nilai HKLM Run tidak ditemukan atau tipe tidak didukung".into());
        }
        let mut buf = vec![0u8; len as usize];
        if RegQueryValueExW(
            hsrc,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        ) != ERROR_SUCCESS
            || (ty != REG_SZ && ty != REG_EXPAND_SZ)
            || (len as usize) > buf.len()
        {
            let _ = RegCloseKey(hsrc);
            return Err("Gagal membaca nilai HKLM Run".into());
        }
        let words: Vec<u16> = buf[..(len as usize / 2) * 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
        let cmd_str = String::from_utf16_lossy(&words[..end]);
        if classify_startup_risk(src_kind, value_name, &cmd_str) == RiskLevel::Blocked {
            let _ = RegCloseKey(hsrc);
            return Err("Entri HKLM Run sistem dilindungi".into());
        }
        let mut hdst = HKEY::default();
        let wdst = to_wide(dst_sub);
        let mut disp = REG_CREATE_KEY_DISPOSITION(0);
        if RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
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
            return Err("Gagal membuat subkey HKLM tujuan".into());
        }
        let set_ok = RegSetValueExW(
            hdst,
            PCWSTR(wname.as_ptr()),
            0,
            ty,
            Some(&buf[..len as usize]),
        ) == ERROR_SUCCESS;
        if !set_ok {
            let _ = RegCloseKey(hdst);
            let _ = RegCloseKey(hsrc);
            return Err("Gagal menulis nilai HKLM tujuan".into());
        }
        let del_ok = RegDeleteValueW(hsrc, PCWSTR(wname.as_ptr())) == ERROR_SUCCESS;
        if !del_ok {
            // Compensating rollback so the entry is never left duplicated across both keys
            let _ = RegDeleteValueW(hdst, PCWSTR(wname.as_ptr()));
            let _ = RegCloseKey(hdst);
            let _ = RegCloseKey(hsrc);
            return Err("Gagal menghapus nilai HKLM lama (kompensasi dilakukan)".into());
        }
        let _ = RegCloseKey(hdst);
        let _ = RegCloseKey(hsrc);
        Ok(format!("{value_name} enabled={enabled}"))
    }
}

fn system32_dir() -> PathBuf {
    let mut buf = vec![0u16; 512];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) };
    if n > 0 && (n as usize) < buf.len() {
        PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]))
    } else {
        PathBuf::from(r"C:\Windows\System32")
    }
}

pub fn set_scheduled_task_enabled(task_path: &str, enabled: bool) -> Result<String, String> {
    validate_task_path(task_path).map_err(String::from)?;
    let schtasks = system32_dir().join("schtasks.exe");
    if !schtasks.is_file() {
        return Err("schtasks.exe tidak ditemukan".into());
    }
    let flag = if enabled { "/ENABLE" } else { "/DISABLE" };
    let mut child = Command::new(schtasks)
        .args(["/Change", "/TN", task_path, flag])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Gagal menjalankan schtasks.exe: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                return if st.success() {
                    Ok(format!("{task_path} enabled={enabled}"))
                } else {
                    Err(format!("schtasks gagal (exit {:?})", st.code()))
                };
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("schtasks.exe timeout (dihentikan)".into());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(format!("Gagal menunggu schtasks.exe: {e}")),
        }
    }
}

type EmptyWorkingSetFn = unsafe extern "system" fn(HANDLE) -> i32;

fn resolve_empty_ws() -> Option<EmptyWorkingSetFn> {
    static FN: OnceLock<Option<usize>> = OnceLock::new();
    let addr = (*FN.get_or_init(|| unsafe {
        let k32 = to_wide("kernel32.dll");
        if let Ok(h) = LoadLibraryExW(PCWSTR(k32.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
            if let Some(p) = GetProcAddress(h, PCSTR(b"K32EmptyWorkingSet\0".as_ptr())) {
                return Some(p as usize);
            }
        }
        let ps = to_wide("psapi.dll");
        let h = LoadLibraryExW(PCWSTR(ps.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        Some(GetProcAddress(h, PCSTR(b"EmptyWorkingSet\0".as_ptr()))? as usize)
    }))?;
    Some(unsafe { std::mem::transmute::<usize, EmptyWorkingSetFn>(addr) })
}

fn current_ram_used_bytes() -> u64 {
    unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut mem).is_ok() {
            mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys)
        } else {
            0
        }
    }
}

fn enumerate_pids() -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                out.push(pe.th32ProcessID);
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

pub fn trim_working_sets_elevated(exclude_pids: &[u32]) -> TrimReport {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let Some(empty_ws) = resolve_empty_ws() else {
        return TrimReport {
            timestamp_ms: ts,
            used_elevated: true,
            ..Default::default()
        };
    };
    let before = current_ram_used_bytes();
    let self_pid = std::process::id();
    let mut skip: HashSet<u32> = exclude_pids.iter().copied().collect();
    skip.insert(self_pid);
    let mut trimmed = 0u32;
    let mut skipped = 0u32;

    for pid in enumerate_pids() {
        if pid <= 4 || skip.contains(&pid) {
            skipped = skipped.saturating_add(1);
            continue;
        }
        unsafe {
            if let Ok(h) =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, pid)
            {
                // Verify real image name directly on the opened handle (no PID-reuse TOCTOU!)
                match query_image_name_from_handle(h) {
                    Some(stem) if !is_protected_process_name(&stem) => {
                        if empty_ws(h) != 0 {
                            trimmed = trimmed.saturating_add(1);
                        } else {
                            skipped = skipped.saturating_add(1);
                        }
                    }
                    _ => skipped = skipped.saturating_add(1),
                }
                let _ = CloseHandle(h);
            } else {
                skipped = skipped.saturating_add(1);
            }
        }
    }
    let after = current_ram_used_bytes();
    let freed_mb = ((before.saturating_sub(after) as f64) / (1024.0 * 1024.0)).round() as u32;
    TrimReport {
        timestamp_ms: ts,
        processes_trimmed: trimmed,
        processes_skipped: skipped,
        freed_mb,
        used_elevated: true,
        automatic: false,
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibTcpRowOwnerPid {
    state: u32,
    local_addr: u32,
    local_port: u32,
    remote_addr: u32,
    remote_port: u32,
    owning_pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibTcpRow {
    state: u32,
    local_addr: u32,
    local_port: u32,
    remote_addr: u32,
    remote_port: u32,
}

type GetTcpFn = unsafe extern "system" fn(*mut c_void, *mut u32, i32, u32, u32, u32) -> u32;
type SetTcpFn = unsafe extern "system" fn(*const MibTcpRow) -> u32;

struct IpHlp {
    get_tcp: GetTcpFn,
    set_tcp: SetTcpFn,
}

fn resolve_iphlp() -> Option<&'static IpHlp> {
    static API: OnceLock<Option<IpHlp>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let name = to_wide("iphlpapi.dll");
        let h = LoadLibraryExW(PCWSTR(name.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let gt = GetProcAddress(h, PCSTR(b"GetExtendedTcpTable\0".as_ptr()))?;
        let st = GetProcAddress(h, PCSTR(b"SetTcpEntry\0".as_ptr()))?;
        Some(IpHlp {
            get_tcp: std::mem::transmute::<_, GetTcpFn>(gt),
            set_tcp: std::mem::transmute::<_, SetTcpFn>(st),
        })
    })
    .as_ref()
}

pub fn close_tcp_conn(
    local_ip: &str,
    local_port: u16,
    remote_ip: &str,
    remote_port: u16,
) -> Result<String, String> {
    let (lip, lp, rip, rp) =
        validate_tcp_close(local_ip, local_port, remote_ip, remote_port).map_err(String::from)?;
    let api = resolve_iphlp().ok_or_else(|| "iphlpapi.dll unavailable".to_string())?;

    let lip_u32 = u32::from_ne_bytes(lip);
    let rip_u32 = u32::from_ne_bytes(rip);
    let lp_enc = lp.to_be() as u32;
    let rp_enc = rp.to_be() as u32;

    let self_pid = std::process::id();
    let mut size = 16 * 1024u32;
    let mut buf = vec![0u32; (size as usize).div_ceil(4)];
    let mut owner_pid = None;

    for _ in 0..3 {
        size = (buf.len() * 4) as u32;
        let ret = unsafe { (api.get_tcp)(buf.as_mut_ptr() as *mut c_void, &mut size, 1, 2, 5, 0) };
        if ret == NO_ERROR.0 {
            if buf.len() > 1 {
                let num = buf[0] as usize;
                let row_sz = std::mem::size_of::<MibTcpRowOwnerPid>();
                let avail = (buf.len() * 4).saturating_sub(4) / row_sz;
                let rows = unsafe { (buf.as_ptr() as *const u8).add(4) as *const MibTcpRowOwnerPid };
                for i in 0..num.min(avail) {
                    let r = unsafe { *rows.add(i) };
                    // Only allow closing ESTABLISHED (state == 5) IPv4 TCP connections
                    if r.state == 5
                        && r.local_addr == lip_u32
                        && (r.local_port & 0xFFFF) == lp_enc
                        && r.remote_addr == rip_u32
                        && (r.remote_port & 0xFFFF) == rp_enc
                    {
                        owner_pid = Some(r.owning_pid);
                        break;
                    }
                }
            }
            break;
        }
        if ret != ERROR_INSUFFICIENT_BUFFER.0 && ret != ERROR_MORE_DATA.0 {
            break;
        }
        let next = (size as usize).div_ceil(4).min(1024 * 1024);
        buf.resize(next.max(buf.len() * 2).min(1024 * 1024), 0);
    }

    let Some(pid) = owner_pid else {
        return Err("Koneksi TCP ESTABLISHED tidak ditemukan".into());
    };
    if pid <= 4 || pid == self_pid {
        return Err("Koneksi milik proses sistem/service ditolak".into());
    }
    // Open target PID AFTER table lookup and verify its real image name on the live handle
    let hproc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|_| "Tidak bisa memverifikasi proses pemilik koneksi (fail-closed)".to_string())?;
    let proc_stem = query_image_name_from_handle(hproc);
    unsafe {
        let _ = CloseHandle(hproc);
    }
    let Some(stem) = proc_stem else {
        return Err("Pemilik koneksi tidak teridentifikasi (fail-closed)".into());
    };
    if is_protected_process_name(&stem) {
        return Err("Koneksi milik proses sistem/terlindungi ditolak".into());
    }

    let row = MibTcpRow {
        state: 12, // MIB_TCP_STATE_DELETE_TCB
        local_addr: lip_u32,
        local_port: lp_enc,
        remote_addr: rip_u32,
        remote_port: rp_enc,
    };
    let ret = unsafe { (api.set_tcp)(&row) };
    if ret == NO_ERROR.0 {
        Ok(format!("{local_ip}:{local_port} -> {remote_ip}:{remote_port} closed"))
    } else {
        Err(format!("SetTcpEntry failed ({ret})"))
    }
}
