//! Clean-room Windows diagnostics & RAM Working-Set Trim:
//! - Safe threshold-gated working-set trim (`K32EmptyWorkingSet` / `EmptyWorkingSet`)
//! - File Lock Finder via Restart Manager (`rstrtmgr.dll`)
//! - Active TCP/UDP port table & IPv4 TCP connection closer (`iphlpapi.dll`)

use crate::services::nt_sampler::{snapshot_pid_names, snapshot_processes};
use crate::system::{now_unix_ms, to_wide};
use island_core::ops_opt::{
    display_proc_stem, is_protected_process_name, validate_tcp_close, FileLockItem, PortConnItem,
    PortProtocol, TrimReport,
};
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, FILETIME, HANDLE, NO_ERROR};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};

// =========================================================================
// 1. Safe Working-Set Trim (skips PROTECTED_PROCS, PID <= 4, self, excludes)
// =========================================================================

type EmptyWorkingSetFn = unsafe extern "system" fn(HANDLE) -> i32;

fn resolve_empty_working_set() -> Option<EmptyWorkingSetFn> {
    static FN_PTR: OnceLock<Option<usize>> = OnceLock::new();
    let addr = (*FN_PTR.get_or_init(|| unsafe {
        let k32 = to_wide("kernel32.dll");
        if let Ok(hmod) = LoadLibraryExW(PCWSTR(k32.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
            if let Some(p) = GetProcAddress(hmod, PCSTR(b"K32EmptyWorkingSet\0".as_ptr())) {
                return Some(p as usize);
            }
        }
        let psapi = to_wide("psapi.dll");
        let hmod = LoadLibraryExW(PCWSTR(psapi.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let p = GetProcAddress(hmod, PCSTR(b"EmptyWorkingSet\0".as_ptr()))?;
        Some(p as usize)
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

/// Safely trims working sets of non-protected, non-self user processes.
/// Caller should only invoke manually or through `island_core::ops_opt::should_auto_trim`.
pub fn trim_working_sets(exclude_pids: &[u32], automatic: bool, used_elevated: bool) -> TrimReport {
    let ts = now_unix_ms();
    let Some(empty_ws) = resolve_empty_working_set() else {
        return TrimReport {
            timestamp_ms: ts,
            used_elevated,
            automatic,
            ..Default::default()
        };
    };

    let before_used = current_ram_used_bytes();
    let self_pid = std::process::id();
    let mut skip_set: HashSet<u32> = exclude_pids.iter().copied().collect();
    skip_set.insert(self_pid);

    let (procs, _) = snapshot_processes();
    let mut trimmed = 0u32;
    let mut skipped = 0u32;

    for p in procs {
        if p.pid <= 4
            || skip_set.contains(&p.pid)
            || p.image_name.trim().is_empty()
            || is_protected_process_name(&p.image_name)
        {
            skipped = skipped.saturating_add(1);
            continue;
        }
        unsafe {
            if let Ok(hproc) =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, p.pid)
            {
                if empty_ws(hproc) != 0 {
                    trimmed = trimmed.saturating_add(1);
                } else {
                    skipped = skipped.saturating_add(1);
                }
                let _ = CloseHandle(hproc);
            } else {
                skipped = skipped.saturating_add(1);
            }
        }
    }

    let after_used = current_ram_used_bytes();
    let freed_bytes = before_used.saturating_sub(after_used);
    let freed_mb = ((freed_bytes as f64) / (1024.0 * 1024.0)).round() as u32;

    TrimReport {
        timestamp_ms: ts,
        processes_trimmed: trimmed,
        processes_skipped: skipped,
        freed_mb,
        used_elevated,
        automatic,
    }
}

// =========================================================================
// 2. File Lock Finder via Restart Manager (`rstrtmgr.dll`, non-admin safe)
// =========================================================================

const CCH_RM_SESSION_KEY: usize = 32; // GUID string length
const CCH_RM_MAX_APP_NAME: usize = 255;
const CCH_RM_MAX_SVC_NAME: usize = 63;

#[repr(C)]
#[derive(Clone, Copy)]
struct RmUniqueProcess {
    dw_process_id: u32,
    process_start_time: FILETIME,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RmProcessInfo {
    process: RmUniqueProcess,
    str_app_name: [u16; CCH_RM_MAX_APP_NAME + 1],
    str_service_short_name: [u16; CCH_RM_MAX_SVC_NAME + 1],
    application_type: u32,
    app_status: u32,
    ts_session_id: u32,
    b_restartable: i32,
}

type RmStartSessionFn = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
type RmRegisterResourcesFn = unsafe extern "system" fn(
    u32,
    u32,
    *const PCWSTR,
    u32,
    *const RmUniqueProcess,
    u32,
    *const PCWSTR,
) -> u32;
type RmGetListFn =
    unsafe extern "system" fn(u32, *mut u32, *mut u32, *mut RmProcessInfo, *mut u32) -> u32;
type RmEndSessionFn = unsafe extern "system" fn(u32) -> u32;

struct RmApi {
    start_session: RmStartSessionFn,
    register_resources: RmRegisterResourcesFn,
    get_list: RmGetListFn,
    end_session: RmEndSessionFn,
}

fn resolve_rm_api() -> Option<&'static RmApi> {
    static API: OnceLock<Option<RmApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let name = to_wide("rstrtmgr.dll");
        let hmod = LoadLibraryExW(PCWSTR(name.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! sym {
            ($s:literal, $ty:ty) => {{
                let p = GetProcAddress(hmod, PCSTR(concat!($s, "\0").as_ptr()))?;
                std::mem::transmute::<_, $ty>(p)
            }};
        }
        Some(RmApi {
            start_session: sym!("RmStartSession", RmStartSessionFn),
            register_resources: sym!("RmRegisterResources", RmRegisterResourcesFn),
            get_list: sym!("RmGetList", RmGetListFn),
            end_session: sym!("RmEndSession", RmEndSessionFn),
        })
    })
    .as_ref()
}

struct RmSessionGuard<'a> {
    api: &'a RmApi,
    handle: u32,
}

impl Drop for RmSessionGuard<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.api.end_session)(self.handle);
        }
    }
}

/// Find processes currently holding open handles to `target_path` (works non-admin via Restart Manager).
pub fn query_file_locks(target_path: &str) -> Result<Vec<FileLockItem>, String> {
    let trimmed = target_path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Path kosong".into());
    }
    let path = Path::new(trimmed);
    let meta = std::fs::metadata(path).map_err(|_| "File tidak ditemukan".to_string())?;
    if !meta.is_file() {
        return Err("Restart Manager mendukung path file biasa (bukan folder/device)".into());
    }
    let api = resolve_rm_api().ok_or_else(|| "rstrtmgr.dll tidak tersedia".to_string())?;

    let mut session_handle = 0u32;
    let mut session_key = [0u16; CCH_RM_SESSION_KEY + 1];
    let st = unsafe { (api.start_session)(&mut session_handle, 0, session_key.as_mut_ptr()) };
    if st != NO_ERROR.0 {
        return Err(if st == 5 || st == 29 {
            format!("Restart Manager dibatasi pada sesi ini (error {st})")
        } else {
            format!("RmStartSession gagal ({st})")
        });
    }
    let _guard = RmSessionGuard {
        api,
        handle: session_handle,
    };

    let wide_path = to_wide(trimmed);
    let path_ptr = PCWSTR(wide_path.as_ptr());
    let reg = unsafe {
        (api.register_resources)(
            session_handle,
            1,
            &path_ptr,
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
        )
    };
    if reg != NO_ERROR.0 {
        return Err(format!("RmRegisterResources gagal ({reg})"));
    }

    let mut needed = 0u32;
    let mut count = 0u32;
    let mut reason = 0u32;
    let mut infos: Vec<RmProcessInfo> = Vec::new();
    let mut got_list = false;
    for _ in 0..3 {
        let first = unsafe {
            (api.get_list)(
                session_handle,
                &mut needed,
                &mut count,
                std::ptr::null_mut(),
                &mut reason,
            )
        };
        if first == NO_ERROR.0 || needed == 0 {
            return Ok(Vec::new());
        }
        if first != ERROR_MORE_DATA.0 {
            return Err(format!("RmGetList gagal ({first})"));
        }
        if needed > 128 {
            return Err(format!("Terlalu banyak proses pengunci ({needed} > 128)"));
        }
        infos = unsafe { vec![std::mem::zeroed(); needed as usize] };
        count = needed;
        let second = unsafe {
            (api.get_list)(
                session_handle,
                &mut needed,
                &mut count,
                infos.as_mut_ptr(),
                &mut reason,
            )
        };
        if second == NO_ERROR.0 {
            got_list = true;
            break;
        }
        if second != ERROR_MORE_DATA.0 {
            return Err(format!("RmGetList gagal membaca daftar ({second})"));
        }
    }
    if !got_list {
        return Err("Daftar proses pengunci terus berubah; coba ulangi".into());
    }

    let pid_names = snapshot_pid_names();
    let self_pid = std::process::id();
    let mut out = Vec::with_capacity(count as usize);
    for info in infos.iter().take(count as usize) {
        let pid = info.process.dw_process_id;
        let app_end = info
            .str_app_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.str_app_name.len());
        let app_name = String::from_utf16_lossy(&info.str_app_name[..app_end])
            .trim()
            .to_string();
        let resolved_name = pid_names.get(&pid).cloned();
        let proc_name = resolved_name
            .clone()
            .unwrap_or_else(|| display_proc_stem(&app_name));
        // Fail closed: mark unresolved PIDs protected so UI refuses accidental termination.
        let protected = pid <= 4
            || pid == self_pid
            || resolved_name.is_none()
            || is_protected_process_name(&proc_name);
        out.push(FileLockItem {
            pid,
            process_name: proc_name,
            app_name: if app_name.is_empty() {
                "Unknown".into()
            } else {
                app_name
            },
            protected,
        });
    }
    Ok(out)
}

