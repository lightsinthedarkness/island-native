//! Non-admin whole-drive Win32 `FindFirstFileExW` file indexer, bounded Quick Preview reader
//! (cloud-placeholder & sensitive-file safe), and optional Arke (`WM_COPYDATA` `0x454B5241`) IPC bridge.

use crate::system::{now_unix_ms, to_wide};
use island_core::file_index::{
    format_file_size, format_relative_mtime, CompactFileIndex, FileIndexBuilder, FileQuery,
    FileSearchHit, FrecencyStore,
};
use serde_json::{json, Value};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Once, RwLock};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileExW, FindNextFileW, FindExInfoBasic, FindExSearchNameMatch,
    GetDriveTypeW, GetFileAttributesW, GetLogicalDrives, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_REPARSE_POINT,
    FIND_FIRST_EX_LARGE_FETCH, INVALID_FILE_ATTRIBUTES, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetWindowLongPtrW,
    RegisterClassExW, SendMessageTimeoutW, SetWindowLongPtrW, CREATESTRUCTW, GWLP_USERDATA,
    HWND_MESSAGE, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, WM_COPYDATA, WM_NCCREATE, WM_NCDESTROY,
    WNDCLASSEXW,
};

const DRIVE_FIXED: u32 = 3;
const MAX_INDEXED_NODES: usize = 500_000;
const MAX_WALK_DEPTH: usize = 24;
const ARKE_COPYDATA_MAGIC: usize = 0x454B_5241; // "ARKE"
const FILE_ATTR_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

const PRUNED_DIR_NAMES: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "windows",
    "winsxs",
    "programdata",
    "recovery",
    "perflogs",
    "msocache",
    "config.msi",
    "node_modules",
    ".git",
    ".hg",
    ".svn",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    ".cargo",
    ".rustup",
    ".gradle",
    ".nuget",
    "obj",
    "cache",
    "cache2",
    "code cache",
    "gpucache",
    "dawncache",
    "crashdumps",
    "temp",
    "tmp",
    "installer",
    "softwaredistribution",
];

#[inline]
fn should_prune_dir(name: &str, parent_is_appdata_local: bool) -> bool {
    let low = name.to_ascii_lowercase();
    if parent_is_appdata_local
        && matches!(
            low.as_str(),
            "packages" | "temp" | "crashdumps" | "microsoft"
        )
    {
        return true;
    }
    PRUNED_DIR_NAMES.iter().any(|&p| p == low)
}

#[inline]
fn filetime_to_unix_sec(ft: FILETIME) -> u64 {
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    let raw = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    raw.saturating_sub(EPOCH_DIFF_100NS) / 10_000_000
}

fn enumerate_fixed_drives() -> Vec<String> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if (mask & (1u32 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root_slash = format!("{}:\\", letter);
        let wide = to_wide(&root_slash);
        let dtype = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        if dtype == DRIVE_FIXED {
            out.push(format!("{}:", letter));
        }
    }
    out
}

