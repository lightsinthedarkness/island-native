use crate::i18n::AppLanguage;
use crate::tiling::TileLayout;
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[repr(u8)]
pub enum VisualThemeStyle {
    #[default]
    FluentMica = 0,
    ObsidianGlass = 1,
    PrecisionTelemetry = 2,
}

impl<'de> Deserialize<'de> for VisualThemeStyle {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(1) => Ok(Self::ObsidianGlass),
                Some(2) => Ok(Self::PrecisionTelemetry),
                _ => Ok(Self::FluentMica),
            },
            serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
                "obsidianglass" => Ok(Self::ObsidianGlass),
                "precisiontelemetry" => Ok(Self::PrecisionTelemetry),
                _ => Ok(Self::FluentMica),
            },
            _ => Ok(Self::FluentMica),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[repr(u8)]
pub enum NotchPlacementStyle {
    #[default]
    Floating = 0,
    Attached = 1,
}

impl<'de> Deserialize<'de> for NotchPlacementStyle {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(1) => Ok(Self::Attached),
                _ => Ok(Self::Floating),
            },
            serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
                "attached" => Ok(Self::Attached),
                _ => Ok(Self::Floating),
            },
            _ => Ok(Self::Floating),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[repr(u8)]
pub enum BotMascotStyle {
    #[default]
    AutoSquad = 0,
    LavenderMusic = 1,
    MintExplorer = 2,
    PeachWizard = 3,
    SkyStarGlasses = 4,
    ButterGoggles = 5,
    LilacBeanie = 6,
    ClassicFluent = 7,
}

impl<'de> Deserialize<'de> for BotMascotStyle {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(1) => Ok(Self::LavenderMusic),
                Some(2) => Ok(Self::MintExplorer),
                Some(3) => Ok(Self::PeachWizard),
                Some(4) => Ok(Self::SkyStarGlasses),
                Some(5) => Ok(Self::ButterGoggles),
                Some(6) => Ok(Self::LilacBeanie),
                Some(7) => Ok(Self::ClassicFluent),
                _ => Ok(Self::AutoSquad),
            },
            serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
                "lavendermusic" => Ok(Self::LavenderMusic),
                "mintexplorer" => Ok(Self::MintExplorer),
                "peachwizard" => Ok(Self::PeachWizard),
                "skystarglasses" => Ok(Self::SkyStarGlasses),
                "buttergoggles" => Ok(Self::ButterGoggles),
                "lilacbeanie" => Ok(Self::LilacBeanie),
                "classicfluent" => Ok(Self::ClassicFluent),
                _ => Ok(Self::AutoSquad),
            },
            _ => Ok(Self::AutoSquad),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[repr(u8)]
pub enum DockBehaviorMode {
    Fixed = 0,
    #[default]
    AutoHide = 1,
    Peek = 2,
}

impl<'de> Deserialize<'de> for DockBehaviorMode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(0) => Ok(Self::Fixed),
                Some(2) => Ok(Self::Peek),
                _ => Ok(Self::AutoHide),
            },
            serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
                "fixed" => Ok(Self::Fixed),
                "peek" => Ok(Self::Peek),
                _ => Ok(Self::AutoHide),
            },
            _ => Ok(Self::AutoHide),
        }
    }
}

