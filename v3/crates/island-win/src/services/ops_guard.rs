use crate::services::launcher::launch_with_args;
use crate::system::to_wide;
use island_core::launcher_index::{
    is_valid_ssh_alias, parse_ssh_config_hosts, IndexedRemote, RemoteKind,
};
use island_core::{ProcessRamItem, VpnStatusSnapshot};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

type GetAdaptersAddressesFn = unsafe extern "system" fn(
    u32,
    u32,
    *const c_void,
    *mut IP_ADAPTER_ADDRESSES_LH,
    *mut u32,
) -> u32;

fn resolve_get_adapters_addresses() -> Option<GetAdaptersAddressesFn> {
    static FN_PTR: OnceLock<Option<usize>> = OnceLock::new();
    let addr = (*FN_PTR.get_or_init(|| unsafe {
        let name = to_wide("iphlpapi.dll");
        let hmod = LoadLibraryW(PCWSTR(name.as_ptr())).ok()?;
        let p = GetProcAddress(hmod, PCSTR(b"GetAdaptersAddresses\0".as_ptr()))?;
        Some(p as usize)
    }))?;
    Some(unsafe { std::mem::transmute::<usize, GetAdaptersAddressesFn>(addr) })
}

const PROTECTED_PROCS: &[&str] = &[
    "system",
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "explorer",
    "fontdrvhost",
    "audiodg",
    "sihost",
    "taskhostw",
    "ctfmon",
    "ekrn",
    "msmpeng",
    "securityhealthservice",
    "islandnative",
    "islandnativev3",
    "islandnativetg",
];

/// Extract display name from an executable path/name by stripping ONLY a trailing `.exe` (case-insensitive).
/// Preserves dotted names such as `python3.12.exe` -> `python3.12`.
pub fn display_proc_stem(image_name: &str) -> String {
    let fname = Path::new(image_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(image_name)
        .trim();
    if fname.len() > 4 && fname.as_bytes()[fname.len() - 4..].eq_ignore_ascii_case(b".exe") {
        fname[..fname.len() - 4].to_string()
    } else {
        fname.to_string()
    }
}

pub fn normalize_proc_stem(image_name: &str) -> String {
    display_proc_stem(image_name).to_ascii_lowercase()
}

pub fn is_protected_process(image_name: &str) -> bool {
    let stem = normalize_proc_stem(image_name);
    PROTECTED_PROCS.iter().any(|&p| p == stem)
}

fn is_symlink_or_reparse(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

/// Query free and total gigabytes on the system drive (`C:\` by default).
pub fn poll_system_disk_gb() -> (f32, f32) {
    let root_str = std::env::var("SystemDrive")
        .map(|d| format!("{}\\", d.trim_end_matches('\\')))
        .unwrap_or_else(|_| "C:\\".to_string());
    let wide = to_wide(&root_str);
    let mut free_avail = 0u64;
    let mut total_bytes = 0u64;
    let mut total_free = 0u64;
    unsafe {
        if GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free_avail),
            Some(&mut total_bytes),
            Some(&mut total_free),
        )
        .is_ok()
            && total_bytes > 0
        {
            let gb = 1024.0 * 1024.0 * 1024.0;
            return (
                (free_avail as f64 / gb) as f32,
                (total_bytes as f64 / gb) as f32,
            );
        }
    }
    (0.0, 0.0)
}