/// Walk a root path with Win32 `FindFirstFileExW(FindExInfoBasic | LARGE_FETCH)` into `builder`.
fn walk_subtree_fast(
    builder: &mut FileIndexBuilder,
    root_node: u32,
    root_fs_path: &str,
    max_nodes: usize,
    skip_prefix_lower: Option<&str>,
    existing_anchors: &[(String, u32)],
) {
    // Stack entries: `(node_id, fs_dir_path_without_trailing_slash, depth, is_appdata_local)`
    let mut stack: Vec<(u32, String, usize, bool)> = Vec::with_capacity(256);
    stack.push((
        root_node,
        root_fs_path.trim_end_matches('\\').to_string(),
        0,
        false,
    ));

    let mut pattern_buf = String::with_capacity(320);
    let mut child_path = String::with_capacity(320);

    while let Some((parent_id, dir_path, depth, is_appdata_local)) = stack.pop() {
        if builder.len() >= max_nodes || depth >= MAX_WALK_DEPTH {
            continue;
        }
        pattern_buf.clear();
        // Use extended-length `\\?\` prefix for deep paths approaching MAX_PATH (260 chars)
        if dir_path.len() >= 235 && !dir_path.starts_with(r"\\?\") {
            pattern_buf.push_str(r"\\?\");
        }
        pattern_buf.push_str(&dir_path);
        pattern_buf.push_str("\\*");
        let wide_pat = to_wide(&pattern_buf);

        unsafe {
            let mut fd = WIN32_FIND_DATAW::default();
            let Ok(handle) = FindFirstFileExW(
                PCWSTR(wide_pat.as_ptr()),
                FindExInfoBasic,
                &mut fd as *mut WIN32_FIND_DATAW as *mut c_void,
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            ) else {
                continue;
            };
            if handle.is_invalid() {
                continue;
            }

            loop {
                let end = fd
                    .cFileName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(fd.cFileName.len());
                let name = String::from_utf16_lossy(&fd.cFileName[..end]);
                if name != "." && name != ".." && !name.is_empty() {
                    let attrs = fd.dwFileAttributes;
                    let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                    let is_hidden = (attrs & FILE_ATTRIBUTE_HIDDEN.0) != 0;
                    let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
                    let size = ((fd.nFileSizeHigh as u64) << 32) | (fd.nFileSizeLow as u64);
                    let mtime = filetime_to_unix_sec(fd.ftLastWriteTime);

                    let mut skip_insert = false;
                    let mut skip_descend = false;
                    let mut reuse_node: Option<u32> = None;
                    if is_dir {
                        // Always check priority-pass skip/anchor BEFORE reparse/prune rules so
                        // %USERPROFILE% and its ancestors can never be duplicated!
                        if skip_prefix_lower.is_some() || !existing_anchors.is_empty() {
                            child_path.clear();
                            child_path.push_str(&dir_path);
                            child_path.push('\\');
                            child_path.push_str(&name);
                            if skip_prefix_lower
                                .is_some_and(|sp| child_path.eq_ignore_ascii_case(sp))
                            {
                                skip_insert = true;
                                skip_descend = true;
                            } else if let Some(&(_, anchor_id)) = existing_anchors
                                .iter()
                                .find(|(p, _)| p.eq_ignore_ascii_case(&child_path))
                            {
                                reuse_node = Some(anchor_id);
                            }
                        }
                        if !skip_descend
                            && (is_reparse || should_prune_dir(&name, is_appdata_local))
                        {
                            skip_descend = true;
                        }
                    }

                    if !skip_insert {
                        let nid_opt = if let Some(existing_id) = reuse_node {
                            Some(existing_id)
                        } else {
                            builder.push_node(
                                Some(parent_id),
                                &name,
                                is_dir,
                                is_hidden,
                                size,
                                mtime,
                            )
                        };
                        if let Some(nid) = nid_opt {
                            if is_dir && !skip_descend && builder.len() < max_nodes {
                                let next_path = format!("{}\\{}", dir_path, name);
                                let next_appdata_local = name.eq_ignore_ascii_case("Local")
                                    && dir_path.to_ascii_lowercase().ends_with("\\appdata");
                                stack.push((nid, next_path, depth + 1, next_appdata_local));
                            }
                        }
                    }
                }

                if builder.len() >= max_nodes || FindNextFileW(handle, &mut fd).is_err() {
                    break;
                }
            }
            let _ = FindClose(handle);
        }
    }
}

/// Build a full non-admin whole-drive compact file index across all fixed local drives,
/// prioritizing `%USERPROFILE%` first so personal files & projects are always indexed first.
pub fn build_whole_drive_index() -> CompactFileIndex {
    let t0 = Instant::now();
    let drives = enumerate_fixed_drives();
    let mut builder = FileIndexBuilder::with_capacity(65_536);

    let user_profile = std::env::var("USERPROFILE").ok();
    let mut user_profile_lower: Option<String> = None;
    let mut existing_anchors: Vec<(String, u32)> = Vec::new();

    let mut drive_nodes: Vec<(String, u32)> = Vec::new();
    for d in &drives {
        if let Some(id) = builder.push_node(None, d, true, false, 0, 0) {
            drive_nodes.push((d.clone(), id));
        }
    }

    // 1. Priority pass: index %USERPROFILE% first so user's Desktop/Documents/Downloads/Projects
    //    are guaranteed indexed even on huge multi-TB drives.
    if let Some(up) = &user_profile {
        let clean = up.trim().trim_end_matches('\\');
        if clean.len() >= 3 && clean.as_bytes()[1] == b':' {
            let drv = &clean[..2];
            if let Some(&(_, drv_node)) = drive_nodes
                .iter()
                .find(|(d, _)| d.eq_ignore_ascii_case(drv))
            {
                let mut cur = drv_node;
                let mut cur_path = drv.to_string();
                let mut ok = true;
                for seg in clean[2..].split('\\').filter(|s| !s.is_empty()) {
                    cur_path.push('\\');
                    cur_path.push_str(seg);
                    if let Some(nid) = builder.push_node(Some(cur), seg, true, false, 0, 0) {
                        if !cur_path.eq_ignore_ascii_case(clean) {
                            existing_anchors.push((cur_path.clone(), nid));
                        }
                        cur = nid;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    walk_subtree_fast(&mut builder, cur, clean, MAX_INDEXED_NODES, None, &[]);
                    user_profile_lower = Some(clean.to_ascii_lowercase());
                }
            }
        }
    }

    // 2. Whole-drive pass across all fixed local drives (C:, D:, E:, ...)
    for (drv, drv_node) in &drive_nodes {
        if builder.len() >= MAX_INDEXED_NODES {
            break;
        }
        walk_subtree_fast(
            &mut builder,
            *drv_node,
            drv,
            MAX_INDEXED_NODES,
            user_profile_lower.as_deref(),
            &existing_anchors,
        );
    }

    let elapsed_ms = t0.elapsed().as_millis() as u64;
    let index = builder.finish(elapsed_ms);
    crate::log_info(&format!(
        "FileIndex ready: nodes={} unique_names={} drives={} build_ms={}",
        index.total_nodes(),
        index.unique_names(),
        drives.join(","),
        elapsed_ms
    ));
    index
}

struct ResetBoolOnDrop(Arc<AtomicBool>);
impl Drop for ResetBoolOnDrop {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Thread-safe handle to the background whole-drive compact file index.
#[derive(Clone)]
pub struct FileIndexHandle {
    index: Arc<RwLock<CompactFileIndex>>,
    building: Arc<AtomicBool>,
    indexed_count: Arc<AtomicUsize>,
    build_ms: Arc<AtomicUsize>,
    build_gen: Arc<AtomicU64>,
}

impl Default for FileIndexHandle {
    fn default() -> Self {
        Self {
            index: Arc::new(RwLock::new(CompactFileIndex::default())),
            building: Arc::new(AtomicBool::new(false)),
            indexed_count: Arc::new(AtomicUsize::new(0)),
            build_ms: Arc::new(AtomicUsize::new(0)),
            build_gen: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl FileIndexHandle {
    pub fn is_building(&self) -> bool {
        self.building.load(Ordering::Acquire)
    }

    pub fn indexed_count(&self) -> usize {
        self.indexed_count.load(Ordering::Relaxed)
    }

    pub fn build_gen(&self) -> u64 {
        self.build_gen.load(Ordering::Acquire)
    }

    pub fn last_build_ms(&self) -> usize {
        self.build_ms.load(Ordering::Relaxed)
    }

    /// Trigger a low-priority background whole-drive index build (no-op if already running).
    pub fn trigger_rebuild(&self) {
        if self.building.swap(true, Ordering::AcqRel) {
            return;
        }
        let idx_arc = self.index.clone();
        let b_flag = self.building.clone();
        let count_arc = self.indexed_count.clone();
        let ms_arc = self.build_ms.clone();
        let gen_arc = self.build_gen.clone();
        let spawned = std::thread::Builder::new()
            .name("island-file-index".into())
            .spawn(move || {
                let _reset = ResetBoolOnDrop(b_flag);
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }
                let built = build_whole_drive_index();
                let n = built.total_nodes();
                let ms = built.build_ms as usize;
                if let Ok(mut guard) = idx_arc.write() {
                    *guard = built;
                }
                count_arc.store(n, Ordering::Relaxed);
                ms_arc.store(ms, Ordering::Relaxed);
                gen_arc.fetch_add(1, Ordering::Release);
            });
        if spawned.is_err() {
            self.building.store(false, Ordering::Release);
        }
    }

    /// Search files using Arke IPC if running (off-thread, zero UI re-entrancy) for general queries,
    /// falling back seamlessly to IslandNative's built-in compact SoA whole-drive index when Arke is
    /// absent, returns empty, or when explicit IslandNative filters (`ext:`, `size:`, `dm:`, `in:`) are used.
    /// Returns `(hits, engine_label, latency_ms)`.
    pub fn search(
        &self,
        raw_query: &str,
        now_unix_sec: u64,
        frecency: Option<&FrecencyStore>,
        limit: usize,
    ) -> (Vec<FileSearchHit>, &'static str, f32) {
        let t0 = Instant::now();
        let trimmed = raw_query.trim();
        let stripped = trimmed
            .strip_prefix("f ")
            .or_else(|| trimmed.strip_prefix("F "))
            .unwrap_or(trimmed)
            .trim();
        let parsed = FileQuery::parse(raw_query);

        if !stripped.is_empty() && !parsed.has_explicit_filter() && is_arke_running() {
            if let Some(mut hits) = arke_search_off_thread(stripped, limit) {
                if !hits.is_empty() {
                    if let Some(frec) = frecency {
                        for h in &mut hits {
                            h.score = h.score.saturating_add(frec.boost_score(&h.full_path, now_unix_sec));
                        }
                        hits.sort_by(|a, b| b.score.cmp(&a.score));
                    }
                    return (hits, "Arke IPC", t0.elapsed().as_secs_f32() * 1000.0);
                }
            }
        }

        let hits = self
            .index
            .read()
            .map(|idx| idx.search(raw_query, now_unix_sec, frecency, limit))
            .unwrap_or_default();
        (hits, "Indeks Lokal", t0.elapsed().as_secs_f32() * 1000.0)
    }
}

// =========================================================================
// Bounded Quick Preview Reader (Cloud-Placeholder, UNC & Secret-Safe)
// =========================================================================

#[derive(Debug, Clone, Default)]
pub struct FileQuickPreview {
    pub path: String,
    pub is_dir: bool,
    pub meta_line: String,
    pub parent_dir: String,
    pub lines: Vec<String>,
    pub image_bytes: Option<Vec<u8>>,
    pub image_dims: Option<(u32, u32)>,
}

const TEXT_PREVIEW_EXTS: &[&str] = &[
    "txt", "md", "rs", "toml", "json", "yml", "yaml", "xml", "csv", "log", "ps1", "bat", "cmd",
    "sh", "py", "js", "ts", "tsx", "jsx", "html", "css", "scss", "sql", "c", "h", "cpp", "hpp",
    "cs", "go", "java", "kt", "ini", "cfg", "conf", "gitignore",
];

const IMAGE_PREVIEW_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp"];

/// Returns `true` for credential/key/env files that must NEVER auto-render contents on screen.
pub fn is_sensitive_preview_path(path: &Path) -> bool {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "env" | "pem" | "key" | "p12" | "pfx" | "kdbx" | "jks" | "ppk" | "ovpn"
    ) {
        return true;
    }
    if fname == ".env"
        || fname.starts_with(".env.")
        || fname.ends_with(".env")
        || matches!(
            fname.as_str(),
            ".npmrc" | ".netrc" | ".pypirc" | "htpasswd" | ".htpasswd" | "shadow"
        )
        || fname.starts_with("id_rsa")
        || fname.starts_with("id_ed25519")
        || fname.starts_with("id_ecdsa")
        || fname.contains("secret")
        || fname.contains("credential")
        || fname.contains("password")
        || fname.contains("token")
    {
        return true;
    }
    false
}

/// Inspect image header dimensions without decompressing pixels (guards against PNG/JPEG decompression bombs).
fn probe_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG signature + IHDR chunk
    if bytes.len() >= 24 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    // BMP header
    if bytes.len() >= 26 && &bytes[..2] == b"BM" {
        let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]).unsigned_abs();
        let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).unsigned_abs();
        return Some((w, h));
    }
    // JPEG SOF0..SOF3 / SOF5..SOF7 / SOF9..SOF11 / SOF13..SOF15
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if marker == 0x00 || (0xD0..=0xD8).contains(&marker) {
                i += 2;
                continue;
            }
            let seg_len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if seg_len < 2 || i + 2 + seg_len > bytes.len() {
                break;
            }
            if matches!(
                marker,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            ) && seg_len >= 7
            {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some((w, h));
            }
            i += 2 + seg_len;
        }
    }
    None
}

