use crate::d2d::{
    color_hex, color_rgba, draw_line, draw_soft_shadow, fill_circle, fill_rounded_rect,
    stroke_rounded_rect, D2dContext, ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT,
};
use island_core::geometry::{compute_dock_magnification, RectF};
use island_core::settings::AppSettings;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

pub const DOCK_CANVAS_W_DIP: u32 = 920;
pub const DOCK_CANVAS_H_DIP: u32 = 128;

#[derive(Debug, Clone)]
pub struct DockIconEntry {
    pub title: String,
    pub exe_path: String,
    pub hwnd: isize,
    pub is_running: bool,
    pub is_pinned: bool,
    pub is_foreground: bool,
    pub icon_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default)]
pub struct DockHitMap {
    pub shell_rect: RectF,
    pub icon_rects: Vec<(usize, RectF)>,
    pub desktop_pills: Vec<(usize, RectF)>,
    pub status_rect: RectF,
}

#[derive(Debug, Clone)]
pub struct DockViewState {
    pub apps: Vec<DockIconEntry>,
    pub cursor_x_dip: Option<f32>,
    pub hovered_idx: Option<usize>,
    pub slide_dip: f32,
    pub opacity: f32,
    pub is_peek_hidden: bool,
    pub wifi_online: bool,
    pub vpn_badge: String,
    pub desktop_idx: usize,
    pub desktop_count: usize,
    pub battery_percent: i32,
    pub is_charging: bool,
    pub has_battery: bool,
    pub clock_text: String,
}

impl Default for DockViewState {
    fn default() -> Self {
        Self {
            apps: Vec::new(),
            cursor_x_dip: None,
            hovered_idx: None,
            slide_dip: 0.0,
            opacity: 1.0,
            is_peek_hidden: false,
            wifi_online: true,
            vpn_badge: String::new(),
            desktop_idx: 0,
            desktop_count: 1,
            battery_percent: 100,
            is_charging: false,
            has_battery: true,
            clock_text: "00:00".into(),
        }
    }
}

