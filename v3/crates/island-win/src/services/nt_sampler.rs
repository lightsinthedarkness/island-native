//! Low-overhead direct NT API process sampler (`ntdll!NtQuerySystemInformation`)
//! with automatic fallback to `CreateToolhelp32Snapshot` when NT queries fail.

use island_core::ops_opt::{display_proc_stem, is_protected_process_name};
use island_core::ProcessRamItem;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

const SYSTEM_PROCESS_INFORMATION: u32 = 5;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;
const MAX_NT_BUF_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_NT_BUF_BYTES: usize = 512 * 1024;

type NtQuerySystemInformationFn =
    unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

#[repr(C)]
struct SystemProcessInformation {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: i64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    image_name: UnicodeString,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
    handle_count: u32,
    session_id: u32,
    unique_process_key: usize,
    peak_virtual_size: usize,
    virtual_size: usize,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_page_count: usize,
    read_operation_count: i64,
    write_operation_count: i64,
    other_operation_count: i64,
    read_transfer_count: i64,
    write_transfer_count: i64,
    other_transfer_count: i64,
}

#[derive(Debug, Clone)]
pub struct RawProcEntry {
    pub pid: u32,
    pub image_name: String,
    pub working_set_bytes: u64,
    pub private_bytes: u64,
}

fn resolve_nt_query_sys_info() -> Option<NtQuerySystemInformationFn> {
    static FN_PTR: OnceLock<Option<usize>> = OnceLock::new();
    let addr = (*FN_PTR.get_or_init(|| unsafe {
        let name = crate::system::to_wide("ntdll.dll");
        let hmod = LoadLibraryW(PCWSTR(name.as_ptr())).ok()?;
        let p = GetProcAddress(hmod, PCSTR(b"NtQuerySystemInformation\0".as_ptr()))?;
        Some(p as usize)
    }))?;
    Some(unsafe { std::mem::transmute::<usize, NtQuerySystemInformationFn>(addr) })
}

fn nt_buffer_slot() -> &'static Mutex<Vec<u64>> {
    static BUF: OnceLock<Mutex<Vec<u64>>> = OnceLock::new();
    BUF.get_or_init(|| Mutex::new(vec![0u64; DEFAULT_NT_BUF_BYTES / 8]))
}

/// Returns `(entries, used_nt_api)`. Uses a single reusable kernel buffer to avoid
/// repeated heap churn and per-PID `OpenProcess` calls.
pub fn snapshot_processes() -> (Vec<RawProcEntry>, bool) {
    if let Some(entries) = snapshot_processes_nt() {
        return (entries, true);
    }
    (snapshot_processes_toolhelp(), false)
}

pub fn snapshot_pid_names() -> HashMap<u32, String> {
    let (entries, _) = snapshot_processes();
    let mut map = HashMap::with_capacity(entries.len());
    for e in entries {
        map.insert(e.pid, display_proc_stem(&e.image_name));
    }
    map
}

pub fn is_nt_sampler_available() -> bool {
    resolve_nt_query_sys_info().is_some()
}

pub fn sample_top_ram_processes_nt(limit: usize) -> (Vec<ProcessRamItem>, bool) {
    if limit == 0 {
        return (Vec::new(), is_nt_sampler_available());
    }
    let (entries, used_nt) = snapshot_processes();

    struct Acc {
        display_name: String,
        heaviest_pid: u32,
        heaviest_bytes: u64,
        total_bytes: u64,
        count: u32,
    }
    let mut grouped: HashMap<String, Acc> = HashMap::new();

    for e in entries {
        if e.pid <= 4 || e.working_set_bytes == 0 {
            continue;
        }
        let display = display_proc_stem(&e.image_name);
        if display.is_empty() {
            continue;
        }
        let key = display.to_ascii_lowercase();
        let acc = grouped.entry(key).or_insert_with(|| Acc {
            display_name: display,
            heaviest_pid: e.pid,
            heaviest_bytes: e.working_set_bytes,
            total_bytes: 0,
            count: 0,
        });
        acc.total_bytes = acc.total_bytes.saturating_add(e.working_set_bytes);
        acc.count = acc.count.saturating_add(1);
        if e.working_set_bytes > acc.heaviest_bytes {
            acc.heaviest_bytes = e.working_set_bytes;
            acc.heaviest_pid = e.pid;
        }
    }

    let mut out: Vec<ProcessRamItem> = grouped
        .into_values()
        .map(|a| {
            let ram_mb = ((a.total_bytes as f64) / (1024.0 * 1024.0)).round() as u32;
            let protected = is_protected_process_name(&a.display_name);
            ProcessRamItem {
                pid: a.heaviest_pid,
                name: a.display_name,
                instance_count: a.count,
                ram_mb,
                protected,
            }
        })
        .filter(|p| p.ram_mb >= 16)
        .collect();

    out.sort_by(|a, b| b.ram_mb.cmp(&a.ram_mb).then_with(|| a.name.cmp(&b.name)));
    out.truncate(limit);
    (out, used_nt)
}