pub fn build_file_quick_preview(path_str: &str, is_dir: bool) -> FileQuickPreview {
    let path = Path::new(path_str);
    let parent_dir = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let now_sec = (now_unix_ms().max(0) / 1000) as u64;

    // Never touch network UNC paths synchronously (avoids 15-30s SMB stalls on offline shares)
    if path_str.starts_with(r"\\") {
        return FileQuickPreview {
            path: path_str.to_string(),
            is_dir,
            meta_line: if is_dir { "Folder Jaringan" } else { "File Jaringan" }.into(),
            parent_dir,
            lines: vec!["Lokasi jaringan — tekan Enter untuk membuka".into()],
            image_bytes: None,
            image_dims: None,
        };
    }

    // Check Win32 attributes before opening so cloud placeholders (OneDrive Files On-Demand)
    // or offline reparse points NEVER trigger a surprise network download!
    let wide = to_wide(path_str);
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attrs != INVALID_FILE_ATTRIBUTES {
        let is_cloud_or_offline = (attrs
            & (FILE_ATTRIBUTE_OFFLINE.0
                | FILE_ATTR_RECALL_ON_OPEN
                | FILE_ATTR_RECALL_ON_DATA_ACCESS
                | FILE_ATTRIBUTE_REPARSE_POINT.0))
            != 0;
        if is_cloud_or_offline {
            return FileQuickPreview {
                path: path_str.to_string(),
                is_dir,
                meta_line: if is_dir { "Folder Cloud / Link" } else { "File Cloud / Link" }.into(),
                parent_dir,
                lines: vec!["Placeholder cloud/link — tekan Enter untuk membuka".into()],
                image_bytes: None,
                image_dims: None,
            };
        }
    }

    if is_dir {
        let mut count = 0usize;
        let mut lines = Vec::new();
        if let Ok(rd) = fs::read_dir(path) {
            for entry in rd.flatten() {
                count += 1;
                if lines.len() < 5 {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let sub_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    lines.push(if sub_dir {
                        format!("[DIR] {}", name)
                    } else {
                        name
                    });
                }
                if count >= 200 {
                    break;
                }
            }
        }
        let count_lbl = if count >= 200 {
            "200+ item".to_string()
        } else {
            format!("{} item", count)
        };
        if lines.is_empty() {
            lines.push("(Folder kosong atau tidak dapat diakses)".into());
        }
        return FileQuickPreview {
            path: path_str.to_string(),
            is_dir: true,
            meta_line: format!("Folder · {}", count_lbl),
            parent_dir,
            lines,
            image_bytes: None,
            image_dims: None,
        };
    }

    let meta = fs::metadata(path).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext_badge = if ext.is_empty() {
        "FILE".to_string()
    } else {
        ext.to_ascii_uppercase()
    };
    let rel = format_relative_mtime(mtime, now_sec);
    let meta_line = if rel.is_empty() {
        format!("{} · {}", ext_badge, format_file_size(size))
    } else {
        format!("{} · {} · {}", ext_badge, format_file_size(size), rel)
    };

    if is_sensitive_preview_path(path) {
        return FileQuickPreview {
            path: path_str.to_string(),
            is_dir: false,
            meta_line,
            parent_dir,
            lines: vec![
                "Pratinjau disembunyikan (file sensitif)".into(),
                "Tekan Enter untuk membuka di editor".into(),
            ],
            image_bytes: None,
            image_dims: None,
        };
    }

    // Bounded image thumbnail preview (<= 512 KB and <= 2048x2048 header dimensions -> zero bomb risk)
    if IMAGE_PREVIEW_EXTS.contains(&ext.as_str()) && size > 0 && size <= 512 * 1024 {
        if let Ok(bytes) = fs::read(path) {
            if let Some((w, h)) = probe_image_dimensions(&bytes) {
                if w > 0 && h > 0 && w <= 2048 && h <= 2048 {
                    return FileQuickPreview {
                        path: path_str.to_string(),
                        is_dir: false,
                        meta_line: format!("{} · {}×{}", meta_line, w, h),
                        parent_dir,
                        lines: Vec::new(),
                        image_bytes: Some(bytes),
                        image_dims: Some((w, h)),
                    };
                }
            }
        }
    }

    // Bounded UTF-8 text/code snippet preview (reads at most 2048 bytes, up to 5 lines)
    let mut lines = Vec::new();
    if TEXT_PREVIEW_EXTS.contains(&ext.as_str()) && size > 0 {
        if let Ok(mut f) = File::open(path) {
            let mut buf = vec![0u8; (size as usize).min(2048)];
            if let Ok(n) = f.read(&mut buf) {
                buf.truncate(n);
                if !buf.contains(&0) {
                    let s = String::from_utf8_lossy(&buf);
                    for raw_line in s.lines().take(5) {
                        let clean: String = raw_line
                            .replace('\t', "  ")
                            .chars()
                            .take(44)
                            .collect();
                        lines.push(clean);
                    }
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push(format!("Tipe: {}", ext_badge));
        lines.push(format!("Ukuran: {}", format_file_size(size)));
        if !parent_dir.is_empty() {
            lines.push(format!("Lokasi: {}", parent_dir));
        }
    }

    FileQuickPreview {
        path: path_str.to_string(),
        is_dir: false,
        meta_line,
        parent_dir,
        lines,
        image_bytes: None,
        image_dims: None,
    }
}

// =========================================================================
// Optional Arke Companion IPC Bridge (WM_COPYDATA 0x454B5241 — Always Off-Thread!)
// =========================================================================

pub fn find_arke_window() -> Option<HWND> {
    unsafe {
        let cls = to_wide("ArkeWindow");
        let Ok(h) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) else {
            return None;
        };
        if h.0.is_null() {
            None
        } else {
            Some(h)
        }
    }
}

pub fn is_arke_running() -> bool {
    find_arke_window().is_some()
}

struct ArkeReplyBuf {
    json: Option<String>,
}

static ARKE_IPC_CLASS_REG: Once = Once::new();

unsafe extern "system" fn arke_reply_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam.0 as *const CREATESTRUCTW;
        if !cs.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_COPYDATA {
        let cds = lparam.0 as *const COPYDATASTRUCT;
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ArkeReplyBuf;
        if !cds.is_null() && !ptr.is_null() && (*cds).dwData == ARKE_COPYDATA_MAGIC {
            let len = ((*cds).cbData as usize).min(2 * 1024 * 1024);
            if len > 0 && !(*cds).lpData.is_null() {
                let bytes = std::slice::from_raw_parts((*cds).lpData as *const u8, len);
                (*ptr).json = Some(String::from_utf8_lossy(bytes).into_owned());
            }
            return LRESULT(1);
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Low-level `WM_COPYDATA` send (MUST only be called from a dedicated worker thread, never UI thread!).
fn send_arke_api_request_on_worker(request_json: &str) -> Option<String> {
    let target = find_arke_window()?;
    let bytes = request_json.as_bytes();
    let cb_data = u32::try_from(bytes.len()).ok()?;

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls = to_wide("IslandNativeV3ArkeIpcClass");
        ARKE_IPC_CLASS_REG.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(arke_reply_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });

        // Raw pointer ownership transferred for the lifetime of reply_hwnd (zero Box noalias UB)
        let reply_ptr = Box::into_raw(Box::new(ArkeReplyBuf { json: None }));
        let Ok(reply_hwnd) = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR::null(),
            Default::default(),
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            hinst,
            Some(reply_ptr as *const c_void),
        ) else {
            let _ = Box::from_raw(reply_ptr);
            return None;
        };

        let cds = COPYDATASTRUCT {
            dwData: ARKE_COPYDATA_MAGIC,
            cbData: cb_data,
            lpData: bytes.as_ptr() as *mut c_void,
        };
        let mut res: usize = 0;
        let sent = SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(reply_hwnd.0 as usize),
            LPARAM(&cds as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            220,
            Some(&mut res),
        );
        let _ = DestroyWindow(reply_hwnd);
        let reply = Box::from_raw(reply_ptr);
        if sent.0 != 0 && res != 0 {
            reply.json
        } else {
            None
        }
    }
}

/// Query Arke's running whole-PC index off the UI thread (zero Win32 message re-entrancy).
pub fn arke_search_off_thread(query: &str, limit: usize) -> Option<Vec<FileSearchHit>> {
    let req = json!({
        "v": 1,
        "cmd": "search",
        "query": query,
        "limit": limit.clamp(1, 50),
        "scope": "computer",
    })
    .to_string();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("island-arke-ipc".into())
        .spawn(move || {
            let _ = tx.send(send_arke_api_request_on_worker(&req));
        })
        .ok()?;
    let raw = rx.recv_timeout(Duration::from_millis(260)).ok()??;
    let val: Value = serde_json::from_str(&raw).ok()?;
    if val.get("error").is_some() {
        return None;
    }
    let items = val
        .get("results")
        .or_else(|| val.get("items"))
        .and_then(Value::as_array)?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, it) in items.iter().enumerate() {
        let Some(full_path) = it.get("path").and_then(Value::as_str) else {
            continue;
        };
        let p = Path::new(full_path);
        let name = it
            .get("name")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| full_path.to_string())
            });
        let parent_dir = p
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let is_dir = it
            .get("is_dir")
            .and_then(Value::as_bool)
            .or_else(|| {
                it.get("kind")
                    .and_then(Value::as_str)
                    .map(|k| k == "folder" || k == "dir")
            })
            .unwrap_or(false);
        let size_bytes = it.get("size").and_then(Value::as_u64).unwrap_or(0);
        let mtime_unix_sec = it.get("mtime").and_then(Value::as_u64).unwrap_or(0);
        out.push(FileSearchHit {
            name,
            full_path: full_path.to_string(),
            parent_dir,
            is_dir,
            size_bytes,
            mtime_unix_sec,
            score: 400 - (idx as i32 * 5),
        });
    }
    Some(out)
}

