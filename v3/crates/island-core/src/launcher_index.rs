use crate::command_palette::try_evaluate_math;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherCategory {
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
            Self::App => "Aplikasi",
            Self::Tiling => "Tiling WM",
            Self::System => "Sistem",
            Self::Math => "Hitung",
            Self::Shell => "Perintah",
            Self::Web => "Web",
        }
    }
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

/// Evaluate Atelier Lens search query across installed apps, Tiling WM actions, Power/System commands, Math, Shell (`>`), and Web search.
pub fn search_launcher(
    query: &str,
    apps: &[IndexedApp],
    filter_idx: usize,
) -> Vec<LauncherEntry> {
    let q = query.trim();
    let q_low = q.to_ascii_lowercase();
    let mut out = Vec::new();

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

    // Inline math evaluator
    if !q.is_empty() {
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
            "Toggle Tiling Window Manager",
            "Aktifkan / matikan auto-tiling jendela (Alt+Shift+T)",
            LauncherCategory::Tiling,
            "tile:toggle",
        ),
        (
            "Ganti Layout Tiling (BSP / Tall / Grid / Monocle)",
            "Putar mode tata letak jendela otomatis (Alt+Shift+L)",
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

    let allow_apps = filter_idx == 0 || filter_idx == 1;
    let allow_tiling = filter_idx == 0 || filter_idx == 2;
    let allow_system = filter_idx == 0 || filter_idx == 3;

    if allow_apps {
        for app in apps {
            if let Some(sc) = fuzzy_score(&q_low, &app.name) {
                out.push(LauncherEntry {
                    title: app.name.clone(),
                    subtitle: app.subtitle.clone(),
                    category: LauncherCategory::App,
                    payload: app.target_path.clone(),
                    icon_png: app.icon_png.clone(),
                    score: sc + 20, // slight preference for installed apps
                });
            }
        }
    }

    for (title, sub, cat, payload) in builtins {
        let allowed = match cat {
            LauncherCategory::Tiling => allow_tiling,
            LauncherCategory::System => allow_system,
            _ => true,
        };
        if !allowed {
            continue;
        }
        let sc = if q_low.is_empty() {
            Some(if filter_idx > 0 { 100 } else { 5 })
        } else {
            fuzzy_score(&q_low, title).or_else(|| fuzzy_score(&q_low, sub).map(|s| s - 30))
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

    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
    out.truncate(9);

    if !q.is_empty() && out.len() < 4 && filter_idx == 0 {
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
