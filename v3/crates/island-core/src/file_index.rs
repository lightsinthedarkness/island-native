//! Clean-room compact Structure-of-Arrays (SoA) whole-drive file index,
//! query filter parser (`ext:`, `size:`, `dm:`, `type:`, `in:`), and
//! exponential-decay Frecency ranking for Atelier Lens.

use crate::launcher_index::fuzzy_score;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

const PARENT_MASK: u32 = 0x3FFF_FFFF;
const NO_PARENT: u32 = PARENT_MASK;
const FLAG_DIR: u32 = 1 << 31;
const FLAG_HIDDEN: u32 = 1 << 30;
const SIZE_OVERFLOW_SENTINEL: u32 = u32::MAX;

/// 64-bit ASCII character presence bitmask for O(1) bitwise rejection before fuzzy scoring.
/// Non-ASCII characters are ignored so Unicode names are never falsely rejected.
#[inline]
pub fn ascii_char_mask(s: &str) -> u64 {
    let mut mask = 0u64;
    for b in s.bytes() {
        let bit = match b {
            b'a'..=b'z' => Some((b - b'a') as u32),
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'0'..=b'9' => Some(26 + (b - b'0') as u32),
            b'.' => Some(36),
            b'-' => Some(37),
            b'_' => Some(38),
            b' ' => Some(39),
            _ => None,
        };
        if let Some(k) = bit {
            mask |= 1u64 << k;
        }
    }
    mask
}

#[derive(Debug, Clone, Copy)]
struct NameEntry {
    offset: u32,
    len: u16,
    char_mask: u64,
}

#[derive(Debug, Clone, Copy)]
struct FileNode {
    parent_flags: u32,
    name_id: u32,
    size_u32: u32,
    mtime_sec: u32,
}

impl FileNode {
    #[inline]
    fn parent_id(self) -> Option<u32> {
        let p = self.parent_flags & PARENT_MASK;
        if p == NO_PARENT {
            None
        } else {
            Some(p)
        }
    }

    #[inline]
    fn is_dir(self) -> bool {
        (self.parent_flags & FLAG_DIR) != 0
    }

    #[inline]
    fn is_hidden(self) -> bool {
        (self.parent_flags & FLAG_HIDDEN) != 0
    }
}

/// Builder that interns distinct filenames into a single UTF-8 pool and drops its hash map on `finish()`.
pub struct FileIndexBuilder {
    pool: String,
    names: Vec<NameEntry>,
    intern_map: HashMap<String, u32>,
    nodes: Vec<FileNode>,
    large_sizes: HashMap<u32, u64>,
}

impl Default for FileIndexBuilder {
    fn default() -> Self {
        Self::with_capacity(16_384)
    }
}