fn arke_open_and_select_on_worker(full_path: &str, is_dir: bool) -> bool {
    let p = Path::new(full_path);
    let (dir, select_opt) = if is_dir {
        (full_path.to_string(), None)
    } else {
        let parent = p
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_else(|| full_path.to_string());
        let fname = p.file_name().map(|n| n.to_string_lossy().into_owned());
        (parent, fname)
    };
    let req = if let Some(fname) = select_opt {
        json!({
            "v": 1,
            "cmd": "open",
            "path": dir,
            "new_tab": true,
            "select": [fname],
        })
    } else {
        json!({
            "v": 1,
            "cmd": "open",
            "path": dir,
            "new_tab": true,
        })
    };
    send_arke_api_request_on_worker(&req.to_string())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| v.get("error").is_none())
        .unwrap_or(false)
}

/// Reveal/highlight a file or open a folder in Arke (if running) or native Win32 Shell
/// (`SHOpenFolderAndSelectItems` / `ShellExecuteW`) on a background thread — zero UI blocking,
/// zero command-line argument injection!
pub fn reveal_path_in_file_manager(full_path: &str, is_dir: bool) {
    let path_owned = full_path.trim().to_string();
    if path_owned.is_empty() || path_owned.contains('\0') {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("island-reveal-file".into())
        .spawn(move || {
            if is_arke_running() && arke_open_and_select_on_worker(&path_owned, is_dir) {
                return;
            }
            let p = Path::new(&path_owned);
            if !p.exists() {
                return;
            }
            unsafe {
                let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let wide = to_wide(&path_owned);
                if is_dir && p.is_dir() {
                    let verb = to_wide("open");
                    let _ = ShellExecuteW(
                        None,
                        PCWSTR(verb.as_ptr()),
                        PCWSTR(wide.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                } else {
                    let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
                    if !pidl.is_null() {
                        let _ = SHOpenFolderAndSelectItems(pidl, None, 0);
                        ILFree(Some(pidl));
                    }
                }
                if com_ok {
                    CoUninitialize();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_preview_reads_text_and_blocks_sensitive_env_files() {
        let tmp = std::env::temp_dir().join(format!("island-qp-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let fpath = tmp.join("sample.rs");
        fs::write(&fpath, "fn main() {\n    println!(\"hello\");\n}\n").unwrap();
        let env_path = tmp.join("prod.env");
        fs::write(&env_path, "API_SECRET=super-secret-value\n").unwrap();

        let p_file = build_file_quick_preview(&fpath.to_string_lossy(), false);
        assert!(!p_file.is_dir);
        assert!(p_file.meta_line.contains("RS"));
        assert_eq!(p_file.lines.first().map(String::as_str), Some("fn main() {"));

        let p_env = build_file_quick_preview(&env_path.to_string_lossy(), false);
        assert!(p_env.lines.iter().all(|l| !l.contains("super-secret-value")));
        assert!(p_env.lines.iter().any(|l| l.contains("sensitif")));

        let p_dir = build_file_quick_preview(&tmp.to_string_lossy(), true);
        assert!(p_dir.is_dir);
        assert!(p_dir.meta_line.contains("2 item"));
        assert!(p_dir.lines.iter().any(|l| l == "sample.rs"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
