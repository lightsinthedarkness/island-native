use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
    RunSystemAction,
    ToggleMute,
    OpenPanel,
    LaunchApp,
    AddTodo,
    SetVolume,
    CopyMath,
    WebSearch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub kind: CommandKind,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockAppItem {
    pub display_name: String,
    pub exe_path: String,
    pub hwnd: isize,
    pub is_running: bool,
    pub is_pinned: bool,
    pub is_foreground: bool,
}

const BUILT_INS: &[(&str, &str, &str, &str, CommandKind, &str)] = &[
    (
        "snip",
        "Screenshot Cepat (Snipping Tool)",
        "Ambil tangkapan layar Windows",
        "AKSI",
        CommandKind::RunSystemAction,
        "snip",
    ),
    (
        "screenshot",
        "Screenshot Cepat (Snipping Tool)",
        "Ambil tangkapan layar Windows",
        "AKSI",
        CommandKind::RunSystemAction,
        "snip",
    ),
    (
        "mic",
        "Mute / Unmute Mikrofon",
        "Matikan atau nyalakan mikrofon utama Windows",
        "PRIVASI",
        CommandKind::RunSystemAction,
        "mic",
    ),
    (
        "mute",
        "Mute / Unmute Audio",
        "Matikan atau nyalakan suara sistem",
        "AUDIO",
        CommandKind::ToggleMute,
        "",
    ),
    (
        "taskbar",
        "Toggle Taskbar Windows",
        "Tampilkan atau sembunyikan taskbar bawah",
        "SISTEM",
        CommandKind::RunSystemAction,
        "taskbar",
    ),
    (
        "settings",
        "Buka Pengaturan IslandNative v3",
        "Tema, Mode Dock, Notifikasi, Auto-Start",
        "APP",
        CommandKind::RunSystemAction,
        "settings",
    ),
    (
        "pengaturan",
        "Buka Pengaturan IslandNative v3",
        "Tema, Mode Dock, Notifikasi, Auto-Start",
        "APP",
        CommandKind::RunSystemAction,
        "settings",
    ),
    (
        "media",
        "Buka Panel Media",
        "Kontrol pemutar musik & lirik",
        "PANEL",
        CommandKind::OpenPanel,
        "1",
    ),
    (
        "sistem",
        "Buka Panel Sistem & Control Center",
        "CPU, GPU, RAM, Volume & Kecerahan",
        "PANEL",
        CommandKind::OpenPanel,
        "2",
    ),
    (
        "fokus",
        "Buka Focus Timer",
        "Mulai sesi Pomodoro 25 menit",
        "PANEL",
        CommandKind::OpenPanel,
        "3",
    ),
    (
        "shelf",
        "Buka File Shelf & Clipboard",
        "Riwayat file & teks tersalin",
        "PANEL",
        CommandKind::OpenPanel,
        "4",
    ),
    (
        "kalender",
        "Buka Kalender, Cuaca & To-Do",
        "Tanggal, cuaca lokal & daftar tugas",
        "PANEL",
        CommandKind::OpenPanel,
        "5",
    ),
    (
        "tray",
        "Buka Panel Tray & Notifikasi",
        "Riwayat notif & ikon tray Windows",
        "PANEL",
        CommandKind::OpenPanel,
        "6",
    ),
    (
        "notepad",
        "Buka Notepad",
        "Editor teks cepat Windows",
        "APP",
        CommandKind::LaunchApp,
        "notepad.exe",
    ),
    (
        "calc",
        "Buka Kalkulator Windows",
        "Aplikasi kalkulator sistem",
        "APP",
        CommandKind::LaunchApp,
        "calc.exe",
    ),
    (
        "terminal",
        "Buka Windows Terminal",
        "Shell PowerShell / Command Prompt",
        "APP",
        CommandKind::LaunchApp,
        "wt.exe",
    ),
];

struct MathParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos] == b' ' {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    lhs += self.parse_term()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    lhs *= self.parse_unary()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs.abs() < 1e-15 {
                        return None;
                    }
                    lhs /= rhs;
                }
                Some(b'%') => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs.abs() < 1e-15 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let val = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(val);
        }
        self.skip_ws();
        let start = self.pos;
        let mut has_dot = false;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() {
                self.pos += 1;
            } else if b == b'.' && !has_dot {
                has_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        s.parse::<f64>().ok()
    }
}

