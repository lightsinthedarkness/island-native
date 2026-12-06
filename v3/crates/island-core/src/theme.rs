use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// User-editable JSON theme stored under `%LOCALAPPDATA%\IslandNative\themes\*.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub surface_hex: String,
    pub card_hex: String,
    pub accent_hex: String,
    pub border_hex: String,
    pub text_hex: String,
    pub secondary_hex: String,
    pub widget_opacity: f32,
    pub corner_radius: f32,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self::obsidian_atelier()
    }
}

impl CustomTheme {
    pub fn obsidian_atelier() -> Self {
        Self {
            id: "obsidian-atelier".into(),
            name: "Obsidian Atelier".into(),
            surface_hex: "#0D0E11".into(),
            card_hex: "#17191F".into(),
            accent_hex: "#38BDF8".into(),
            border_hex: "#1FFFFFFF".into(),
            text_hex: "#F5F7FA".into(),
            secondary_hex: "#9CA3AF".into(),
            widget_opacity: 0.78,
            corner_radius: 22.0,
        }
    }

    pub fn nordic_frost() -> Self {
        Self {
            id: "nordic-frost".into(),
            name: "Nordic Frost".into(),
            surface_hex: "#131922".into(),
            card_hex: "#1D2633".into(),
            accent_hex: "#7DD3FC".into(),
            border_hex: "#26E0F2FE".into(),
            text_hex: "#F0F9FF".into(),
            secondary_hex: "#94A3B8".into(),
            widget_opacity: 0.80,
            corner_radius: 20.0,
        }
    }

    pub fn sakura_dusk() -> Self {
        Self {
            id: "sakura-dusk".into(),
            name: "Sakura Dusk".into(),
            surface_hex: "#141019".into(),
            card_hex: "#211A29".into(),
            accent_hex: "#FB7185".into(),
            border_hex: "#24FFE4E6".into(),
            text_hex: "#FFF1F2".into(),
            secondary_hex: "#C4B5FD".into(),
            widget_opacity: 0.80,
            corner_radius: 24.0,
        }
    }

    pub fn emerald_studio() -> Self {
        Self {
            id: "emerald-studio".into(),
            name: "Emerald Studio".into(),
            surface_hex: "#0C1512".into(),
            card_hex: "#15231E".into(),
            accent_hex: "#34D399".into(),
            border_hex: "#22D1FAE5".into(),
            text_hex: "#ECFDF5".into(),
            secondary_hex: "#86EFAC".into(),
            widget_opacity: 0.80,
            corner_radius: 18.0,
        }
    }

    pub fn pixel_lab() -> Self {
        Self {
            id: "pixel-lab".into(),
            name: "Pixel Lab".into(),
            surface_hex: "#121E30".into(),
            card_hex: "#1A2B44".into(),
            accent_hex: "#7CE8B5".into(),
            border_hex: "#3A5478".into(),
            text_hex: "#ECF4FF".into(),
            secondary_hex: "#93B0D0".into(),
            widget_opacity: 0.94,
            corner_radius: 6.0,
        }
    }

    pub fn retro_vintage() -> Self {
        Self {
            id: "retro-vintage".into(),
            name: "Retro Vintage".into(),
            surface_hex: "#141D15".into(),
            card_hex: "#1D2A1F".into(),
            accent_hex: "#E8834B".into(),
            border_hex: "#829750".into(),
            text_hex: "#F2F5E6".into(),
            secondary_hex: "#A7BA89".into(),
            widget_opacity: 0.86,
            corner_radius: 6.0,
        }
    }

    pub fn built_ins() -> Vec<Self> {
        vec![
            Self::retro_vintage(),
            Self::pixel_lab(),
            Self::obsidian_atelier(),
            Self::nordic_frost(),
            Self::sakura_dusk(),
            Self::emerald_studio(),
        ]
    }