/// Design tokens for macOS Sequoia / Dynamic Island rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemePalette {
    pub surface_hex: String,
    pub card_hex: String,
    pub card_elevated_hex: String,
    pub border_hex: String,
    pub text_hex: String,
    pub secondary_hex: String,
    pub tertiary_hex: String,
    pub accent_hex: String,
    pub green_hex: String,
    pub orange_hex: String,
    pub red_hex: String,
    pub yellow_hex: String,
    pub purple_hex: String,
    pub pill_radius: f32,
    pub card_radius: f32,
    pub dock_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    pub visual_style: VisualThemeStyle,
    pub notch_style: NotchPlacementStyle,
    pub accent_hex: String,
    pub notch_visible: bool,
    pub notch_auto_hide: bool,
    pub dock_visible: bool,
    pub bot_only_idle: bool,
    pub bot_mascot: BotMascotStyle,
    pub audio_fft_enabled: bool,
    pub iphone_notif_compact_phase: bool,
    pub split_live_activity_enabled: bool,
    pub auto_hide_fullscreen: bool,
    pub dock_window_preview: bool,
    pub replace_taskbar: bool,
    pub dock_behavior: DockBehaviorMode,
    pub start_with_windows: bool,
    pub living_bot_enabled: bool,
    pub wellness_reminder_enabled: bool,
    pub device_alerts_enabled: bool,
    pub sfx_enabled: bool,
    pub lyrics_enabled: bool,
    pub notif_expand_seconds: f64,
    pub notif_compact_seconds: f64,
    pub spring_speed: f64,
    pub notch_opacity: f64,
    pub dock_pins: Vec<String>,
    // v4 Atelier Desktop Environment fields (all serde-defaulted for lossless v3 migration)
    pub tiling_enabled: bool,
    pub tiling_auto_tile_new_windows: bool,
    pub tiling_layout: TileLayout,
    pub tiling_outer_gap: i32,
    pub tiling_inner_gap: i32,
    pub tiling_master_ratio: f64,
    pub tiling_float_exes: Vec<String>,
    pub desktop_widgets_enabled: bool,
    pub widget_pos_x: i32,
    pub widget_pos_y: i32,
    pub dynamic_wallpaper_accent: bool,
    pub active_theme_id: String,
    pub atelier_wallpaper_enabled: bool,
    pub clean_desktop_icons: bool,
    pub desktop_notes_enabled: bool,
    pub live_bg_anim_enabled: bool,
    pub desktop_notes_x: i32,
    pub desktop_notes_y: i32,
    pub notes_apps_x: i32,
    pub notes_apps_y: i32,
    pub notes_docs_x: i32,
    pub notes_docs_y: i32,
    pub notes_folders_x: i32,
    pub notes_folders_y: i32,
    pub original_wallpaper_backup: String,
    pub login_intro_enabled: bool,
    pub auto_studio_lock_idle_sec: u32,
    pub pinned_note_paths: Vec<String>,
    pub custom_wallpaper_path: String,
    pub language: AppLanguage,
    // v4.2 Argus-inspired clean-room Windows optimization settings (serde-defaulted)
    pub ops_auto_trim_enabled: bool,
    pub ops_ram_trim_threshold_pct: u8,
    pub ops_ram_trim_cooldown_sec: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            visual_style: VisualThemeStyle::FluentMica,
            notch_style: NotchPlacementStyle::Floating,
            accent_hex: "#0A84FF".to_string(),
            notch_visible: true,
            notch_auto_hide: true,
            dock_visible: true,
            bot_only_idle: false,
            bot_mascot: BotMascotStyle::AutoSquad,
            audio_fft_enabled: true,
            iphone_notif_compact_phase: true,
            split_live_activity_enabled: true,
            auto_hide_fullscreen: true,
            dock_window_preview: true,
            replace_taskbar: false,
            dock_behavior: DockBehaviorMode::AutoHide,
            start_with_windows: true,
            living_bot_enabled: true,
            wellness_reminder_enabled: true,
            device_alerts_enabled: true,
            sfx_enabled: true,
            lyrics_enabled: true,
            notif_expand_seconds: 4.2,
            notif_compact_seconds: 4.5,
            spring_speed: 1.0,
            notch_opacity: 0.96,
            dock_pins: Vec::new(),
            tiling_enabled: false,
            tiling_auto_tile_new_windows: false,
            tiling_layout: TileLayout::Bsp,
            tiling_outer_gap: 12,
            tiling_inner_gap: 10,
            tiling_master_ratio: 0.56,
            tiling_float_exes: Vec::new(),
            desktop_widgets_enabled: true,
            widget_pos_x: -1,
            widget_pos_y: -1,
            dynamic_wallpaper_accent: true,
            active_theme_id: "obsidian-atelier".to_string(),
            atelier_wallpaper_enabled: true,
            clean_desktop_icons: true,
            desktop_notes_enabled: true,
            live_bg_anim_enabled: true,
            desktop_notes_x: -1,
            desktop_notes_y: 52,
            notes_apps_x: -1,
            notes_apps_y: -1,
            notes_docs_x: -1,
            notes_docs_y: -1,
            notes_folders_x: -1,
            notes_folders_y: -1,
            original_wallpaper_backup: String::new(),
            login_intro_enabled: true,
            auto_studio_lock_idle_sec: 0,
            pinned_note_paths: Vec::new(),
            custom_wallpaper_path: String::new(),
            language: AppLanguage::Id,
            ops_auto_trim_enabled: false,
            ops_ram_trim_threshold_pct: crate::ops_opt::DEFAULT_RAM_TRIM_THRESHOLD_PCT,
            ops_ram_trim_cooldown_sec: crate::ops_opt::DEFAULT_RAM_TRIM_COOLDOWN_SEC,
        }
    }
}