pub fn try_evaluate_math(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    if let Some(rest) = text.strip_prefix('=') {
        text = rest.trim();
    }
    if text.is_empty() || text.len() > 64 {
        return None;
    }
    let mut has_digit = false;
    let mut has_op = false;
    for b in text.bytes() {
        if b.is_ascii_digit() {
            has_digit = true;
        } else if matches!(b, b'+' | b'-' | b'*' | b'/' | b'%') {
            has_op = true;
        } else if !matches!(b, b' ' | b'(' | b')' | b'.') {
            return None;
        }
    }
    if !has_digit || !has_op {
        return None;
    }
    let mut parser = MathParser::new(text);
    let val = parser.parse_expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() || !val.is_finite() {
        return None;
    }
    if (val - val.round()).abs() < 1e-9 {
        Some(format!("{}", val.round() as i64))
    } else {
        let rounded = (val * 10000.0).round() / 10000.0;
        let s = format!("{:.4}", rounded);
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        Some(trimmed.to_string())
    }
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

pub fn evaluate_commands(raw_query: &str, apps: &[DockAppItem]) -> Vec<CommandResult> {
    let mut list = Vec::new();
    let text = raw_query.trim();
    if text.is_empty() {
        list.push(CommandResult {
            title: "Screenshot Cepat (Snipping Tool)".into(),
            subtitle: "Ambil tangkapan layar Windows · ketik 'snip'".into(),
            badge: "AKSI".into(),
            kind: CommandKind::RunSystemAction,
            payload: "snip".into(),
        });
        list.push(CommandResult {
            title: "Buka Panel Sistem & Control Center".into(),
            subtitle: "Atur Volume, Kecerahan & pantau CPU/GPU/RAM".into(),
            badge: "PANEL".into(),
            kind: CommandKind::OpenPanel,
            payload: "2".into(),
        });
        list.push(CommandResult {
            title: "Buka Kalender, Cuaca & To-Do".into(),
            subtitle: "Ketik 'todo <tugas>' untuk tambah tugas cepat".into(),
            badge: "PANEL".into(),
            kind: CommandKind::OpenPanel,
            payload: "5".into(),
        });
        list.push(CommandResult {
            title: "Toggle Taskbar Windows".into(),
            subtitle: "Sembunyikan / tampilkan taskbar (Ctrl+Alt+T)".into(),
            badge: "SISTEM".into(),
            kind: CommandKind::RunSystemAction,
            payload: "taskbar".into(),
        });
        return list;
    }

    let lower = text.to_ascii_lowercase();
    if lower.starts_with("todo ") || lower.starts_with("t ") {
        if let Some((_, rest)) = text.split_once(' ') {
            let task = rest.trim();
            if !task.is_empty() {
                list.push(CommandResult {
                    title: format!("Tambah To-Do: {}", task),
                    subtitle: "Simpan ke daftar tugas di panel Kalender".into(),
                    badge: "TO-DO".into(),
                    kind: CommandKind::AddTodo,
                    payload: task.to_string(),
                });
                return list;
            }
        }
    }

    if lower.starts_with("vol ") || lower.starts_with("volume ") {
        if let Some((_, rest)) = text.split_once(' ') {
            if let Ok(v) = rest.trim().trim_end_matches('%').parse::<i32>() {
                let clamped = v.clamp(0, 100);
                list.push(CommandResult {
                    title: format!("Atur Volume ke {}%", clamped),
                    subtitle: "Langsung ubah volume audio utama Windows".into(),
                    badge: "AUDIO".into(),
                    kind: CommandKind::SetVolume,
                    payload: clamped.to_string(),
                });
            }
        }
    }

    if let Some(formatted) = try_evaluate_math(text) {
        list.push(CommandResult {
            title: format!("= {}", formatted),
            subtitle: format!(
                "Hasil dari {} · Enter untuk salin ke Clipboard",
                text.trim_start_matches('=')
            ),
            badge: "HITUNG".into(),
            kind: CommandKind::CopyMath,
            payload: formatted,
        });
    }

    let mut seen_titles = HashSet::<String>::new();
    for &(kw, title, subtitle, badge, kind, payload) in BUILT_INS {
        if (contains_ignore_ascii_case(kw, text) || contains_ignore_ascii_case(title, text))
            && seen_titles.insert(title.to_ascii_lowercase())
        {
            list.push(CommandResult {
                title: title.into(),
                subtitle: subtitle.into(),
                badge: badge.into(),
                kind,
                payload: payload.into(),
            });
        }
        if list.len() >= 4 {
            break;
        }
    }

    if list.len() < 4 {
        for app in apps {
            let stem = std::path::Path::new(&app.exe_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if contains_ignore_ascii_case(&app.display_name, text)
                || contains_ignore_ascii_case(stem, text)
            {
                let title = if app.is_running {
                    format!("Fokus: {}", app.display_name)
                } else {
                    format!("Jalankan: {}", app.display_name)
                };
                if seen_titles.insert(title.to_ascii_lowercase()) {
                    list.push(CommandResult {
                        title,
                        subtitle: if app.is_running {
                            "Jendela sedang aktif".into()
                        } else {
                            app.exe_path.clone()
                        },
                        badge: if app.is_running { "AKTIF" } else { "APP" }.into(),
                        kind: CommandKind::LaunchApp,
                        payload: app.exe_path.clone(),
                    });
                }
            }
            if list.len() >= 4 {
                break;
            }
        }
    }

    if list.len() < 4 {
        let q = text.strip_prefix("? ").map(str::trim).unwrap_or(text);
        if !q.is_empty() {
            list.push(CommandResult {
                title: format!("Cari \"{}\" di Browser", q),
                subtitle: "Buka pencarian cepat di browser default".into(),
                badge: "WEB".into(),
                kind: CommandKind::WebSearch,
                payload: q.to_string(),
            });
        }
    }

    list.truncate(4);
    list
}