/// Zero-spawn in-process Win32 IP Helper scan for active VPN adapters (GlobalProtect, Tailscale, etc.).
pub fn poll_vpn_status() -> VpnStatusSnapshot {
    let mut snap = VpnStatusSnapshot::default();
    let Some(get_adapters) = resolve_get_adapters_addresses() else {
        return snap;
    };
    let flags =
        (GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER).0;
    let mut buf_len = 16 * 1024u32;
    // 8-byte aligned backing storage matching `IP_ADAPTER_ADDRESSES_LH` alignment on x64
    let mut buf = vec![0u64; (buf_len as usize).div_ceil(8)];

    unsafe {
        let mut ret = ERROR_BUFFER_OVERFLOW.0;
        for _ in 0..3 {
            let needed_words = (buf_len as usize).div_ceil(8).max(1);
            if buf.len() < needed_words {
                buf.resize(needed_words, 0);
            }
            let cap_bytes = (buf.len() * 8) as u32;
            buf_len = cap_bytes;
            ret = get_adapters(
                0, // AF_UNSPEC
                flags,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut buf_len,
            );
            if ret != ERROR_BUFFER_OVERFLOW.0 || buf_len == 0 || buf_len > 2 * 1024 * 1024 {
                break;
            }
        }
        let struct_sz = std::mem::size_of::<IP_ADAPTER_ADDRESSES_LH>();
        let buf_bytes = buf.len() * 8;
        if ret != NO_ERROR.0 || (buf_len as usize) < struct_sz || buf_bytes < struct_sz {
            return snap;
        }

        let base_addr = buf.as_ptr() as usize;
        let end_addr = base_addr + (buf_len as usize).min(buf_bytes);
        let align = std::mem::align_of::<IP_ADAPTER_ADDRESSES_LH>();
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        for _ in 0..512 {
            let cur_addr = cur as usize;
            if cur.is_null()
                || cur_addr < base_addr
                || cur_addr.saturating_add(struct_sz) > end_addr
                || (cur_addr % align) != 0
            {
                break;
            }
            let ad = &*cur;
            // IfOperStatusUp == 1
            if ad.OperStatus.0 == 1 {
                let friendly = pwstr_to_string(ad.FriendlyName.0);
                let desc = pwstr_to_string(ad.Description.0);
                let combined = format!("{} {}", friendly, desc).to_ascii_lowercase();
                if combined.contains("pangp") || combined.contains("globalprotect") {
                    snap.globalprotect_up = true;
                } else if combined.contains("tailscale") {
                    snap.tailscale_up = true;
                } else if snap.other_vpn_name.is_none() {
                    if combined.contains("wireguard") {
                        snap.other_vpn_name = Some("WireGuard".into());
                    } else if combined.contains("openvpn") || combined.contains("tap-windows") {
                        snap.other_vpn_name = Some("OpenVPN".into());
                    } else if combined.contains("anyconnect")
                        || (combined.contains("cisco") && combined.contains("vpn"))
                    {
                        snap.other_vpn_name = Some("Cisco VPN".into());
                    } else if combined.contains("fortinet") || combined.contains("fortissl") {
                        snap.other_vpn_name = Some("FortiVPN".into());
                    } else if combined.contains("zerotier") {
                        snap.other_vpn_name = Some("ZeroTier".into());
                    } else if combined.contains("cloudflarewarp")
                        || combined.contains("cloudflare warp")
                    {
                        snap.other_vpn_name = Some("WARP".into());
                    }
                }
            }
            cur = ad.Next;
        }
    }
    snap
}

unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 512 && *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