impl AppSettings {
    /// macOS Sequoia / real Dynamic Island palette (solid #000000 island, #1C1C1E/#2C2C2E cards).
    pub fn palette(&self) -> ThemePalette {
        let accent = if self.accent_hex.starts_with('#') {
            self.accent_hex.clone()
        } else {
            "#0A84FF".to_string()
        };
        ThemePalette {
            surface_hex: "#000000".to_string(),
            card_hex: "#1C1C1E".to_string(),
            card_elevated_hex: "#2C2C2E".to_string(),
            border_hex: "#0FFFFFFF".to_string(),
            text_hex: "#FFFFFF".to_string(),
            secondary_hex: "#98989D".to_string(),
            tertiary_hex: "#636366".to_string(),
            accent_hex: accent,
            green_hex: "#30D158".to_string(),
            orange_hex: "#FF9F0A".to_string(),
            red_hex: "#FF453A".to_string(),
            yellow_hex: "#FFD60A".to_string(),
            purple_hex: "#BF5AF2".to_string(),
            pill_radius: 17.0,
            card_radius: 28.0,
            dock_radius: 20.0,
        }
    }

    pub fn normalize(&mut self) {
        if self.accent_hex.trim().is_empty() || !self.accent_hex.starts_with('#') {
            self.accent_hex = "#0A84FF".to_string();
        }
        self.notif_expand_seconds = self.notif_expand_seconds.clamp(2.0, 15.0);
        self.notif_compact_seconds = self.notif_compact_seconds.clamp(1.5, 15.0);
        self.spring_speed = self.spring_speed.clamp(0.5, 2.0);
        self.notch_opacity = self.notch_opacity.clamp(0.65, 1.0);
        self.tiling_outer_gap = self.tiling_outer_gap.clamp(0, 48);
        self.tiling_inner_gap = self.tiling_inner_gap.clamp(0, 36);
        self.tiling_master_ratio = self.tiling_master_ratio.clamp(0.35, 0.72);
        if self.active_theme_id.trim().is_empty() {
            self.active_theme_id = "obsidian-atelier".to_string();
        }
        if self.auto_studio_lock_idle_sec > 0 {
            self.auto_studio_lock_idle_sec = self.auto_studio_lock_idle_sec.clamp(30, 86_400);
        }
        let trimmed_wp = self.custom_wallpaper_path.trim();
        if trimmed_wp.len() != self.custom_wallpaper_path.len() {
            self.custom_wallpaper_path = trimmed_wp.to_string();
        }
        self.ops_ram_trim_threshold_pct =
            crate::ops_opt::clamp_trim_threshold_pct(self.ops_ram_trim_threshold_pct);
        self.ops_ram_trim_cooldown_sec =
            crate::ops_opt::clamp_trim_cooldown_sec(self.ops_ram_trim_cooldown_sec);
    }