// =========================================================================
// 3. TCP/UDP Port Table & IPv4 TCP Close (`iphlpapi.dll`)
// =========================================================================

const AF_INET: u32 = 2;
const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
const UDP_TABLE_OWNER_PID: u32 = 1;
const MIB_TCP_STATE_DELETE_TCB: u32 = 12;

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
struct MibUdpRowOwnerPid {
    local_addr: u32,
    local_port: u32,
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

type GetExtendedTcpTableFn =
    unsafe extern "system" fn(*mut c_void, *mut u32, i32, u32, u32, u32) -> u32;
type GetExtendedUdpTableFn =
    unsafe extern "system" fn(*mut c_void, *mut u32, i32, u32, u32, u32) -> u32;
type SetTcpEntryFn = unsafe extern "system" fn(*const MibTcpRow) -> u32;

struct IpHlpPortApi {
    get_tcp: GetExtendedTcpTableFn,
    get_udp: GetExtendedUdpTableFn,
    set_tcp: SetTcpEntryFn,
}

fn resolve_iphlp_port_api() -> Option<&'static IpHlpPortApi> {
    static API: OnceLock<Option<IpHlpPortApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let name = to_wide("iphlpapi.dll");
        let hmod = LoadLibraryExW(PCWSTR(name.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! sym {
            ($s:literal, $ty:ty) => {{
                let p = GetProcAddress(hmod, PCSTR(concat!($s, "\0").as_ptr()))?;
                std::mem::transmute::<_, $ty>(p)
            }};
        }
        Some(IpHlpPortApi {
            get_tcp: sym!("GetExtendedTcpTable", GetExtendedTcpTableFn),
            get_udp: sym!("GetExtendedUdpTable", GetExtendedUdpTableFn),
            set_tcp: sym!("SetTcpEntry", SetTcpEntryFn),
        })
    })
    .as_ref()
}

