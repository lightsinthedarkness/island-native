//! Read-only Windows Service enumeration and `IslandNativeSvc` status/PID probe (non-admin safe).

use crate::system::to_wide;
use island_core::ops_opt::{
    classify_service_risk, ServiceItem, ServiceRunState, ServiceStartType, SVC_SERVICE_NAME,
};
use windows::core::PCWSTR;
use windows::Win32::System::Services::{
    CloseServiceHandle, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
    QueryServiceStatusEx, ENUM_SERVICE_STATUS_PROCESSW, QUERY_SERVICE_CONFIGW,
    SC_ENUM_PROCESS_INFO, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SC_STATUS_PROCESS_INFO,
    SERVICE_AUTO_START, SERVICE_DEMAND_START, SERVICE_DISABLED, SERVICE_QUERY_CONFIG,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATE_ALL,
    SERVICE_STOPPED, SERVICE_STOP_PENDING, SERVICE_STATUS_PROCESS, SERVICE_WIN32,
};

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

fn map_state(raw: u32) -> ServiceRunState {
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

/// Returns `(installed, running, pid)` for `IslandNativeSvc` without requiring admin rights.
pub fn query_island_svc_status_and_pid() -> (bool, bool, u32) {
    unsafe {
        let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
            return (false, false, 0);
        };
        let wname = to_wide(SVC_SERVICE_NAME);
        let Ok(hsvc) = OpenServiceW(scm, PCWSTR(wname.as_ptr()), SERVICE_QUERY_STATUS) else {
            let _ = CloseServiceHandle(scm);
            return (false, false, 0);
        };
        let mut proc_status = SERVICE_STATUS_PROCESS::default();
        let mut needed = 0u32;
        let ok = QueryServiceStatusEx(
            hsvc,
            SC_STATUS_PROCESS_INFO,
            Some(std::slice::from_raw_parts_mut(
                &mut proc_status as *mut _ as *mut u8,
                std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
            )),
            &mut needed,
        )
        .is_ok();
        let _ = CloseServiceHandle(hsvc);
        let _ = CloseServiceHandle(scm);
        let running = ok && proc_status.dwCurrentState == SERVICE_RUNNING;
        let pid = if running { proc_status.dwProcessId } else { 0 };
        (true, running, pid)
    }
}

pub fn query_island_svc_status() -> (bool, bool) {
    let (inst, run, _) = query_island_svc_status_and_pid();
    (inst, run)
}

/// Non-admin read-only enumeration of Win32 services classified by risk level.
pub fn list_services_readonly() -> Result<Vec<ServiceItem>, String> {
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_ENUMERATE_SERVICE)
            .map_err(|e| format!("OpenSCManagerW gagal: {e}"))?;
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
        // 8-byte aligned backing buffer for ENUM_SERVICE_STATUS_PROCESSW on x64
        let mut buf_words = vec![0u64; (bytes_needed as usize).div_ceil(8)];
        let buf_bytes_len = buf_words.len() * 8;
        let buf_slice =
            std::slice::from_raw_parts_mut(buf_words.as_mut_ptr() as *mut u8, buf_bytes_len);
        resume = 0;
        let res = EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(buf_slice),
            &mut bytes_needed,
            &mut count,
            Some(&mut resume),
            None,
        );
        if res.is_err() {
            let _ = CloseServiceHandle(scm);
            return Err("EnumServicesStatusExW gagal".into());
        }
        let row_sz = std::mem::size_of::<ENUM_SERVICE_STATUS_PROCESSW>();
        let max_rows = buf_bytes_len / row_sz;
        let take = (count as usize).min(max_rows);
        let enum_base = buf_words.as_ptr() as usize;
        let enum_end = enum_base + buf_bytes_len;
        let rows = std::slice::from_raw_parts(
            buf_words.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
            take,
        );

        let mut items = Vec::with_capacity(take);
        let mut cfg_words = vec![0u64; 1024]; // 8192 B, 8-byte aligned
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
            let risk = classify_service_risk(&name, &binary_path);
            items.push(ServiceItem {
                name,
                display_name,
                state: map_state(row.ServiceStatusProcess.dwCurrentState.0),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_list_and_status_probe_work_non_admin() {
        let (_inst, _run, _pid) = query_island_svc_status_and_pid();
        match list_services_readonly() {
            Ok(items) => assert!(!items.is_empty()),
            Err(e) if e.contains("0x80070005") || e.contains("Access is denied") => {
                eprintln!("note: OpenSCManagerW blocked in restricted sandbox: {e}");
            }
            Err(e) => panic!("list_services_readonly returned unexpected error: {e}"),
        }
    }
}
