//! Pure Rust core for IslandNative v3 (no Win32 dependencies).

pub mod bot;
pub mod command_palette;
pub mod desktop_notes;
pub mod fft;
pub mod file_index;
pub mod geometry;
pub mod i18n;
pub mod launcher_index;
pub mod motion;
pub mod ops_opt;
pub mod parsers;
pub mod scene;
pub mod settings;
pub mod spring;
pub mod state_machine;
pub mod theme;
pub mod tiling;

use serde::{Deserialize, Serialize};

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ClipboardEntry {
    pub text: String,
    pub copied_at: String,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_image: bool,
    #[serde(default)]
    pub image_path: Option<String>,
    #[serde(default)]
    pub image_w: u32,
    #[serde(default)]
    pub image_h: u32,
}

/// Strip UTF-8 BOM, zero-width control chars, normalize CRLF -> LF, and trim trailing line spaces.
pub fn normalize_plain_text(raw: &str) -> String {
    let cleaned = raw
        .trim_start_matches('\u{FEFF}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines: Vec<String> = cleaned
        .lines()
        .map(|l| {
            l.chars()
                .filter(|&c| !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}'))
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();
    lines.join("\n").trim().to_string()
}

/// Filter clipboard entries case-insensitively while preserving original indices.
pub fn filter_clipboard_entries<'a>(
    items: &'a [ClipboardEntry],
    query: &str,
) -> Vec<(usize, &'a ClipboardEntry)> {
    let q = query.trim().to_ascii_lowercase();
    items
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            if q.is_empty() {
                return true;
            }
            if q == "img" || q == "image" || q == "gambar" || q == "screenshot" {
                if e.is_image {
                    return true;
                }
            }
            e.text.to_ascii_lowercase().contains(&q)
                || e.copied_at.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Format a timestamped Markdown bullet line for Obsidian Quick Capture.
pub fn format_obsidian_quick_note_line(hhmm: &str, raw_note: &str) -> Option<String> {
    let clean = normalize_plain_text(raw_note);
    if clean.is_empty() {
        return None;
    }
    let mut lines = clean.lines();
    let first = lines.next().unwrap_or("");
    let mut out = format!("- **{}** {}", hhmm, first);
    for rest in lines {
        out.push_str("\n  ");
        out.push_str(rest);
    }
    out.push('\n');
    Some(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfFileItem {
    pub full_path: String,
    pub file_name: String,
    pub extension: String,
    pub size_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeatherSnapshot {
    pub available: bool,
    pub temp_c: f64,
    pub condition: String,
    pub city: String,
    pub fetched_at_ms: i64,
}

impl Default for WeatherSnapshot {
    fn default() -> Self {
        Self {
            available: false,
            temp_c: 0.0,
            condition: "Memuat cuaca…".into(),
            city: "Jakarta".into(),
            fetched_at_ms: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VpnStatusSnapshot {
    pub globalprotect_up: bool,
    pub tailscale_up: bool,
    pub other_vpn_name: Option<String>,
}

impl VpnStatusSnapshot {
    pub fn any_active(&self) -> bool {
        self.globalprotect_up || self.tailscale_up || self.other_vpn_name.is_some()
    }

    pub fn short_badge(&self) -> String {
        match (self.globalprotect_up, self.tailscale_up) {
            (true, true) => "GP+TS".into(),
            (true, false) => "GP".into(),
            (false, true) => "TS".into(),
            (false, false) => {
                if self.other_vpn_name.is_some() {
                    "VPN".into()
                } else {
                    String::new()
                }
            }
        }
    }

    pub fn summary_label(&self) -> String {
        let mut parts = Vec::new();
        if self.globalprotect_up {
            parts.push("GlobalProtect".to_string());
        }
        if self.tailscale_up {
            parts.push("Tailscale".to_string());
        }
        if let Some(other) = &self.other_vpn_name {
            if !other.is_empty() {
                parts.push(other.clone());
            }
        }
        if parts.is_empty() {
            "VPN Nonaktif".into()
        } else {
            parts.join(" · ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessRamItem {
    pub pid: u32,
    pub name: String,
    pub instance_count: u32,
    pub ram_mb: u32,
    pub protected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppAudioSession {
    pub pid: u32,
    pub name: String,
    pub volume_percent: i32,
    pub is_muted: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRunState {
    Running,
    WaitingApproval,
    Done,
    Idle,
}

impl AgentRunState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Aktif",
            Self::WaitingApproval => "Izin",
            Self::Done => "Selesai",
            Self::Idle => "Siaga",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSessionItem {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub state: AgentRunState,
    pub hwnd: isize,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualDesktopSnapshot {
    pub current_idx: usize,
    pub count: usize,
}

impl Default for VirtualDesktopSnapshot {
    fn default() -> Self {
        Self {
            current_idx: 0,
            count: 1,
        }
    }
}

/// Parse Windows 11 `VirtualDesktopIDs` (concatenated 16-byte GUIDs) and `CurrentVirtualDesktop` (16-byte GUID).
pub fn parse_virtual_desktop_registry(ids_bytes: &[u8], cur_bytes: &[u8]) -> VirtualDesktopSnapshot {
    let total = ids_bytes.len() / 16;
    if total == 0 {
        return VirtualDesktopSnapshot::default();
    }
    let mut cur_idx = 0usize;
    if cur_bytes.len() == 16 {
        for i in 0..total {
            if &ids_bytes[i * 16..(i + 1) * 16] == cur_bytes {
                cur_idx = i;
                break;
            }
        }
    }
    VirtualDesktopSnapshot {
        current_idx: cur_idx,
        count: total,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapZoneKind {
    LeftHalf,
    RightHalf,
    Left60,
    Right40,
    Maximize,
}

impl SnapZoneKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::LeftHalf => "Kiri 50%",
            Self::RightHalf => "Kanan 50%",
            Self::Left60 => "Kiri 60%",
            Self::Right40 => "Kanan 40%",
            Self::Maximize => "Layar Penuh",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRectI {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// Determine which opt-in Shift+Drag Glass Snap Zone corresponds to cursor position inside `work`.
pub fn hit_test_snap_zone(work: ScreenRectI, cursor_x: i32, cursor_y: i32) -> Option<SnapZoneKind> {
    let w = work.width();
    let h = work.height();
    if w <= 0 || h <= 0 {
        return None;
    }
    if cursor_x < work.left || cursor_x >= work.right || cursor_y < work.top || cursor_y >= work.bottom {
        return None;
    }
    let rx = (cursor_x - work.left) as f32 / w as f32;
    let ry = (cursor_y - work.top) as f32 / h as f32;
    if rx < 0.28 {
        Some(SnapZoneKind::LeftHalf)
    } else if rx > 0.72 {
        Some(SnapZoneKind::RightHalf)
    } else if ry < 0.22 {
        Some(SnapZoneKind::Maximize)
    } else if rx < 0.50 {
        Some(SnapZoneKind::Left60)
    } else {
        Some(SnapZoneKind::Right40)
    }
}

/// Compute target physical pixel bounds (with crisp 8px outer gap) for a Shift+Drag Snap Zone.
pub fn compute_snap_zone_rect(work: ScreenRectI, zone: SnapZoneKind, gap: i32) -> ScreenRectI {
    let g = gap.clamp(0, 24);
    let inner_l = work.left + g;
    let inner_t = work.top + g;
    let inner_r = (work.right - g).max(inner_l + 100);
    let inner_b = (work.bottom - g).max(inner_t + 100);
    let inner_w = inner_r - inner_l;
    let half_gap = g / 2;
    match zone {
        SnapZoneKind::LeftHalf => ScreenRectI {
            left: inner_l,
            top: inner_t,
            right: inner_l + inner_w / 2 - half_gap,
            bottom: inner_b,
        },
        SnapZoneKind::RightHalf => ScreenRectI {
            left: inner_l + inner_w / 2 + half_gap,
            top: inner_t,
            right: inner_r,
            bottom: inner_b,
        },
        SnapZoneKind::Left60 => {
            let split = inner_l + ((inner_w as f32) * 0.60).round() as i32;
            ScreenRectI {
                left: inner_l,
                top: inner_t,
                right: split - half_gap,
                bottom: inner_b,
            }
        }
        SnapZoneKind::Right40 => {
            let split = inner_l + ((inner_w as f32) * 0.60).round() as i32;
            ScreenRectI {
                left: split + half_gap,
                top: inner_t,
                right: inner_r,
                bottom: inner_b,
            }
        }
        SnapZoneKind::Maximize => work,
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HardwareSnapshot {
    pub cpu_load: f32,
    pub cpu_temp: Option<f32>,
    pub gpu_load: f32,
    pub gpu_temp: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_free_gb: f32,
    pub disk_total_gb: f32,
    pub battery_percent: i32,
    pub is_charging: bool,
    pub has_battery: bool,
    pub wifi_online: bool,
    pub vpn: VpnStatusSnapshot,
    pub top_processes: Vec<ProcessRamItem>,
    pub clock_text: String,
}

impl HardwareSnapshot {
    pub fn ram_percent(&self) -> f32 {
        if self.ram_total_gb > 0.1 {
            (self.ram_used_gb / self.ram_total_gb * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    }

    pub fn is_ram_high(&self) -> bool {
        self.ram_percent() >= 85.0
    }

    pub fn is_disk_low(&self) -> bool {
        self.disk_total_gb > 0.1 && self.disk_free_gb < 10.0
    }

    pub fn has_guard_warning(&self) -> bool {
        self.is_ram_high() || self.is_disk_low()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaSnapshot {
    pub is_active: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub thumbnail_bytes: Option<Vec<u8>>,
    pub timeline_updated_ms: i64,
}

impl MediaSnapshot {
    pub fn live_position_sec(&self, now_ms: i64) -> f64 {
        if !self.is_playing || self.timeline_updated_ms <= 0 {
            return self.position_sec.clamp(0.0, self.duration_sec.max(0.0));
        }
        let elapsed = ((now_ms - self.timeline_updated_ms) as f64 / 1000.0).max(0.0);
        let p = self.position_sec + elapsed;
        if self.duration_sec > 0.0 {
            p.clamp(0.0, self.duration_sec)
        } else {
            p.max(0.0)
        }
    }
}