/// Draw the macOS Sequoia Glass Dock with Gaussian icon magnification (`1.0×` → `1.45×`, `σ = 70` DIP),
/// subtle tooltip capsule on hover, running/foreground indicator dots, pinned/running divider, and right status cluster.
pub fn draw_dock_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    canvas_w: f32,
    canvas_h: f32,
    settings: &AppSettings,
    v: &DockViewState,
) -> DockHitMap {
    let mut hits = DockHitMap::default();
    let alpha = v.opacity.clamp(0.0, 1.0);
    if alpha <= 0.01 {
        return hits;
    }

    let is_vintage = settings.active_theme_id.eq_ignore_ascii_case("retro-vintage");
    let palette = settings.palette();
    let accent_hex = if is_vintage {
        "#E8834B"
    } else {
        palette.accent_hex.as_str()
    };

    // Peek micro-edge capsule when DockBehaviorMode::Peek is tucked at bottom edge
    if v.is_peek_hidden {
        let peek_w = 148.0;
        let peek_h = 4.0;
        let px = (canvas_w - peek_w) * 0.5;
        let py = canvas_h - peek_h - 1.0;
        let pr = RectF::new(px, py, px + peek_w, py + peek_h);
        // Normalize peek alpha (settled Peek opacity is 0.32) so the 4px bar stays crisp on light & dark wallpapers
        let vis = (alpha / 0.32).clamp(0.0, 1.0);
        fill_rounded_rect(rt, pr.inflate(1.0, 0.5), 2.5, color_rgba(0, 0, 0, 0.45 * vis));
        fill_rounded_rect(rt, pr, 2.0, color_rgba(255, 255, 255, 0.58 * vis));
        hits.shell_rect = pr;
        return hits;
    }

    let base_icon = 44.0_f32;
    let icon_gap = 7.0_f32;
    let pad_x = 12.0_f32;
    let divider_w = 13.0_f32;
    let status_w = if v.has_battery { 102.0_f32 } else { 68.0_f32 };
    let vd_indices: Vec<usize> = if v.desktop_count > 1 {
        if v.desktop_count <= 4 {
            (0..v.desktop_count).collect()
        } else {
            let max_start = v.desktop_count.saturating_sub(4);
            let start = v.desktop_idx.saturating_sub(1).min(max_start);
            (start..start + 4).collect()
        }
    } else {
        Vec::new()
    };
    let show_vd_count = vd_indices.len();
    let vd_cluster_w = if show_vd_count > 0 {
        divider_w
            + (show_vd_count as f32) * 20.0
            + (show_vd_count.saturating_sub(1) as f32) * 4.0
            + 4.0
    } else {
        0.0
    };
    // Dynamically cap visible app icons when Virtual Desktops pills are present so magnified icons + overflow never overlap VD pills
    let max_visible = if show_vd_count > 0 {
        let reserved = pad_x * 2.0 + vd_cluster_w + divider_w + status_w + 32.0 + divider_w + 56.0;
        let avail_icons = (canvas_w - 28.0 - reserved).max(base_icon * 4.0);
        ((avail_icons + icon_gap) / (base_icon + icon_gap))
            .floor()
            .clamp(4.0, 12.0) as usize
    } else {
        12usize
    };
    let apps = &v.apps[..v.apps.len().min(max_visible)];
    let overflow_count = v.apps.len().saturating_sub(max_visible);
    let overflow_w = if overflow_count > 0 { 32.0_f32 } else { 0.0 };

    // Determine whether there is a pinned -> running-only split
    let pinned_count = apps.iter().take_while(|a| a.is_pinned).count();
    let has_pin_split = pinned_count > 0 && pinned_count < apps.len();

    // First pass: base unmagnified centers to evaluate smooth Gaussian magnification factors
    let icons_base_w = if apps.is_empty() {
        44.0
    } else {
        apps.len() as f32 * base_icon
            + apps.len().saturating_sub(1) as f32 * icon_gap
            + if has_pin_split { divider_w } else { 0.0 }
    };
    let approx_shell_w = pad_x + icons_base_w + overflow_w + vd_cluster_w + divider_w + status_w + pad_x;
    let approx_left = (canvas_w - approx_shell_w) * 0.5;

    let mut scales = Vec::with_capacity(apps.len());
    let mut probe_x = approx_left + pad_x;
    for (i, _app) in apps.iter().enumerate() {
        if has_pin_split && i == pinned_count {
            probe_x += divider_w;
        }
        let cx = probe_x + base_icon * 0.5;
        let sc = compute_dock_magnification(cx, v.cursor_x_dip);
        scales.push(sc);
        probe_x += base_icon + icon_gap;
    }

    // Second pass: exact layout width accounting for magnified icons so neighbors glide apart like macOS!
    let mut total_icons_w = 0.0_f32;
    for (i, &sc) in scales.iter().enumerate() {
        if has_pin_split && i == pinned_count {
            total_icons_w += divider_w;
        }
        total_icons_w += base_icon * sc;
        if i + 1 < scales.len() {
            total_icons_w += icon_gap;
        }
    }
    if apps.is_empty() {
        total_icons_w = 44.0;
    }

    let shell_w = (pad_x + total_icons_w + overflow_w + vd_cluster_w + divider_w + status_w + pad_x)
        .min(canvas_w - 28.0);
    let shell_h = 62.0_f32;
    let shell_left = (canvas_w - shell_w) * 0.5;
    let shell_bottom = canvas_h - 8.0 + v.slide_dip;
    let shell_top = shell_bottom - shell_h;
    let shell_rect = RectF::new(shell_left, shell_top, shell_left + shell_w, shell_bottom);
    hits.shell_rect = shell_rect;

    let shell_radius = settings.palette().dock_radius.clamp(14.0, 22.0);

    // Silky 10-layer macOS drop shadow under dock glass tray
    draw_soft_shadow(rt, shell_rect, shell_radius, 0.28 * alpha);

    // Translucent dark macOS Sequoia glass body (forest-ink + olive-sage rim in Retro Vintage)
    let shell_bg = if is_vintage {
        color_rgba(20, 29, 21, 0.90 * alpha)
    } else {
        color_rgba(24, 24, 26, 0.88 * alpha)
    };
    fill_rounded_rect(rt, shell_rect, shell_radius, shell_bg);
    // Soft top specular sheen inside the glass
    fill_rounded_rect(
        rt,
        RectF::new(shell_rect.left + 1.0, shell_rect.top + 1.0, shell_rect.right - 1.0, shell_rect.top + shell_h * 0.48),
        (shell_radius - 1.0).max(8.0),
        if is_vintage {
            color_rgba(242, 245, 230, 0.04 * alpha)
        } else {
            color_rgba(255, 255, 255, 0.035 * alpha)
        },
    );
    stroke_rounded_rect(
        rt,
        shell_rect.inflate(-0.5, -0.5),
        shell_radius,
        1.0,
        if is_vintage {
            color_rgba(130, 151, 80, 0.36 * alpha)
        } else {
            color_rgba(255, 255, 255, 0.14 * alpha)
        },
    );

    // Baseline anchor inside dock so magnified icons grow cleanly upward while bottom stays aligned!
    let icon_base_bottom = shell_bottom - 11.0;
    let mut cur_x = shell_left + pad_x;
    let mut hovered_tooltip: Option<(String, f32, f32)> = None;

    for (i, app) in apps.iter().enumerate() {
        if has_pin_split && i == pinned_count {
            let div_x = cur_x + divider_w * 0.5 - 2.0;
            draw_line(
                rt,
                div_x,
                shell_top + 13.0,
                div_x,
                shell_bottom - 13.0,
                1.0,
                color_rgba(255, 255, 255, 0.15 * alpha),
                None,
            );
            cur_x += divider_w;
        }

        let sc = scales[i];
        let sz = base_icon * sc;
        let lift = (sz - base_icon) * 0.35;
        let icon_rect = RectF::new(
            cur_x,
            icon_base_bottom - sz - lift,
            cur_x + sz,
            icon_base_bottom - lift,
        );
        hits.icon_rects.push((i, icon_rect));

        let is_hovered = v.hovered_idx == Some(i);
        let tile_r = (sz * 0.24).clamp(9.0, 15.0);

        // Tile shadow when magnified/hovered
        if sc > 1.06 {
            draw_soft_shadow(rt, icon_rect, tile_r, 0.24 * (sc - 1.0) * 2.2 * alpha);
        }

        // Rich macOS squircle tile background so magnified icons pop crisply over light AND dark wallpapers!
        let bg_col = if app.is_foreground {
            color_rgba(36, 46, 66, 0.96 * alpha)
        } else if is_hovered || sc > 1.08 {
            color_rgba(48, 48, 52, 0.95 * alpha)
        } else {
            color_rgba(40, 40, 44, 0.92 * alpha)
        };
        fill_rounded_rect(rt, icon_rect, tile_r, bg_col);

        if app.is_foreground {
            stroke_rounded_rect(
                rt,
                icon_rect.inflate(-0.5, -0.5),
                tile_r,
                1.2,
                color_hex(accent_hex, 0.85 * alpha),
            );
        } else {
            stroke_rounded_rect(
                rt,
                icon_rect.inflate(-0.5, -0.5),
                tile_r,
                0.9,
                color_rgba(255, 255, 255, 0.14 * alpha),
            );
        }

        // Draw real extracted app icon PNG, or crisp macOS monogram fallback
        let inset = (sz * 0.17).clamp(6.0, 11.0);
        let img_rect = icon_rect.inflate(-inset, -inset);
        let mut drew_bmp = false;
        if let Some(png) = &app.icon_png {
            if let Some(bmp) = ctx.decode_bitmap(rt, png) {
                ctx.draw_rounded_bitmap(rt, &bmp, img_rect, (tile_r * 0.55).max(4.0), alpha);
                drew_bmp = true;
            }
        }
        if !drew_bmp {
            let monogram = monogram_for(&app.title);
            let mono_col = palette_accent_for_app(&app.title);
            fill_rounded_rect(rt, img_rect, (tile_r * 0.65).max(6.0), color_hex(mono_col, 0.88 * alpha));
            ctx.draw_text(
                rt,
                &monogram,
                img_rect,
                (sz * 0.30).clamp(11.0, 19.0),
                true,
                color_rgba(255, 255, 255, alpha),
                ALIGN_CENTER,
                false,
            );
        }

        // Running / foreground indicator dot underneath icon
        let dot_y = shell_bottom - 5.0;
        if app.is_foreground {
            let pill = RectF::new(icon_rect.mid_x() - 6.0, dot_y - 1.5, icon_rect.mid_x() + 6.0, dot_y + 1.5);
            fill_rounded_rect(rt, pill, 1.5, color_hex(accent_hex, alpha));
        } else if app.is_running {
            fill_circle(rt, icon_rect.mid_x(), dot_y, 2.0, color_rgba(235, 235, 245, 0.75 * alpha));
        }

        if is_hovered {
            hovered_tooltip = Some((app.title.clone(), icon_rect.mid_x(), icon_rect.top));
        }

        cur_x += sz + icon_gap;
    }

    // Overflow "+N" chip if > 12 apps
    if overflow_count > 0 {
        let ov_r = RectF::new(cur_x, shell_top + 18.0, cur_x + 26.0, shell_bottom - 18.0);
        fill_rounded_rect(rt, ov_r, 8.0, color_rgba(255, 255, 255, 0.12 * alpha));
        ctx.draw_text(
            rt,
            &format!("+{}", overflow_count),
            ov_r,
            10.5,
            true,
            color_rgba(242, 242, 247, alpha),
            ALIGN_CENTER,
            true,
        );
    }

    // Optional compact Virtual Desktops pills (shown when >=2 Windows desktops exist; slides when >4)
    if show_vd_count > 0 {
        let vd_div_x = shell_rect.right - pad_x - status_w - divider_w - vd_cluster_w + divider_w * 0.5;
        draw_line(
            rt,
            vd_div_x,
            shell_top + 15.0,
            vd_div_x,
            shell_bottom - 15.0,
            1.0,
            color_rgba(255, 255, 255, 0.14 * alpha),
            None,
        );
        let mut vx = vd_div_x + divider_w * 0.5 + 2.0;
        let vy = shell_top + (shell_h - 22.0) * 0.5;
        for &d_idx in &vd_indices {
            let pr = RectF::new(vx, vy, vx + 20.0, vy + 22.0);
            hits.desktop_pills.push((d_idx, pr));
            let active = d_idx == v.desktop_idx;
            fill_rounded_rect(
                rt,
                pr,
                7.0,
                if active {
                    color_hex(accent_hex, 0.30 * alpha)
                } else {
                    color_rgba(255, 255, 255, 0.07 * alpha)
                },
            );
            if active {
                stroke_rounded_rect(
                    rt,
                    pr.inflate(-0.5, -0.5),
                    7.0,
                    0.9,
                    color_hex(accent_hex, 0.72 * alpha),
                );
            }
            ctx.draw_text(
                rt,
                &(d_idx + 1).to_string(),
                pr,
                10.5,
                active,
                if active {
                    color_rgba(255, 255, 255, alpha)
                } else {
                    color_rgba(174, 174, 178, alpha)
                },
                ALIGN_CENTER,
                true,
            );
            vx += 24.0;
        }
    }

    // Divider before Status Cluster
    let status_div_x = shell_rect.right - pad_x - status_w - divider_w * 0.5;
    draw_line(
        rt,
        status_div_x,
        shell_top + 13.0,
        status_div_x,
        shell_bottom - 13.0,
        1.0,
        color_rgba(255, 255, 255, 0.15 * alpha),
        None,
    );

    // Right macOS Status Cluster: Wi-Fi dot + glyph, Battery %, Tabular Clock
    let status_r = RectF::new(
        shell_rect.right - pad_x - status_w,
        shell_top + 10.0,
        shell_rect.right - pad_x,
        shell_bottom - 10.0,
    );
    hits.status_rect = status_r;

    // Top row of status cluster: Clock (bold tabular, centered-right cleanly)
    ctx.draw_text(
        rt,
        &v.clock_text,
        RectF::new(status_r.left, status_r.top, status_r.right - 2.0, status_r.top + 21.0),
        14.5,
        true,
        color_rgba(255, 255, 255, alpha),
        ALIGN_CENTER,
        true,
    );

    // Bottom row of status cluster: VPN/Wi-Fi dot + status + Battery
    let sub_y = status_r.top + 23.0;
    let has_vpn = !v.vpn_badge.is_empty();
    let dot_col = if has_vpn {
        color_rgba(56, 189, 248, alpha)
    } else if v.wifi_online {
        color_rgba(48, 209, 88, alpha)
    } else {
        color_rgba(255, 159, 10, alpha)
    };
    fill_circle(rt, status_r.left + 6.0, sub_y + 8.0, 2.8, dot_col);
    let wifi_lbl = if has_vpn {
        v.vpn_badge.as_str()
    } else if v.wifi_online {
        "Wi-Fi"
    } else {
        "Off"
    };
    ctx.draw_text(
        rt,
        wifi_lbl,
        RectF::new(status_r.left + 12.0, sub_y, status_r.left + 52.0, sub_y + 16.0),
        10.0,
        has_vpn,
        if has_vpn {
            color_rgba(186, 230, 253, alpha)
        } else {
            color_rgba(199, 199, 204, alpha)
        },
        ALIGN_LEFT,
        false,
    );
    if v.has_battery {
        let bat_lbl = if v.is_charging {
            format!("⚡{}%", v.battery_percent)
        } else {
            format!("{}%", v.battery_percent)
        };
        let bat_col = if v.is_charging {
            color_rgba(48, 209, 88, alpha)
        } else if v.battery_percent <= 20 {
            color_rgba(255, 69, 58, alpha)
        } else {
            color_rgba(209, 209, 214, alpha)
        };
        ctx.draw_text(
            rt,
            &bat_lbl,
            RectF::new(status_r.left + 48.0, sub_y, status_r.right - 2.0, sub_y + 16.0),
            10.0,
            true,
            bat_col,
            ALIGN_RIGHT,
            true,
        );
    }

    // Floating macOS hover tooltip capsule above magnified icon
    if let Some((title, cx, icon_top)) = hovered_tooltip {
        let display = truncate_tooltip(&title, 26);
        let tw = (ctx.measure_text_width(&display, 11.5, true) + 22.0).clamp(54.0, 220.0);
        let th = 24.0_f32;
        let tx = (cx - tw * 0.5).clamp(8.0, canvas_w - tw - 8.0);
        let ty = (icon_top - th - 10.0).max(4.0);
        let tip_r = RectF::new(tx, ty, tx + tw, ty + th);
        draw_soft_shadow(rt, tip_r, 8.0, 0.25 * alpha);
        fill_rounded_rect(rt, tip_r, 8.0, color_rgba(28, 28, 30, 0.96 * alpha));
        stroke_rounded_rect(
            rt,
            tip_r.inflate(-0.5, -0.5),
            8.0,
            1.0,
            color_rgba(255, 255, 255, 0.14 * alpha),
        );
        ctx.draw_text(
            rt,
            &display,
            tip_r,
            11.5,
            true,
            color_rgba(255, 255, 255, alpha),
            ALIGN_CENTER,
            false,
        );
    }

    hits
}

fn monogram_for(title: &str) -> String {
    let clean: String = title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect();
    if clean.is_empty() {
        "A".into()
    } else {
        clean.to_uppercase()
    }
}

fn palette_accent_for_app(title: &str) -> &'static str {
    let l = title.to_ascii_lowercase();
    if l.contains("brave") {
        "#FF5500"
    } else if l.contains("telegram") {
        "#2AABEE"
    } else if l.contains("whatsapp") || l.contains("spotify") {
        "#30D158"
    } else if l.contains("code") || l.contains("vscode") || l.contains("edge") {
        "#0A84FF"
    } else if l.contains("terminal") || l.contains("powershell") {
        "#3A3A3C"
    } else if l.contains("discord") {
        "#5865F2"
    } else if l.contains("explorer") || l.contains("files") {
        "#FF9F0A"
    } else {
        "#5E5CE6"
    }
}

fn truncate_tooltip(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