    /// Load v3 settings, migrating from v2-settings.json or legacy config.txt if v3 doesn't exist yet.
    pub fn load_with_migration(
        v3_path: &Path,
        v2_path: Option<&Path>,
        legacy_cfg_path: Option<&Path>,
    ) -> Self {
        if let Ok(raw) = fs::read_to_string(v3_path) {
            let clean = raw.trim_start_matches('\u{FEFF}');
            if let Ok(mut s) = serde_json::from_str::<Self>(clean) {
                s.normalize();
                return s;
            }
        }
        if let Some(p2) = v2_path {
            if let Ok(raw) = fs::read_to_string(p2) {
                let clean = raw.trim_start_matches('\u{FEFF}');
                if let Ok(mut s) = serde_json::from_str::<Self>(clean) {
                    s.normalize();
                    let _ = s.save_to(v3_path);
                    return s;
                }
            }
        }
        let mut s = Self::default();
        if let Some(cfg) = legacy_cfg_path {
            s.import_legacy_config(cfg);
        }
        s.normalize();
        s
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let mut cloned = self.clone();
        cloned.normalize();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        let body = serde_json::to_string_pretty(&cloned).map_err(std::io::Error::other)?;
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn import_legacy_config(&mut self, legacy_path: &Path) {
        let Ok(raw) = fs::read_to_string(legacy_path) else {
            return;
        };
        for line in raw.lines() {
            let line = line.trim();
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("dock.pins=") {
                let val = &line["dock.pins=".len()..];
                let mut seen = Vec::<String>::new();
                for part in val.split(';') {
                    let p = part.trim();
                    if !p.is_empty()
                        && !seen.iter().any(|x| x.eq_ignore_ascii_case(p))
                        && seen.len() < 14
                    {
                        seen.push(p.to_string());
                    }
                }
                self.dock_pins = seen;
            } else if lower.starts_with("notch.style=") {
                let val = line["notch.style=".len()..].trim();
                self.notch_style = if val.eq_ignore_ascii_case("attached") {
                    NotchPlacementStyle::Attached
                } else {
                    NotchPlacementStyle::Floating
                };
            } else if lower.starts_with("taskbar=") {
                let val = line["taskbar=".len()..].trim();
                self.replace_taskbar = val == "1" || val.eq_ignore_ascii_case("true");
            } else if lower.starts_with("dock.behavior=") {
                let val = line["dock.behavior=".len()..].trim().to_ascii_lowercase();
                self.dock_behavior = match val.as_str() {
                    "fixed" => DockBehaviorMode::Fixed,
                    "peek" => DockBehaviorMode::Peek,
                    _ => DockBehaviorMode::AutoHide,
                };
            }
        }
    }
}

/// Parse `#RRGGBB` or `#AARRGGBB` hex into `(r, g, b, a)` floats in `[0.0, 1.0]`.
pub fn parse_hex_rgba(hex: &str, fallback_alpha: f32) -> (f32, f32, f32, f32) {
    let s = hex.trim().trim_start_matches('#');
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0) as f32 / 255.0;
            let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0) as f32 / 255.0;
            let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0) as f32 / 255.0;
            (r, g, b, fallback_alpha.clamp(0.0, 1.0))
        }
        8 => {
            let a = u8::from_str_radix(&s[0..2], 16).unwrap_or(255) as f32 / 255.0;
            let r = u8::from_str_radix(&s[2..4], 16).unwrap_or(0) as f32 / 255.0;
            let g = u8::from_str_radix(&s[4..6], 16).unwrap_or(0) as f32 / 255.0;
            let b = u8::from_str_radix(&s[6..8], 16).unwrap_or(0) as f32 / 255.0;
            (r, g, b, a)
        }
        _ => (0.04, 0.52, 1.0, fallback_alpha.clamp(0.0, 1.0)),
    }
}