fn snapshot_processes_nt() -> Option<Vec<RawProcEntry>> {
    let nt_query = resolve_nt_query_sys_info()?;
    let mut guard = nt_buffer_slot().lock().ok()?;
    let buf = &mut *guard;

    let mut ret_len = 0u32;
    let mut ok = false;
    for _ in 0..4 {
        ret_len = 0;
        let cap_bytes = (buf.len() * 8) as u32;
        let status = unsafe {
            nt_query(
                SYSTEM_PROCESS_INFORMATION,
                buf.as_mut_ptr() as *mut c_void,
                cap_bytes,
                &mut ret_len,
            )
        };
        if status == 0 {
            ok = true;
            break;
        }
        if status != STATUS_INFO_LENGTH_MISMATCH {
            return None;
        }
        let next_bytes = ((ret_len as usize).saturating_add(64 * 1024))
            .max(buf.len() * 8 * 2)
            .min(MAX_NT_BUF_BYTES);
        let next_words = next_bytes.div_ceil(8);
        if next_words <= buf.len() {
            return None;
        }
        buf.resize(next_words, 0);
    }
    if !ok {
        return None;
    }

    let base = buf.as_ptr() as usize;
    let valid_len = (ret_len as usize).min(buf.len() * 8);
    let end = base + valid_len;
    let struct_sz = std::mem::size_of::<SystemProcessInformation>();
    let align = std::mem::align_of::<SystemProcessInformation>();
    let mut offset = 0usize;
    let mut out = Vec::with_capacity(256);

    for _ in 0..16_384 {
        let ptr_addr = base.saturating_add(offset);
        if ptr_addr.saturating_add(struct_sz) > end || (ptr_addr % align) != 0 {
            break;
        }
        let entry = unsafe { &*(ptr_addr as *const SystemProcessInformation) };
        let pid = entry.unique_process_id as u32;
        let name = if !entry.image_name.buffer.is_null() && entry.image_name.length > 0 {
            let b_addr = entry.image_name.buffer as usize;
            let byte_len = entry.image_name.length as usize;
            if b_addr >= base
                && b_addr.saturating_add(byte_len) <= end
                && (b_addr % 2) == 0
                && (byte_len % 2) == 0
            {
                let u16_len = (byte_len / 2).min(512);
                let rel_offset = b_addr - base;
                let slice = unsafe {
                    let p = (buf.as_ptr() as *const u8).add(rel_offset) as *const u16;
                    std::slice::from_raw_parts(p, u16_len)
                };
                String::from_utf16_lossy(slice)
            } else {
                String::new()
            }
        } else if pid == 0 {
            "System Idle".into()
        } else {
            String::new()
        };

        out.push(RawProcEntry {
            pid,
            image_name: name,
            working_set_bytes: entry.working_set_size as u64,
            private_bytes: entry.private_page_count as u64,
        });

        let step = entry.next_entry_offset as usize;
        if step == 0 || step < struct_sz || (step % align) != 0 {
            break;
        }
        let next = offset.saturating_add(step);
        if next <= offset || next >= valid_len {
            break;
        }
        offset = next;
    }

    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn snapshot_processes_toolhelp() -> Vec<RawProcEntry> {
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
                let pid = pe.th32ProcessID;
                let end = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let image_name = String::from_utf16_lossy(&pe.szExeFile[..end]);
                let mut ws = 0u64;
                let mut priv_b = 0u64;
                if pid > 4 {
                    if let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        let mut pmc = PROCESS_MEMORY_COUNTERS {
                            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            ..Default::default()
                        };
                        if K32GetProcessMemoryInfo(
                            hproc,
                            &mut pmc,
                            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                        )
                        .as_bool()
                        {
                            ws = pmc.WorkingSetSize as u64;
                            priv_b = pmc.PagefileUsage as u64;
                        }
                        let _ = CloseHandle(hproc);
                    }
                }
                out.push(RawProcEntry {
                    pid,
                    image_name,
                    working_set_bytes: ws,
                    private_bytes: priv_b,
                });
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn system_process_information_x64_layout_matches_windows_abi() {
        assert_eq!(std::mem::size_of::<UnicodeString>(), 16);
        assert_eq!(std::mem::size_of::<SystemProcessInformation>(), 256);
    }

    #[test]
    fn nt_sampler_finds_current_process_and_sorts_top_ram() {
        let (entries, used_nt) = snapshot_processes();
        assert!(!entries.is_empty());
        assert!(used_nt, "Expected ntdll!NtQuerySystemInformation to succeed on Windows");
        let self_pid = std::process::id();
        assert!(entries.iter().any(|e| e.pid == self_pid));

        let (top, _) = sample_top_ram_processes_nt(5);
        assert!(top.len() <= 5);
        for w in top.windows(2) {
            assert!(w[0].ram_mb >= w[1].ram_mb);
        }
    }
}
