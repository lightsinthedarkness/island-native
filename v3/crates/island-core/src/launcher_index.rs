use crate::command_palette::try_evaluate_math;
use crate::file_index::{
    format_file_size, format_relative_mtime, is_file_search_syntax, FileSearchHit, FrecencyStore,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherCategory {
    File,
    Folder,
    Window,
    Remote,
    Note,
    App,
    Tiling,
    System,
    Math,
    Shell,
    Web,
}

impl LauncherCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Folder => "Folder",
            Self::Window => "Jendela Aktif",
            Self::Remote => "Remote RDP/SSH",
            Self::Note => "Obsidian Note",
            Self::App => "Aplikasi",
            Self::Tiling => "Tiling WM",
            Self::System => "Sistem",
            Self::Math => "Hitung",
            Self::Shell => "Perintah",
            Self::Web => "Web",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteKind {
    Rdp,
    Ssh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedRemote {
    pub name: String,
    pub kind: RemoteKind,
    pub target: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedWindow {
    pub hwnd: isize,
    pub title: String,
    pub app_name: String,
    pub exe_path: String,
    pub is_foreground: bool,
}

/// Parse `~/.ssh/config` `Host` blocks into launchable SSH remote entries (skips wildcard patterns).
pub fn parse_ssh_config_hosts(content: &str) -> Vec<IndexedRemote> {
    let mut out = Vec::new();
    let mut cur_hosts: Vec<String> = Vec::new();
    let mut cur_hostname = String::new();
    let mut cur_user = String::new();

    let flush = |hosts: &mut Vec<String>,
                 hostname: &mut String,
                 user: &mut String,
                 out: &mut Vec<IndexedRemote>| {
        for alias in hosts.drain(..) {
            if !is_valid_ssh_alias(&alias) {
                continue;
            }
            if out
                .iter()
                .any(|e| e.kind == RemoteKind::Ssh && e.target.eq_ignore_ascii_case(&alias))
            {
                continue;
            }
            let detail = match (user.is_empty(), hostname.is_empty()) {
                (false, false) => format!("SSH · {}@{}", user, hostname),
                (true, false) => format!("SSH · {}", hostname),
                _ => "SSH · ~/.ssh/config".into(),
            };
            out.push(IndexedRemote {
                name: alias.clone(),
                kind: RemoteKind::Ssh,
                target: alias,
                subtitle: detail,
            });
        }
        hostname.clear();
        user.clear();
    };

    for raw in content.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        if key.eq_ignore_ascii_case("Host") {
            flush(&mut cur_hosts, &mut cur_hostname, &mut cur_user, &mut out);
            for pat in parts {
                if !pat.contains('*') && !pat.contains('?') && !pat.starts_with('!') {
                    cur_hosts.push(pat.to_string());
                }
            }
        } else if key.eq_ignore_ascii_case("Match") {
            flush(&mut cur_hosts, &mut cur_hostname, &mut cur_user, &mut out);
        } else if key.eq_ignore_ascii_case("HostName") {
            if let Some(v) = parts.next() {
                cur_hostname = v.to_string();
            }
        } else if key.eq_ignore_ascii_case("User") {
            if let Some(v) = parts.next() {
                cur_user = v.to_string();
            }
        }
    }
    flush(&mut cur_hosts, &mut cur_hostname, &mut cur_user, &mut out);
    out
}

pub fn is_valid_ssh_alias(alias: &str) -> bool {
    !alias.is_empty()
        && alias.len() <= 64
        && !alias.starts_with('-')
        && alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[derive(Debug, Clone)]
pub struct IndexedApp {
    pub name: String,
    pub target_path: String,
    pub subtitle: String,
    pub icon_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct LauncherEntry {
    pub title: String,
    pub subtitle: String,
    pub category: LauncherCategory,
    pub payload: String,
    pub icon_png: Option<Vec<u8>>,
    pub score: i32,
}

/// Crisp fuzzy subsequence + prefix scorer for Atelier Lens.
pub fn fuzzy_score(query_lower: &str, candidate: &str) -> Option<i32> {
    if query_lower.is_empty() {
        return Some(10);
    }
    let cand_l = candidate.to_ascii_lowercase();
    if cand_l == query_lower {
        return Some(500);
    }
    if cand_l.starts_with(query_lower) {
        return Some(350 - (cand_l.len() as i32).min(60));
    }
    if let Some(pos) = cand_l.find(query_lower) {
        let word_bonus = if pos == 0
            || matches!(cand_l.as_bytes().get(pos.saturating_sub(1)), Some(b' ' | b'-' | b'_'))
        {
            80
        } else {
            0
        };
        return Some(220 + word_bonus - (pos as i32).min(80));
    }
    // Ordered character subsequence match
    let mut q_chars = query_lower.chars();
    let mut cur = q_chars.next()?;
    let mut score = 80i32;
    let mut streak = 0i32;
    for ch in cand_l.chars() {
        if ch == cur {
            streak += 1;
            score += 12 + streak * 4;
            match q_chars.next() {
                Some(n) => cur = n,
                None => return Some(score),
            }
        } else {
            streak = 0;
        }
    }
    None
}

/// Legacy compatibility wrapper around `search_launcher_v4`.
pub fn search_launcher(
    query: &str,
    apps: &[IndexedApp],
    filter_idx: usize,
) -> Vec<LauncherEntry> {
    let mapped = match filter_idx {
        0 => 0,
        1 => 3,
        _ => 4,
    };
    search_launcher_v4(query, apps, &[], &[], mapped)
}

/// Backward-compatible wrapper around `search_launcher_v5`.
/// Legacy filter indices: `0 = Semua`, `1 = Jendela`, `2 = Remote`, `3 = Aplikasi`, `4 = Sistem`.
pub fn search_launcher_v4(
    query: &str,
    apps: &[IndexedApp],
    remotes: &[IndexedRemote],
    windows: &[IndexedWindow],
    filter_idx: usize,
) -> Vec<LauncherEntry> {
    let v5_filter = match filter_idx {
        0 => 0,
        1 => 2,
        2 => 3,
        3 => 4,
        _ => 5,
    };
    search_launcher_v5(query, apps, remotes, windows, &[], None, 0, v5_filter)
}

/// Evaluate Atelier Lens v5 search query across Whole-Drive Files, Running Windows, Remote RDP/SSH,
/// installed apps, Tiling WM & System commands, Math, Shell (`>`), Obsidian (`+`), and Web search,
/// boosted by exponential-decay Frecency ranking.
/// Filter indices: `0 = Semua`, `1 = File`, `2 = Jendela`, `3 = Remote`, `4 = Aplikasi`, `5 = Sistem`.
#[allow(clippy::too_many_arguments)]
pub fn search_launcher_v5(
    query: &str,
    apps: &[IndexedApp],
    remotes: &[IndexedRemote],
    windows: &[IndexedWindow],
    file_hits: &[FileSearchHit],
    frecency: Option<&FrecencyStore>,
    now_unix_sec: u64,
    filter_idx: usize,
) -> Vec<LauncherEntry> {
    let q = query.trim();
    let q_low = q.to_ascii_lowercase();
    let mut out = Vec::new();

    // Explicit Obsidian Quick Capture prefix: `+ ide baru`
    if let Some(note) = q.strip_prefix('+') {
        let n = note.trim();
        out.push(LauncherEntry {
            title: if n.is_empty() {
                "Catat cepat ke Obsidian Vault…".into()
            } else {
                format!("Simpan ke Obsidian: {}", n)
            },
            subtitle: "Append langsung ke Inbox/Quick-Notes-YYYY-MM-DD.md (0 MB RAM)".into(),
            category: LauncherCategory::Note,
            payload: n.to_string(),
            icon_png: None,
            score: 1000,
        });
        return out;
    }

    // Explicit shell command prefix: `> ipconfig`
    if let Some(cmd) = q.strip_prefix('>') {
        let c = cmd.trim();
        out.push(LauncherEntry {
            title: if c.is_empty() {
                "Jalankan perintah PowerShell / CMD…".into()
            } else {
                format!("Jalankan: {}", c)
            },
            subtitle: "Eksekusi perintah shell cepat".into(),
            category: LauncherCategory::Shell,
            payload: c.to_string(),
            icon_png: None,
            score: 1000,
        });
        return out;
    }

    // Explicit window-switcher prefix (`@ excel`) or file-search syntax (`f report` / `ext:pdf`)
    let (effective_filter, effective_q_low) = if let Some(win_q) = q.strip_prefix('@') {
        (2usize, win_q.trim().to_ascii_lowercase())
    } else if is_file_search_syntax(q) {
        (1usize, q_low)
    } else {
        (filter_idx, q_low)
    };

    // Inline math evaluator
    if !q.is_empty() && effective_filter == 0 {
        if let Some(formatted) = try_evaluate_math(q) {
            out.push(LauncherEntry {
                title: format!("= {}", formatted),
                subtitle: format!("Salin hasil dari {} ke clipboard", q),
                category: LauncherCategory::Math,
                payload: formatted,
                icon_png: None,
                score: 950,
            });
        }
    }

    // Built-in Tiling WM & Atelier Desktop actions
    let builtins: &[(&str, &str, LauncherCategory, &str)] = &[
        (
            "Screen OCR (Ekstrak Teks Layar)",
            "Blok area layar (gambar/RDP/PDF) untuk menyalin teks otomatis (Alt+Shift+O)",
            LauncherCategory::System,
            "sys:screen_ocr",
        ),
        (
            "Clipboard ke Plain Text",
            "Bersihkan format HTML/RTF dari isi clipboard saat ini untuk Excel/Notepad++",
            LauncherCategory::System,
            "sys:paste_plain",
        ),
        (
            "Bersihkan Cache Temp Windows",
            "Hapus file sementara tak terkunci di %TEMP% untuk melegakan Drive C:",
            LauncherCategory::System,
            "sys:clean_temp",
        ),
        (
            "Toggle Tiling Window Manager",
            "Aktifkan / matikan auto-tiling jendela (opsional)",
            LauncherCategory::Tiling,
            "tile:toggle",
        ),
        (
            "Ganti Layout Tiling (BSP / Tall / Grid / Monocle)",
            "Putar mode tata letak jendela otomatis",
            LauncherCategory::Tiling,
            "tile:cycle",
        ),
        (
            "Layout Tiling: BSP",
            "Binary Space Partition otomatis dengan gap rapi",
            LauncherCategory::Tiling,
            "tile:bsp",
        ),
        (
            "Layout Tiling: Tall (Master + Stack)",
            "Jendela utama di kiri, tumpukan di kanan",
            LauncherCategory::Tiling,
            "tile:tall",
        ),
        (
            "Layout Tiling: Grid",
            "Tata semua jendela dalam kisi seimbang",
            LauncherCategory::Tiling,
            "tile:grid",
        ),
        (
            "Layout Tiling: Monocle",
            "Fokus penuh satu jendela berjarak rapi",
            LauncherCategory::Tiling,
            "tile:monocle",
        ),
        (
            "Toggle Desktop Widgets (Atelier Canvas)",
            "Tampilkan / sembunyikan jam & monitor di wallpaper",
            LauncherCategory::System,
            "sys:widgets",
        ),
        (
            "Sinkronkan Aksen dari Wallpaper Aktif",
            "Ekstrak warna dominan wallpaper ke seluruh tema",
            LauncherCategory::System,
            "sys:sync_accent",
        ),
        (
            "Pengaturan IslandNative",
            "Buka jendela pengaturan tema, Notch, Dock, & Tiling",
            LauncherCategory::System,
            "sys:settings",
        ),
        (
            "Always On Top (Pin Jendela Aktif)",
            "Sematkan / lepas jendela aktif agar selalu di atas (Alt+Shift+P)",
            LauncherCategory::System,
            "sys:pin_top",
        ),
        (
            "Keep Awake / Anti-Tidur (Caffeine)",
            "Cegah layar & PC tidur otomatis saat kerja/download (Alt+Shift+A)",
            LauncherCategory::System,
            "sys:awake",
        ),
        (
            "Color Picker (Ambil Kode #HEX Kursor)",
            "Salin warna piksel di bawah kursor ke clipboard (Alt+Shift+C)",
            LauncherCategory::System,
            "sys:color_pick",
        ),
        (
            "Kunci Layar (Lock)",
            "Kunci sesi Windows sekarang",
            LauncherCategory::System,
            "power:lock",
        ),
        (
            "Mode Tidur (Sleep)",
            "Tidurkan PC hemat daya",
            LauncherCategory::System,
            "power:sleep",
        ),
        (
            "Restart Windows",
            "Mulai ulang sistem Windows",
            LauncherCategory::System,
            "power:restart",
        ),
        (
            "Matikan PC (Shutdown)",
            "Matikan daya komputer dengan aman",
            LauncherCategory::System,
            "power:shutdown",
        ),
    ];

    let allow_files = effective_filter == 0 || effective_filter == 1;
    let allow_windows = effective_filter == 0 || effective_filter == 2;
    let allow_remotes = effective_filter == 0 || effective_filter == 3;
    let allow_apps = effective_filter == 0 || effective_filter == 4;
    let allow_system = effective_filter == 0 || effective_filter == 5;

    if allow_files {
        if !file_hits.is_empty() {
            let cap = if effective_filter == 1 { 12 } else { 5 };
            for hit in file_hits.iter().take(cap) {
                let mut meta_parts = Vec::with_capacity(3);
                if hit.is_dir {
                    meta_parts.push("Folder".to_string());
                } else {
                    meta_parts.push(format_file_size(hit.size_bytes));
                }
                let rel = format_relative_mtime(hit.mtime_unix_sec, now_unix_sec);
                if !rel.is_empty() {
                    meta_parts.push(rel);
                }
                if !hit.parent_dir.is_empty() {
                    meta_parts.push(hit.parent_dir.clone());
                }
                out.push(LauncherEntry {
                    title: hit.name.clone(),
                    subtitle: meta_parts.join(" · "),
                    category: if hit.is_dir {
                        LauncherCategory::Folder
                    } else {
                        LauncherCategory::File
                    },
                    payload: hit.full_path.clone(),
                    icon_png: None,
                    score: if effective_filter == 1 {
                        hit.score + 40
                    } else {
                        hit.score
                    },
                });
            }
        } else if effective_filter == 1 && effective_q_low.is_empty() {
            if let Some(frec) = frecency {
                for (rank, entry) in frec.top_recent_paths(now_unix_sec, 10).into_iter().enumerate()
                {
                    let parent = std::path::Path::new(&entry.key)
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let rel = format_relative_mtime(entry.last_unix_sec, now_unix_sec);
                    let sub = if !rel.is_empty() && !parent.is_empty() {
                        format!("Sering dibuka · {} · {}", rel, parent)
                    } else if !parent.is_empty() {
                        format!("Sering dibuka · {}", parent)
                    } else {
                        "Sering dibuka".into()
                    };
                    out.push(LauncherEntry {
                        title: if entry.label.trim().is_empty() {
                            entry.key.clone()
                        } else {
                            entry.label
                        },
                        subtitle: sub,
                        category: if entry.is_dir {
                            LauncherCategory::Folder
                        } else {
                            LauncherCategory::File
                        },
                        payload: entry.key,
                        icon_png: None,
                        score: 260 - (rank as i32) * 8,
                    });
                }
            }
        }
    }

    if allow_windows {
        for w in windows {
            let score_opt = if effective_q_low.is_empty() {
                // Prioritize non-foreground active windows (so user can switch with 1 keypress)
                Some(if effective_filter == 2 {
                    if w.is_foreground { 140 } else { 220 }
                } else if w.is_foreground {
                    25
                } else {
                    45
                })
            } else {
                fuzzy_score(&effective_q_low, &w.title)
                    .or_else(|| fuzzy_score(&effective_q_low, &w.app_name).map(|s| s - 15))
                    .map(|s| s + 35)
            };
            if let Some(sc) = score_opt {
                let sub = if w.is_foreground {
                    format!("{} · Sedang aktif", w.app_name)
                } else {
                    format!("{} · Klik/Enter untuk fokus", w.app_name)
                };
                out.push(LauncherEntry {
                    title: w.title.clone(),
                    subtitle: sub,
                    category: LauncherCategory::Window,
                    payload: w.hwnd.to_string(),
                    icon_png: None,
                    score: sc,
                });
            }
        }
    }

    if allow_remotes {
        let wants_rdp = effective_q_low == "rdp" || effective_q_low.starts_with("rdp ");
        let wants_ssh = effective_q_low == "ssh" || effective_q_low.starts_with("ssh ");
        let rem_q = if let Some(rest) = effective_q_low.strip_prefix("rdp ") {
            rest.trim()
        } else if let Some(rest) = effective_q_low.strip_prefix("ssh ") {
            rest.trim()
        } else if effective_q_low == "rdp" || effective_q_low == "ssh" {
            ""
        } else {
            effective_q_low.as_str()
        };

        for r in remotes {
            if wants_rdp && r.kind != RemoteKind::Rdp {
                continue;
            }
            if wants_ssh && r.kind != RemoteKind::Ssh {
                continue;
            }
            let score_opt = if rem_q.is_empty() {
                if effective_filter == 3 || wants_rdp || wants_ssh {
                    Some(210)
                } else {
                    Some(18)
                }
            } else {
                fuzzy_score(rem_q, &r.name)
                    .or_else(|| fuzzy_score(rem_q, &r.subtitle).map(|s| s - 25))
                    .map(|s| s + 30)
            };
            if let Some(sc) = score_opt {
                let prefix = match r.kind {
                    RemoteKind::Rdp => "rdp:",
                    RemoteKind::Ssh => "ssh:",
                };
                let payload = format!("{}{}", prefix, r.target);
                let boost = frecency
                    .map(|f| f.boost_score(&payload, now_unix_sec))
                    .unwrap_or(0);
                out.push(LauncherEntry {
                    title: r.name.clone(),
                    subtitle: r.subtitle.clone(),
                    category: LauncherCategory::Remote,
                    payload,
                    icon_png: None,
                    score: sc + boost,
                });
            }
        }
    }

    if allow_apps {
        for app in apps {
            if let Some(sc) = fuzzy_score(&effective_q_low, &app.name) {
                let boost = frecency
                    .map(|f| f.boost_score(&app.target_path, now_unix_sec))
                    .unwrap_or(0);
                out.push(LauncherEntry {
                    title: app.name.clone(),
                    subtitle: app.subtitle.clone(),
                    category: LauncherCategory::App,
                    payload: app.target_path.clone(),
                    icon_png: app.icon_png.clone(),
                    score: sc + 20 + boost, // slight preference for installed apps + frecency
                });
            }
        }
    }

    if allow_system {
        for (title, sub, cat, payload) in builtins {
            let sc = if effective_q_low.is_empty() {
                Some(if effective_filter == 5 { 100 } else { 5 })
            } else {
                fuzzy_score(&effective_q_low, title)
                    .or_else(|| fuzzy_score(&effective_q_low, sub).map(|s| s - 30))
            };
            if let Some(score) = sc {
                out.push(LauncherEntry {
                    title: (*title).to_string(),
                    subtitle: (*sub).to_string(),
                    category: cat.clone(),
                    payload: (*payload).to_string(),
                    icon_png: None,
                    score,
                });
            }
        }
    }

    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
    out.truncate(12);

    if !q.is_empty() && out.len() < 4 && effective_filter == 0 {
        out.push(LauncherEntry {
            title: format!("Cari \"{}\" di Google", q),
            subtitle: "Buka pencarian web di browser utama".into(),
            category: LauncherCategory::Web,
            payload: q.to_string(),
            icon_png: None,
            score: 1,
        });
    }
    out
}