    /// Seed default themes into `themes_dir` if missing, then load all valid `*.json` themes.
    pub fn load_all_from_dir(themes_dir: &Path) -> Vec<Self> {
        let _ = fs::create_dir_all(themes_dir);
        for preset in Self::built_ins() {
            let p = themes_dir.join(format!("{}.json", preset.id));
            if !p.exists() {
                if let Ok(body) = serde_json::to_string_pretty(&preset) {
                    let _ = fs::write(&p, body);
                }
            }
        }
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(themes_dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
                {
                    if let Ok(raw) = fs::read_to_string(&path) {
                        if let Ok(mut theme) = serde_json::from_str::<Self>(&raw) {
                            if theme.id.trim().is_empty() {
                                theme.id = path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("custom")
                                    .to_string();
                            }
                            if theme.name.trim().is_empty() {
                                theme.name = theme.id.clone();
                            }
                            theme.widget_opacity = theme.widget_opacity.clamp(0.35, 0.98);
                            theme.corner_radius = theme.corner_radius.clamp(4.0, 32.0);
                            out.push(theme);
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            out = Self::built_ins();
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Returns true if the theme surface is dark (relative luminance < 0.5).
    pub fn is_dark(&self) -> bool {
        let (r, g, b, _) = crate::settings::parse_hex_rgba(&self.surface_hex, 1.0);
        (0.2126 * r + 0.7152 * g + 0.0722 * b) < 0.5
    }

    /// Derives CPUI-style semantic design tokens automatically from this theme's core colors.
    pub fn tokens(&self) -> SemanticTokens {
        let dark = self.is_dark();
        let bg = crate::settings::parse_hex_rgba(&self.surface_hex, self.widget_opacity);
        let surface = crate::settings::parse_hex_rgba(&self.card_hex, self.widget_opacity);
        let fg = crate::settings::parse_hex_rgba(&self.text_hex, 1.0);
        let muted_fg = crate::settings::parse_hex_rgba(&self.secondary_hex, 1.0);
        let border = crate::settings::parse_hex_rgba(&self.border_hex, 1.0);
        let accent = crate::settings::parse_hex_rgba(&self.accent_hex, 1.0);

        let shift = |c: (f32, f32, f32, f32), delta: f32| {
            (
                (c.0 + delta).clamp(0.0, 1.0),
                (c.1 + delta).clamp(0.0, 1.0),
                (c.2 + delta).clamp(0.0, 1.0),
                c.3,
            )
        };
        let accent_lum = 0.2126 * accent.0 + 0.7152 * accent.1 + 0.0722 * accent.2;
        let accent_fg = if accent_lum > 0.55 {
            (0.09, 0.09, 0.11, 1.0)
        } else {
            (0.98, 0.98, 0.99, 1.0)
        };

        SemanticTokens {
            is_dark: dark,
            background: bg,
            surface,
            foreground: fg,
            muted: shift(surface, if dark { 0.05 } else { -0.05 }),
            muted_foreground: muted_fg,
            border,
            border_strong: (
                (border.0 + if dark { 0.14 } else { -0.14 }).clamp(0.0, 1.0),
                (border.1 + if dark { 0.14 } else { -0.14 }).clamp(0.0, 1.0),
                (border.2 + if dark { 0.14 } else { -0.14 }).clamp(0.0, 1.0),
                (border.3 + 0.25).min(1.0),
            ),
            accent,
            accent_hover: shift(accent, if dark { 0.08 } else { -0.08 }),
            accent_active: shift(accent, if dark { -0.08 } else { -0.16 }),
            accent_foreground: accent_fg,
            ring: (accent.0, accent.1, accent.2, 0.55),
            scrim: if dark {
                (0.0, 0.0, 0.0, 0.45)
            } else {
                (0.12, 0.09, 0.06, 0.28)
            },
            danger: (0.88, 0.28, 0.28, 1.0),
            success: (0.24, 0.72, 0.46, 1.0),
            warning: (0.90, 0.62, 0.16, 1.0),
            radius_sm: (self.corner_radius * 0.45).max(3.0),
            radius: self.corner_radius,
            motion_sec: 0.16,
        }
    }
}

/// CPUI-inspired semantic design tokens derived from [`CustomTheme`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SemanticTokens {
    pub is_dark: bool,
    pub background: (f32, f32, f32, f32),
    pub surface: (f32, f32, f32, f32),
    pub foreground: (f32, f32, f32, f32),
    pub muted: (f32, f32, f32, f32),
    pub muted_foreground: (f32, f32, f32, f32),
    pub border: (f32, f32, f32, f32),
    pub border_strong: (f32, f32, f32, f32),
    pub accent: (f32, f32, f32, f32),
    pub accent_hover: (f32, f32, f32, f32),
    pub accent_active: (f32, f32, f32, f32),
    pub accent_foreground: (f32, f32, f32, f32),
    pub ring: (f32, f32, f32, f32),
    pub scrim: (f32, f32, f32, f32),
    pub danger: (f32, f32, f32, f32),
    pub success: (f32, f32, f32, f32),
    pub warning: (f32, f32, f32, f32),
    pub radius_sm: f32,
    pub radius: f32,
    pub motion_sec: f32,
}

/// Extract a vibrant, UI-readable accent hex color (`#RRGGBB`) from downsampled RGBA/BGRA pixels.
/// Uses 18-bin Hue histogram weighted by saturation & mid-high luminance (avoiding murky blacks/whites).
pub fn extract_vibrant_accent_hex(pixels_bgra: &[u8]) -> Option<String> {
    if pixels_bgra.len() < 16 {
        return None;
    }
    const BINS: usize = 18;
    let mut bin_weight = [0.0f64; BINS];
    let mut bin_r = [0.0f64; BINS];
    let mut bin_g = [0.0f64; BINS];
    let mut bin_b = [0.0f64; BINS];

    for px in pixels_bgra.chunks_exact(4) {
        let b = px[0] as f64 / 255.0;
        let g = px[1] as f64 / 255.0;
        let r = px[2] as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        if max < 0.14 || delta < 0.08 {
            continue;
        }
        let sat = delta / max;
        if sat < 0.22 {
            continue;
        }
        let mut hue = if (max - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta) % 6.0)
        } else if (max - g).abs() < 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        if hue < 0.0 {
            hue += 360.0;
        }
        let bin = ((hue / 20.0) as usize).min(BINS - 1);
        // Favor saturated, moderately bright tones that read crisply on dark obsidian glass
        let lum_score = 1.0 - (max - 0.68).abs().min(0.68);
        let w = sat * sat * (0.4 + lum_score);
        bin_weight[bin] += w;
        bin_r[bin] += r * w;
        bin_g[bin] += g * w;
        bin_b[bin] += b * w;
    }

    let (best_bin, &best_w) = bin_weight
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))?;
    if best_w <= 0.01 {
        return None;
    }
    let mut r = (bin_r[best_bin] / best_w).clamp(0.0, 1.0);
    let mut g = (bin_g[best_bin] / best_w).clamp(0.0, 1.0);
    let mut b = (bin_b[best_bin] / best_w).clamp(0.0, 1.0);

    // Ensure readable lightness on dark surfaces (minimum peak channel 0.62)
    let peak = r.max(g).max(b);
    if peak < 0.62 && peak > 0.01 {
        let boost = (0.72 / peak).min(1.8);
        r = (r * boost).clamp(0.0, 1.0);
        g = (g * boost).clamp(0.0, 1.0);
        b = (b * boost).clamp(0.0, 1.0);
    }

    Some(format!(
        "#{:02X}{:02X}{:02X}",
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8
    ))
}
