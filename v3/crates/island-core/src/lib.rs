//! Pure Rust core for IslandNative v3 (no Win32 dependencies).

pub mod bot;
pub mod command_palette;
pub mod fft;
pub mod desktop_notes;
pub mod geometry;
pub mod launcher_index;
pub mod motion;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ClipboardEntry {
    pub text: String,
    pub copied_at: String,
    #[serde(default)]
    pub is_pinned: bool,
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

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HardwareSnapshot {
    pub cpu_load: f32,
    pub cpu_temp: Option<f32>,
    pub gpu_load: f32,
    pub gpu_temp: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub battery_percent: i32,
    pub is_charging: bool,
    pub has_battery: bool,
    pub wifi_online: bool,
    pub clock_text: String,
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