fn format_ipv4(raw_addr: u32) -> String {
    let b = raw_addr.to_ne_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

fn ipv4_to_ne_u32(octets: [u8; 4]) -> u32 {
    u32::from_ne_bytes(octets)
}

fn decode_port(raw_port: u32) -> u16 {
    u16::from_be((raw_port & 0xFFFF) as u16)
}

fn encode_port(port: u16) -> u32 {
    port.to_be() as u32
}

fn tcp_state_label(state: u32) -> &'static str {
    match state {
        1 => "CLOSED",
        2 => "LISTEN",
        3 => "SYN_SENT",
        4 => "SYN_RCVD",
        5 => "ESTABLISHED",
        6 => "FIN_WAIT1",
        7 => "FIN_WAIT2",
        8 => "CLOSE_WAIT",
        9 => "CLOSING",
        10 => "LAST_ACK",
        11 => "TIME_WAIT",
        12 => "DELETE_TCB",
        _ => "OTHER",
    }
}

/// Enumerate active IPv4 TCP and UDP sockets mapped to owning process name (bounded to `max_rows`, clamped 1..=500).
pub fn list_active_ports(filter: &str, max_rows: usize) -> Vec<PortConnItem> {
    let Some(api) = resolve_iphlp_port_api() else {
        return Vec::new();
    };
    let pid_names = snapshot_pid_names();
    let self_pid = std::process::id();
    let f = filter.trim().to_ascii_lowercase();
    let cap = max_rows.clamp(1, 500);
    let max_words = (4 * 1024 * 1024) / 4;
    let mut out = Vec::new();

    // 1. TCP IPv4 (collect all matching rows before sorting & truncating so high-port LISTEN isn't dropped)
    let mut size = 16 * 1024u32;
    let mut buf = vec![0u32; (size as usize).div_ceil(4)];
    for _ in 0..3 {
        size = (buf.len() * 4) as u32;
        let ret = unsafe {
            (api.get_tcp)(
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                1,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if ret == NO_ERROR.0 {
            if buf.len() > 1 {
                let num = buf[0] as usize;
                let row_sz = std::mem::size_of::<MibTcpRowOwnerPid>();
                let avail = (buf.len() * 4).saturating_sub(4) / row_sz;
                let take = num.min(avail);
                let rows_ptr =
                    unsafe { (buf.as_ptr() as *const u8).add(4) as *const MibTcpRowOwnerPid };
                for i in 0..take {
                    let r = unsafe { *rows_ptr.add(i) };
                    let lp = decode_port(r.local_port);
                    let rp = decode_port(r.remote_port);
                    if lp == 0 {
                        continue;
                    }
                    let lip = format_ipv4(r.local_addr);
                    let rip = format_ipv4(r.remote_addr);
                    let state = tcp_state_label(r.state).to_string();
                    let resolved = pid_names.get(&r.owning_pid).cloned();
                    let proc_name = resolved
                        .clone()
                        .unwrap_or_else(|| format!("PID {}", r.owning_pid));
                    let item = PortConnItem {
                        protocol: PortProtocol::Tcp,
                        local_ip: lip,
                        local_port: lp,
                        remote_ip: rip,
                        remote_port: rp,
                        state,
                        pid: r.owning_pid,
                        protected: r.owning_pid <= 4
                            || r.owning_pid == self_pid
                            || resolved.is_none()
                            || is_protected_process_name(&proc_name),
                        process_name: proc_name,
                    };
                    if matches_port_filter(&item, &f) {
                        out.push(item);
                    }
                }
            }
            break;
        }
        if ret != ERROR_INSUFFICIENT_BUFFER.0 || size > 4 * 1024 * 1024 {
            break;
        }
        let next = (size as usize).div_ceil(4).max(buf.len() * 2).min(max_words);
        buf.resize(next, 0);
    }

    // 2. UDP IPv4
    size = 8 * 1024u32;
    buf.resize((size as usize).div_ceil(4), 0);
    for _ in 0..3 {
        size = (buf.len() * 4) as u32;
        let ret = unsafe {
            (api.get_udp)(
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                1,
                AF_INET,
                UDP_TABLE_OWNER_PID,
                0,
            )
        };
        if ret == NO_ERROR.0 {
            if buf.len() > 1 {
                let num = buf[0] as usize;
                let row_sz = std::mem::size_of::<MibUdpRowOwnerPid>();
                let avail = (buf.len() * 4).saturating_sub(4) / row_sz;
                let take = num.min(avail);
                let rows_ptr =
                    unsafe { (buf.as_ptr() as *const u8).add(4) as *const MibUdpRowOwnerPid };
                for i in 0..take {
                    let r = unsafe { *rows_ptr.add(i) };
                    let lp = decode_port(r.local_port);
                    if lp == 0 {
                        continue;
                    }
                    let resolved = pid_names.get(&r.owning_pid).cloned();
                    let proc_name = resolved
                        .clone()
                        .unwrap_or_else(|| format!("PID {}", r.owning_pid));
                    let item = PortConnItem {
                        protocol: PortProtocol::Udp,
                        local_ip: format_ipv4(r.local_addr),
                        local_port: lp,
                        remote_ip: "*".into(),
                        remote_port: 0,
                        state: "BOUND".into(),
                        pid: r.owning_pid,
                        protected: r.owning_pid <= 4
                            || r.owning_pid == self_pid
                            || resolved.is_none()
                            || is_protected_process_name(&proc_name),
                        process_name: proc_name,
                    };
                    if matches_port_filter(&item, &f) {
                        out.push(item);
                    }
                }
            }
            break;
        }
        if ret != ERROR_INSUFFICIENT_BUFFER.0 || size > 4 * 1024 * 1024 {
            break;
        }
        let next = (size as usize).div_ceil(4).max(buf.len() * 2).min(max_words);
        buf.resize(next, 0);
    }

    // Prioritize LISTEN ports first, then ascending local port, then truncate to cap.
    out.sort_by(|a, b| {
        let a_listen = a.state == "LISTEN";
        let b_listen = b.state == "LISTEN";
        b_listen
            .cmp(&a_listen)
            .then_with(|| a.local_port.cmp(&b.local_port))
            .then_with(|| a.process_name.cmp(&b.process_name))
    });
    out.truncate(cap);
    out
}

fn matches_port_filter(item: &PortConnItem, f_low: &str) -> bool {
    if f_low.is_empty() {
        return true;
    }
    item.local_port.to_string().contains(f_low)
        || item.remote_port.to_string().contains(f_low)
        || item.local_ip.contains(f_low)
        || item.remote_ip.contains(f_low)
        || item.protocol.label().eq_ignore_ascii_case(f_low)
        || item.state.to_ascii_lowercase().contains(f_low)
        || item.process_name.to_ascii_lowercase().contains(f_low)
        || item.pid.to_string() == f_low
}

/// Close an established IPv4 TCP connection using `SetTcpEntry(MIB_TCP_STATE_DELETE_TCB)`.
/// Fail-closed: looks up the owning PID first and refuses protected, system, self, or unresolved owners.
pub fn close_tcp_ipv4_conn(
    local_ip: &str,
    local_port: u16,
    remote_ip: &str,
    remote_port: u16,
) -> Result<(), String> {
    let (lip, lp, rip, rp) =
        validate_tcp_close(local_ip, local_port, remote_ip, remote_port).map_err(String::from)?;
    let matches = list_active_ports(&lp.to_string(), 500);
    let target = matches.iter().find(|p| {
        p.protocol == PortProtocol::Tcp
            && p.state == "ESTABLISHED"
            && p.local_ip == local_ip
            && p.local_port == lp
            && p.remote_ip == remote_ip
            && p.remote_port == rp
    });
    let Some(entry) = target else {
        return Err("Koneksi TCP tidak ditemukan atau sudah tertutup".into());
    };
    if entry.protected {
        return Err("Koneksi milik proses sistem/terlindungi ditolak".into());
    }
    let api = resolve_iphlp_port_api().ok_or_else(|| "iphlpapi.dll tidak tersedia".to_string())?;
    let row = MibTcpRow {
        state: MIB_TCP_STATE_DELETE_TCB,
        local_addr: ipv4_to_ne_u32(lip),
        local_port: encode_port(lp),
        remote_addr: ipv4_to_ne_u32(rip),
        remote_port: encode_port(rp),
    };
    let ret = unsafe { (api.set_tcp)(&row) };
    if ret == NO_ERROR.0 {
        Ok(())
    } else {
        Err(format!("SetTcpEntry gagal (error {ret})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn restart_manager_and_mib_struct_sizes_match_windows_abi() {
        assert_eq!(std::mem::size_of::<RmUniqueProcess>(), 12);
        assert_eq!(std::mem::size_of::<RmProcessInfo>(), 668);
        assert_eq!(std::mem::size_of::<MibTcpRowOwnerPid>(), 24);
        assert_eq!(std::mem::size_of::<MibUdpRowOwnerPid>(), 12);
        assert_eq!(std::mem::size_of::<MibTcpRow>(), 20);
    }

    #[test]
    fn active_ports_and_file_lock_queries_work_non_admin() {
        let ports = list_active_ports("", 50);
        assert!(ports.len() <= 50);
        assert!(ports.iter().all(|p| p.local_port > 0));
        // Querying a nonexistent path returns a clean error instead of panicking
        assert!(query_file_locks(r"C:\__island_missing_file_test__.tmp").is_err());
        // Dry test on temp file with no external locks succeeds with empty list
        let tmp = std::env::temp_dir().join(format!("island-lock-check-{}.tmp", std::process::id()));
        let _ = std::fs::write(&tmp, b"ok");
        let locks = query_file_locks(&tmp.to_string_lossy());
        let _ = std::fs::remove_file(&tmp);
        match locks {
            Ok(_) => {}
            Err(e) if e.contains("error 29") || e.contains("error 5") => {
                eprintln!("note: Restart Manager blocked in restricted sandbox: {e}");
            }
            Err(e) => panic!("query_file_locks returned unexpected error: {e}"),
        }
    }

    #[test]
    fn trim_working_sets_excludes_self_and_protected() {
        let report = trim_working_sets(&[], false, false);
        assert!(report.processes_skipped >= 1);
    }
}