/// Sample Top-N process groups by WorkingSet RAM (pure Win32 Toolhelp32 + K32GetProcessMemoryInfo).
/// Intended to be called lazily when the Hardware Panel is visible.
pub fn sample_top_ram_processes(limit: usize) -> Vec<ProcessRamItem> {
    if limit == 0 {
        return Vec::new();
    }
    struct Acc {
        display_name: String,
        heaviest_pid: u32,
        heaviest_bytes: u64,
        total_bytes: u64,
        count: u32,
    }
    let mut grouped: HashMap<String, Acc> = HashMap::new();

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let pid = pe.th32ProcessID;
                if pid > 4 {
                    let end = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    let exe_name = String::from_utf16_lossy(&pe.szExeFile[..end]);
                    let display = display_proc_stem(&exe_name);
                    if !display.is_empty() {
                        if let Ok(hproc) =
                            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                        {
                            let mut pmc = PROCESS_MEMORY_COUNTERS {
                                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                                ..Default::default()
                            };
                            let ok = K32GetProcessMemoryInfo(
                                hproc,
                                &mut pmc,
                                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            )
                            .as_bool();
                            let _ = CloseHandle(hproc);
                            if ok && pmc.WorkingSetSize > 0 {
                                let ws = pmc.WorkingSetSize as u64;
                                let key = display.to_ascii_lowercase();
                                let entry = grouped.entry(key).or_insert_with(|| Acc {
                                    display_name: display,
                                    heaviest_pid: pid,
                                    heaviest_bytes: ws,
                                    total_bytes: 0,
                                    count: 0,
                                });
                                entry.total_bytes = entry.total_bytes.saturating_add(ws);
                                entry.count = entry.count.saturating_add(1);
                                if ws > entry.heaviest_bytes {
                                    entry.heaviest_bytes = ws;
                                    entry.heaviest_pid = pid;
                                }
                            }
                        }
                    }
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    let mut out: Vec<ProcessRamItem> = grouped
        .into_values()
        .map(|a| {
            let ram_mb = ((a.total_bytes as f64) / (1024.0 * 1024.0)).round() as u32;
            let protected = is_protected_process(&a.display_name);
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
    out
}

/// Safely terminate all non-protected processes matching `image_stem` (case-insensitive).
/// Refuses system/critical/self processes. Returns count of terminated instances.
pub fn terminate_process_group(image_stem: &str) -> u32 {
    let target = image_stem.trim();
    if target.is_empty() || is_protected_process(target) {
        return 0;
    }
    let target_low = normalize_proc_stem(target);
    let self_pid = std::process::id();
    let mut killed = 0u32;

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return 0;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let pid = pe.th32ProcessID;
                if pid > 4 && pid != self_pid {
                    let end = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    let exe_name = String::from_utf16_lossy(&pe.szExeFile[..end]);
                    if normalize_proc_stem(&exe_name) == target_low {
                        if let Ok(hproc) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                            if TerminateProcess(hproc, 0).is_ok() {
                                killed += 1;
                            }
                            let _ = CloseHandle(hproc);
                        }
                    }
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    killed
}

/// Safely clean unlocked temporary files inside `%TEMP%` only (refuses drive roots, symlinks, and NTFS junctions).
/// Returns `(removed_entries, freed_bytes)`.
pub fn clean_user_temp_dir() -> (u32, u64) {
    let Some(temp_raw) = std::env::var_os("TEMP").or_else(|| std::env::var_os("TMP")) else {
        return (0, 0);
    };
    let temp_dir = PathBuf::from(temp_raw);
    if !temp_dir.is_dir() || temp_dir.parent().is_none() {
        return (0, 0);
    }
    if let Ok(root_meta) = std::fs::symlink_metadata(&temp_dir) {
        if is_symlink_or_reparse(&root_meta) {
            return (0, 0);
        }
    }
    let mut removed = 0u32;
    let mut freed = 0u64;
    let Ok(entries) = std::fs::read_dir(&temp_dir) else {
        return (0, 0);
    };
    for ent in entries.flatten() {
        let path = ent.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if is_symlink_or_reparse(&meta) {
            continue;
        }
        if meta.is_file() {
            let sz = meta.len();
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
                freed = freed.saturating_add(sz);
            }
        } else if meta.is_dir() {
            let (r, f) = clean_dir_best_effort(&path, 0);
            removed += r;
            freed = freed.saturating_add(f);
            if std::fs::remove_dir(&path).is_ok() {
                removed += 1;
            }
        }
    }
    (removed, freed)
}

fn clean_dir_best_effort(dir: &Path, depth: u8) -> (u32, u64) {
    if depth >= 4 {
        return (0, 0);
    }
    let mut removed = 0u32;
    let mut freed = 0u64;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for ent in entries.flatten() {
        let path = ent.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if is_symlink_or_reparse(&meta) {
            continue;
        }
        if meta.is_file() {
            let sz = meta.len();
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
                freed = freed.saturating_add(sz);
            }
        } else if meta.is_dir() {
            let (r, f) = clean_dir_best_effort(&path, depth + 1);
            removed += r;
            freed = freed.saturating_add(f);
            let _ = std::fs::remove_dir(&path);
        }
    }
    (removed, freed)
}

/// Scan saved `.rdp` files (`Desktop`, `Documents`, depth ≤ 2, bounded walk) and `~/.ssh/config` hosts.
pub fn scan_remote_targets() -> Vec<IndexedRemote> {
    let mut out = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut visited = 0usize;

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let base = PathBuf::from(&profile);
        // 1. Parse ~/.ssh/config hosts
        let ssh_cfg = base.join(".ssh").join("config");
        if let Ok(text) = std::fs::read_to_string(&ssh_cfg) {
            out.extend(parse_ssh_config_hosts(&text));
        }

        // 2. Scan *.rdp in Desktop & Documents (max depth 2, symlink/junction-safe, entry-capped)
        for (folder_label, dir) in [
            ("Desktop", base.join("Desktop")),
            ("Documents", base.join("Documents")),
        ] {
            collect_rdp_files(
                &dir,
                folder_label,
                0,
                &mut visited,
                &mut seen_paths,
                &mut out,
            );
        }
    }

    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

fn collect_rdp_files(
    dir: &Path,
    folder_label: &str,
    depth: u8,
    visited: &mut usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<IndexedRemote>,
) {
    if depth > 2 || !dir.is_dir() || out.len() >= 120 || *visited >= 2000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        if *visited >= 2000 || out.len() >= 120 {
            break;
        }
        *visited += 1;
        let path = ent.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if is_symlink_or_reparse(&meta) {
            continue;
        }
        if meta.is_dir() {
            let dir_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if dir_name.starts_with('.')
                || dir_name.eq_ignore_ascii_case("node_modules")
                || dir_name.eq_ignore_ascii_case("target")
                || dir_name.eq_ignore_ascii_case("venv")
                || dir_name.eq_ignore_ascii_case("__pycache__")
            {
                continue;
            }
            collect_rdp_files(&path, folder_label, depth + 1, visited, seen, out);
        } else if meta.is_file() {
            let is_rdp = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|e| e.eq_ignore_ascii_case("rdp"))
                .unwrap_or(false);
            if !is_rdp {
                continue;
            }
            let full = path.to_string_lossy().into_owned();
            if !seen.insert(full.to_ascii_lowercase()) {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Remote")
                .trim()
                .to_string();
            if stem.is_empty() {
                continue;
            }
            out.push(IndexedRemote {
                name: stem,
                kind: RemoteKind::Rdp,
                target: full,
                subtitle: format!("RDP · {}", folder_label),
            });
        }
    }
}