impl FileIndexBuilder {
    pub fn with_capacity(est_nodes: usize) -> Self {
        Self {
            pool: String::with_capacity(est_nodes.saturating_mul(14).min(16 * 1024 * 1024)),
            names: Vec::with_capacity((est_nodes / 2).max(1024)),
            intern_map: HashMap::with_capacity((est_nodes / 2).max(1024)),
            nodes: Vec::with_capacity(est_nodes),
            large_sizes: HashMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn intern_name(&mut self, name: &str) -> Option<u32> {
        if name.is_empty() || name.len() > u16::MAX as usize {
            return None;
        }
        if let Some(&id) = self.intern_map.get(name) {
            return Some(id);
        }
        let offset = u32::try_from(self.pool.len()).ok()?;
        let id = u32::try_from(self.names.len()).ok()?;
        self.pool.push_str(name);
        self.names.push(NameEntry {
            offset,
            len: name.len() as u16,
            char_mask: ascii_char_mask(name),
        });
        self.intern_map.insert(name.to_string(), id);
        Some(id)
    }

    /// Add a node (`parent == None` for drive root like `"C:"`). Returns its node id.
    pub fn push_node(
        &mut self,
        parent: Option<u32>,
        name: &str,
        is_dir: bool,
        is_hidden: bool,
        size_bytes: u64,
        mtime_unix_sec: u64,
    ) -> Option<u32> {
        let idx = u32::try_from(self.nodes.len()).ok()?;
        if idx >= PARENT_MASK {
            return None;
        }
        let name_id = self.intern_name(name)?;
        let parent_bits = match parent {
            Some(p) if p < PARENT_MASK => p,
            _ => NO_PARENT,
        };
        let mut parent_flags = parent_bits;
        if is_dir {
            parent_flags |= FLAG_DIR;
        }
        if is_hidden {
            parent_flags |= FLAG_HIDDEN;
        }
        let size_u32 = if is_dir {
            0
        } else if size_bytes >= SIZE_OVERFLOW_SENTINEL as u64 {
            self.large_sizes.insert(idx, size_bytes);
            SIZE_OVERFLOW_SENTINEL
        } else {
            size_bytes as u32
        };
        let mtime_sec = mtime_unix_sec.min(u32::MAX as u64) as u32;
        self.nodes.push(FileNode {
            parent_flags,
            name_id,
            size_u32,
            mtime_sec,
        });
        Some(idx)
    }

    /// Freeze into an immutable, compact `CompactFileIndex` (drops the intern hash table to save RAM).
    pub fn finish(mut self, build_ms: u64) -> CompactFileIndex {
        self.pool.shrink_to_fit();
        self.names.shrink_to_fit();
        self.nodes.shrink_to_fit();
        self.large_sizes.shrink_to_fit();
        CompactFileIndex {
            pool: self.pool,
            names: self.names,
            nodes: self.nodes,
            large_sizes: self.large_sizes,
            build_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTypeFilter {
    Any,
    DirOnly,
    FileOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeCmp {
    Gt(u64),
    Lt(u64),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileQuery {
    pub terms: Vec<String>,
    pub exts: Vec<String>,
    pub in_dirs: Vec<String>,
    pub type_filter: Option<FileTypeFilter>,
    pub size_cmp: Option<SizeCmp>,
    pub modified_within_secs: Option<u64>,
}

impl FileQuery {
    pub fn parse(raw: &str) -> Self {
        let mut q = Self::default();
        let trimmed = raw.trim();
        // Strip leading explicit file-search prefix `f ` if present
        let body = if let Some(rest) = trimmed.strip_prefix("f ") {
            rest.trim()
        } else if let Some(rest) = trimmed.strip_prefix("F ") {
            rest.trim()
        } else {
            trimmed
        };

        // Tokenize respecting simple double-quoted segments (e.g. `in:"Program Files"`)
        let mut tokens: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        for ch in body.chars() {
            match ch {
                '"' => in_quotes = !in_quotes,
                c if c.is_whitespace() && !in_quotes => {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                }
                c => cur.push(c),
            }
        }
        if !cur.is_empty() {
            tokens.push(cur);
        }

        for tok in tokens {
            let low = tok.to_ascii_lowercase();
            if let Some(exts) = low.strip_prefix("ext:") {
                for e in exts.split(',').map(|x| x.trim().trim_start_matches('.')) {
                    if !e.is_empty() {
                        q.exts.push(e.to_string());
                    }
                }
            } else if let Some(tf) = low.strip_prefix("type:") {
                match tf {
                    "dir" | "folder" | "d" => q.type_filter = Some(FileTypeFilter::DirOnly),
                    "file" | "f" => q.type_filter = Some(FileTypeFilter::FileOnly),
                    _ => {}
                }
            } else if let Some(in_p) = low.strip_prefix("in:") {
                let clean = in_p.trim().trim_matches('"').replace('/', "\\");
                if !clean.is_empty() {
                    q.in_dirs.push(clean);
                }
            } else if let Some(sz) = low.strip_prefix("size:") {
                if let Some(cmp) = parse_size_cmp(sz) {
                    q.size_cmp = Some(cmp);
                }
            } else if let Some(dm) = low.strip_prefix("dm:") {
                let secs = match dm {
                    "today" | "hariini" | "1d" => Some(24 * 3600),
                    "week" | "minggu" | "7d" => Some(7 * 24 * 3600),
                    "month" | "bulan" | "30d" => Some(30 * 24 * 3600),
                    "year" | "tahun" | "365d" => Some(365 * 24 * 3600),
                    _ => None,
                };
                if secs.is_some() {
                    q.modified_within_secs = secs;
                }
            } else if !low.is_empty() {
                q.terms.push(low);
            }
        }
        q
    }

    pub fn has_explicit_filter(&self) -> bool {
        !self.exts.is_empty()
            || !self.in_dirs.is_empty()
            || self.type_filter.is_some()
            || self.size_cmp.is_some()
            || self.modified_within_secs.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && !self.has_explicit_filter()
    }
}

/// Returns `true` if raw launcher input uses explicit file-search prefix or filter syntax.
pub fn is_file_search_syntax(raw: &str) -> bool {
    let t = raw.trim();
    if t.starts_with("f ") || t.starts_with("F ") {
        return true;
    }
    let low = t.to_ascii_lowercase();
    low.split_whitespace().any(|tok| {
        tok.starts_with("ext:")
            || tok.starts_with("size:")
            || tok.starts_with("dm:")
            || tok.starts_with("type:")
            || tok.starts_with("in:")
    })
}

fn parse_size_cmp(s: &str) -> Option<SizeCmp> {
    let (is_gt, rest) = if let Some(r) = s.strip_prefix('>') {
        (true, r)
    } else if let Some(r) = s.strip_prefix('<') {
        (false, r)
    } else {
        (true, s)
    };
    let rest = rest.trim();
    let split = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    let num: f64 = rest[..split].parse().ok()?;
    if !num.is_finite() || num < 0.0 {
        return None;
    }
    let mult: f64 = match rest[split..].trim() {
        "" | "b" => 1.0,
        "k" | "kb" => 1024.0,
        "m" | "mb" => 1024.0 * 1024.0,
        "g" | "gb" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let bytes = (num * mult).round().clamp(0.0, u64::MAX as f64) as u64;
    Some(if is_gt {
        SizeCmp::Gt(bytes)
    } else {
        SizeCmp::Lt(bytes)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSearchHit {
    pub name: String,
    pub full_path: String,
    pub parent_dir: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub mtime_unix_sec: u64,
    pub score: i32,
}

#[derive(Debug, Default)]
pub struct CompactFileIndex {
    pool: String,
    names: Vec<NameEntry>,
    nodes: Vec<FileNode>,
    large_sizes: HashMap<u32, u64>,
    pub build_ms: u64,
}

impl CompactFileIndex {
    pub fn total_nodes(&self) -> usize {
        self.nodes.len()
    }

    pub fn unique_names(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    #[inline]
    fn name_str(&self, name_id: u32) -> &str {
        let Some(entry) = self.names.get(name_id as usize) else {
            return "";
        };
        let start = entry.offset as usize;
        let end = start + entry.len as usize;
        self.pool.get(start..end).unwrap_or("")
    }

    #[inline]
    fn node_size(&self, node_idx: u32, node: FileNode) -> u64 {
        if node.is_dir() {
            0
        } else if node.size_u32 == SIZE_OVERFLOW_SENTINEL {
            self.large_sizes.get(&node_idx).copied().unwrap_or(0)
        } else {
            node.size_u32 as u64
        }
    }

    fn reconstruct_path(&self, mut node_idx: u32) -> (String, String, u32) {
        let mut segs: Vec<&str> = Vec::with_capacity(8);
        let mut depth = 0u32;
        loop {
            let Some(&node) = self.nodes.get(node_idx as usize) else {
                break;
            };
            segs.push(self.name_str(node.name_id));
            depth += 1;
            match node.parent_id() {
                Some(p) if depth < 64 => node_idx = p,
                _ => break,
            }
        }
        segs.reverse();
        if segs.is_empty() {
            return (String::new(), String::new(), 0);
        }
        if segs.len() == 1 {
            let root = format!("{}\\", segs[0]);
            return (root.clone(), root, depth);
        }
        let parent = if segs.len() == 2 {
            format!("{}\\", segs[0])
        } else {
            segs[..segs.len() - 1].join("\\")
        };
        let full = segs.join("\\");
        (full, parent, depth)
    }

    /// Ultra-fast two-pass search:
    /// 1. Score each unique filename once (using 64-bit ASCII bitmask rejection).
    /// 2. Scan compact nodes in O(N), apply filters, and reconstruct full paths only for winners.
    pub fn search(
        &self,
        raw_query: &str,
        now_unix_sec: u64,
        frecency: Option<&FrecencyStore>,
        limit: usize,
    ) -> Vec<FileSearchHit> {
        let limit = limit.clamp(1, 100);
        let query = FileQuery::parse(raw_query);
        if self.nodes.is_empty() || query.is_empty() {
            return Vec::new();
        }

        // Pass 1: score each unique filename at most once
        let has_terms = !query.terms.is_empty();
        let mut name_scores: Vec<i32> = if has_terms || !query.exts.is_empty() {
            vec![i32::MIN; self.names.len()]
        } else {
            Vec::new()
        };

        if !name_scores.is_empty() {
            let req_mask = query
                .terms
                .iter()
                .fold(0u64, |acc, t| acc | ascii_char_mask(t));
            for (idx, entry) in self.names.iter().enumerate() {
                if has_terms && (entry.char_mask & req_mask) != req_mask {
                    continue;
                }
                let start = entry.offset as usize;
                let end = start + entry.len as usize;
                let name = self.pool.get(start..end).unwrap_or("");
                if !query.exts.is_empty() {
                    let ext_ok = name
                        .rsplit_once('.')
                        .map(|(_, e)| query.exts.iter().any(|want| e.eq_ignore_ascii_case(want)))
                        .unwrap_or(false);
                    if !ext_ok {
                        continue;
                    }
                }
                if !has_terms {
                    name_scores[idx] = 100;
                    continue;
                }
                let mut total = 0i32;
                let mut all_ok = true;
                for term in &query.terms {
                    if let Some(sc) = fuzzy_score(term, name) {
                        total = total.saturating_add(sc);
                    } else {
                        all_ok = false;
                        break;
                    }
                }
                if all_ok {
                    name_scores[idx] = total;
                }
            }
        }

        // Pass 2: walk compact nodes & maintain bounded top-K candidates
        let cutoff_mtime = query
            .modified_within_secs
            .map(|span| now_unix_sec.saturating_sub(span));
        let mut hits: Vec<FileSearchHit> = Vec::with_capacity(limit + 8);
        let mut min_score = i32::MIN;

        for (i, &node) in self.nodes.iter().enumerate() {
            // Skip bare drive root nodes ("C:")
            if node.parent_id().is_none() {
                continue;
            }
            let base_score = if !name_scores.is_empty() {
                let sc = name_scores[node.name_id as usize];
                if sc == i32::MIN {
                    continue;
                }
                sc
            } else {
                100
            };

            match query.type_filter {
                Some(FileTypeFilter::DirOnly) if !node.is_dir() => continue,
                Some(FileTypeFilter::FileOnly) if node.is_dir() => continue,
                _ => {}
            }
            if !query.exts.is_empty() && node.is_dir() {
                continue;
            }

            let mtime = node.mtime_sec as u64;
            if let Some(cutoff) = cutoff_mtime {
                if mtime < cutoff {
                    continue;
                }
            }

            let size = self.node_size(i as u32, node);
            if let Some(cmp) = query.size_cmp {
                if node.is_dir() {
                    continue;
                }
                match cmp {
                    SizeCmp::Gt(th) if size <= th => continue,
                    SizeCmp::Lt(th) if size >= th => continue,
                    _ => {}
                }
            }

            // Recency tie-breaker for filter-only queries (e.g. `ext:pdf dm:today`)
            let recency_bonus = if !has_terms && mtime > 0 {
                let age_days = (now_unix_sec.saturating_sub(mtime) / 86_400).min(365) as i32;
                (365 - age_days) / 2
            } else {
                0
            };
            let hidden_penalty = if node.is_hidden() { -40 } else { 0 };
            let upper_bound = base_score
                .saturating_add(recency_bonus)
                .saturating_add(hidden_penalty)
                .saturating_add(260);
            // Strictly `<` (never `<=`) so equal-score filter ties still compare mtime & name length!
            if hits.len() >= limit && upper_bound < min_score {
                continue;
            }

            let (full_path, parent_dir, depth) = self.reconstruct_path(i as u32);
            if !query.in_dirs.is_empty() {
                let low_path = parent_dir.to_ascii_lowercase();
                if !query.in_dirs.iter().all(|d| low_path.contains(d)) {
                    continue;
                }
            }

            let depth_penalty = (depth as i32).saturating_sub(3).clamp(0, 12) * 4;
            let frec_bonus = frecency
                .map(|f| f.boost_score(&full_path, now_unix_sec))
                .unwrap_or(0);
            let final_score = base_score
                .saturating_add(recency_bonus)
                .saturating_add(hidden_penalty)
                .saturating_sub(depth_penalty)
                .saturating_add(frec_bonus);

            if hits.len() >= limit && final_score < min_score {
                continue;
            }

            hits.push(FileSearchHit {
                name: self.name_str(node.name_id).to_string(),
                full_path,
                parent_dir,
                is_dir: node.is_dir(),
                size_bytes: size,
                mtime_unix_sec: mtime,
                score: final_score,
            });

            if hits.len() > limit * 2 {
                hits.sort_by(|a, b| {
                    b.score
                        .cmp(&a.score)
                        .then_with(|| b.mtime_unix_sec.cmp(&a.mtime_unix_sec))
                        .then_with(|| a.name.len().cmp(&b.name.len()))
                });
                hits.truncate(limit);
                min_score = hits.last().map(|h| h.score).unwrap_or(i32::MIN);
            }
        }

        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| b.mtime_unix_sec.cmp(&a.mtime_unix_sec))
                .then_with(|| a.name.len().cmp(&b.name.len()))
        });
        hits.truncate(limit);
        hits
    }
}

/// Human-friendly compact file size formatter (`240 B`, `18.4 KB`, `3.2 MB`, `1.45 GB`).
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

/// Human-friendly relative modified timestamp (`Baru saja`, `14 mnt lalu`, `3 jam lalu`, `5 hari lalu`).
pub fn format_relative_mtime(mtime_unix_sec: u64, now_unix_sec: u64) -> String {
    if mtime_unix_sec == 0 || now_unix_sec < mtime_unix_sec {
        return String::new();
    }
    let diff = now_unix_sec - mtime_unix_sec;
    if diff < 120 {
        "Baru saja".into()
    } else if diff < 3600 {
        format!("{} mnt lalu", diff / 60)
    } else if diff < 86_400 {
        format!("{} jam lalu", diff / 3600)
    } else if diff < 30 * 86_400 {
        format!("{} hari lalu", diff / 86_400)
    } else {
        format!("{} bln lalu", (diff / (30 * 86_400)).max(1))
    }
}

// =========================================================================
// Exponential-Decay Frecency Store (14-day half-life, cap 500 items)
// =========================================================================

pub const FRECENCY_HALF_LIFE_SECS: u64 = 14 * 24 * 60 * 60;
pub const FRECENCY_MAX_ITEMS: usize = 500;
pub const FRECENCY_FORGET_BELOW: f64 = 0.05;
pub const FRECENCY_REPEAT_GAP_SECS: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FrecencyKind {
    #[default]
    File,
    Folder,
    App,
    Remote,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrecencyEntry {
    pub key: String,
    pub label: String,
    pub is_dir: bool,
    #[serde(default)]
    pub kind: FrecencyKind,
    pub weight: f64,
    pub last_unix_sec: u64,
}

impl FrecencyEntry {
    pub fn decayed_weight(&self, now_unix_sec: u64) -> f64 {
        if !self.weight.is_finite() || self.weight <= 0.0 {
            return 0.0;
        }
        let elapsed = now_unix_sec.saturating_sub(self.last_unix_sec);
        let half_lives = elapsed as f64 / FRECENCY_HALF_LIFE_SECS as f64;
        self.weight * 0.5_f64.powf(half_lives)
    }
}

#[derive(Debug, Clone, Default)]
pub struct FrecencyStore {
    entries: HashMap<String, FrecencyEntry>,
}

fn is_local_drive_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

impl FrecencyStore {
    fn normalize_key(raw: &str) -> String {
        raw.trim().replace('/', "\\").to_ascii_lowercase()
    }

    pub fn load_from(path: &Path, now_unix_sec: u64) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let list: Vec<FrecencyEntry> = serde_json::from_str(&raw).unwrap_or_default();
        let mut store = Self::default();
        for mut e in list {
            if !e.weight.is_finite() || e.key.trim().is_empty() {
                continue;
            }
            if e.key.starts_with("rdp:") || e.key.starts_with("ssh:") {
                e.kind = FrecencyKind::Remote;
            } else if e.is_dir && e.kind == FrecencyKind::File {
                e.kind = FrecencyKind::Folder;
            }
            if e.decayed_weight(now_unix_sec) >= FRECENCY_FORGET_BELOW {
                store.entries.insert(Self::normalize_key(&e.key), e);
            }
        }
        store.prune(now_unix_sec);
        store
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut list: Vec<&FrecencyEntry> = self.entries.values().collect();
        list.sort_by(|a, b| {
            b.last_unix_sec
                .cmp(&a.last_unix_sec)
                .then_with(|| a.key.cmp(&b.key))
        });
        let json = serde_json::to_string_pretty(&list)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let seq = SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}.{}.tmp", std::process::id(), seq));
        std::fs::write(&tmp, json)?;
        if std::fs::rename(&tmp, path).is_err() {
            let copy_res = std::fs::copy(&tmp, path).map(|_| ());
            let _ = std::fs::remove_file(&tmp);
            copy_res?;
        }
        Ok(())
    }

    /// Record a visit to a file, folder, app, or remote target.
    pub fn record_visit(
        &mut self,
        raw_key: &str,
        label: &str,
        kind: FrecencyKind,
        now_unix_sec: u64,
    ) {
        let norm = Self::normalize_key(raw_key);
        if norm.is_empty() {
            return;
        }
        let is_dir = kind == FrecencyKind::Folder;
        if let Some(existing) = self.entries.get_mut(&norm) {
            if now_unix_sec.saturating_sub(existing.last_unix_sec) < FRECENCY_REPEAT_GAP_SECS {
                return;
            }
            let next_w = existing.decayed_weight(now_unix_sec) + 1.0;
            existing.weight = next_w;
            existing.last_unix_sec = now_unix_sec;
            if !label.trim().is_empty() {
                existing.label = label.to_string();
            }
            existing.is_dir = is_dir;
            existing.kind = kind;
        } else {
            self.entries.insert(
                norm,
                FrecencyEntry {
                    key: raw_key.to_string(),
                    label: label.to_string(),
                    is_dir,
                    kind,
                    weight: 1.0,
                    last_unix_sec: now_unix_sec,
                },
            );
        }
        self.prune(now_unix_sec);
    }

    fn prune(&mut self, now_unix_sec: u64) {
        self.entries
            .retain(|_, e| e.decayed_weight(now_unix_sec) >= FRECENCY_FORGET_BELOW);
        if self.entries.len() > FRECENCY_MAX_ITEMS {
            let mut ranked: Vec<(String, f64)> = self
                .entries
                .iter()
                .map(|(k, e)| (k.clone(), e.decayed_weight(now_unix_sec)))
                .collect();
            ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (k, _) in ranked.into_iter().skip(FRECENCY_MAX_ITEMS) {
                self.entries.remove(&k);
            }
        }
    }

    /// Bounded score boost (`0..=240`) so frequently/recently opened items rise cleanly to #1.
    pub fn boost_score(&self, raw_key: &str, now_unix_sec: u64) -> i32 {
        let norm = Self::normalize_key(raw_key);
        let Some(entry) = self.entries.get(&norm) else {
            return 0;
        };
        let w = entry.decayed_weight(now_unix_sec);
        if w <= 0.0 {
            0
        } else {
            ((w.ln_1p() * 75.0).round() as i32).clamp(0, 240)
        }
    }

    /// Return top frequent/recent local filesystem paths (strictly `File`/`Folder` on a local drive;
    /// never includes `rdp:`/`ssh:` remotes, `.exe`/`.lnk` app launches, or unreachable UNC shares).
    pub fn top_recent_paths(&self, now_unix_sec: u64, limit: usize) -> Vec<FrecencyEntry> {
        let mut items: Vec<(f64, FrecencyEntry)> = self
            .entries
            .values()
            .filter(|e| {
                matches!(e.kind, FrecencyKind::File | FrecencyKind::Folder)
                    && is_local_drive_path(&e.key)
            })
            .map(|e| (e.decayed_weight(now_unix_sec), e.clone()))
            .filter(|(w, _)| *w >= FRECENCY_FORGET_BELOW)
            .collect();
        items.sort_by(|a, b| b.0.total_cmp(&a.0));
        items.into_iter().take(limit).map(|(_, e)| e).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