/// Launch an RDP file (`mstsc.exe "<path>"`) or SSH host (`wt.exe` / `cmd.exe` fallback).
pub fn launch_remote_target(kind: RemoteKind, target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() {
        return false;
    }
    match kind {
        RemoteKind::Rdp => {
            let p = Path::new(t);
            let is_rdp = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|e| e.eq_ignore_ascii_case("rdp"))
                .unwrap_or(false);
            if !is_rdp || t.contains('"') || !p.is_file() {
                return false;
            }
            launch_with_args("mstsc.exe", &format!("\"{}\"", t))
        }
        RemoteKind::Ssh => {
            if !is_valid_ssh_alias(t) {
                return false;
            }
            if launch_with_args(
                "wt.exe",
                &format!("new-tab --title \"SSH {}\" ssh -- {}", t, t),
            ) {
                return true;
            }
            launch_with_args("cmd.exe", &format!("/k ssh -- {}", t))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_process_guard_blocks_critical_and_self() {
        assert!(is_protected_process("svchost.exe"));
        assert!(is_protected_process("Explorer"));
        assert!(is_protected_process("IslandNativeV3.exe"));
        assert!(is_protected_process("IslandNativeTg"));
        assert!(!is_protected_process("brave.exe"));
        assert!(!is_protected_process("mstsc"));
        assert_eq!(terminate_process_group("explorer"), 0);
        // Dotted executable names must NOT lose version/tag suffixes
        assert_eq!(display_proc_stem("python3.12.exe"), "python3.12");
        assert_eq!(normalize_proc_stem("python3.12"), "python3.12");
        assert_eq!(normalize_proc_stem("Code.Insiders.EXE"), "code.insiders");
        // Non-ASCII multi-byte names must never panic on byte-offset slicing
        assert_eq!(display_proc_stem("a🎉b"), "a🎉b");
        assert_eq!(display_proc_stem("日本語.exe"), "日本語");
    }

    #[test]
    fn live_win32_disk_vpn_and_process_samplers_succeed() {
        let (free_gb, total_gb) = poll_system_disk_gb();
        assert!(total_gb > 1.0 && free_gb >= 0.0 && free_gb <= total_gb);
        let _vpn = poll_vpn_status();
        let procs = sample_top_ram_processes(5);
        assert!(procs.len() <= 5);
        for w in procs.windows(2) {
            assert!(w[0].ram_mb >= w[1].ram_mb);
        }
    }
}
