use crate::d2d::{
    color_hex, color_rgba, color_tuple, draw_line, draw_soft_shadow, fill_circle,
    fill_rounded_rect, mat_mul, mat_rotate_deg, mat_translate, stroke_rounded_rect, D2dContext,
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT,
};
use crate::vector_icons::{draw_vector_icon, VectorIcon};
use island_core::desktop_notes::{filter_desktop_notes, DesktopNoteCategory, DesktopNoteItem};
use island_core::geometry::RectF;
use island_core::theme::CustomTheme;
use island_core::tiling::TileLayout;
use island_core::{HardwareSnapshot, MediaSnapshot, WeatherSnapshot};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

pub const WIDGET_W_DIP: u32 = 340;
pub const WIDGET_H_DIP: u32 = 310;

#[derive(Debug, Clone, Default)]
pub struct WidgetHitMap {
    pub drag_handle: RectF,
    pub layout_pill: RectF,
    pub media_play_btn: RectF,
    pub theme_dot: RectF,
}

#[derive(Debug, Clone)]
pub struct DesktopWidgetView {
    pub clock_text: String,
    pub date_text: String,
    pub weather: WeatherSnapshot,
    pub hardware: HardwareSnapshot,
    pub media: MediaSnapshot,
    pub tiling_enabled: bool,
    pub tiling_layout: TileLayout,
    pub managed_windows: usize,
    pub theme: CustomTheme,
    pub accent_hex: String,
}

impl Default for DesktopWidgetView {
    fn default() -> Self {
        Self {
            clock_text: "16:28".into(),
            date_text: "Sabtu, 5 Desember".into(),
            weather: WeatherSnapshot {
                available: true,
                temp_c: 30.0,
                condition: "Cerah Berawan".into(),
                city: "Jakarta".into(),
                fetched_at_ms: 0,
            },
            hardware: HardwareSnapshot {
                cpu_load: 24.0,
                ram_used_gb: 8.4,
                ram_total_gb: 16.0,
                ..Default::default()
            },
            media: MediaSnapshot::default(),
            tiling_enabled: true,
            tiling_layout: TileLayout::Bsp,
            managed_windows: 3,
            theme: CustomTheme::default(),
            accent_hex: "#38BDF8".into(),
        }
    }
}

/// Draw the live hand-inked **Wall Tear-Off Calendar** directly onto the olive-sage paper pad
/// of the Retro Vintage lo-fi desk (`x: 60.8..71.4%, y: 8.9..25.0%`).
/// Transparent backdrop lets the artist's hand-drawn paper texture, clip, and curled edge shine through.
pub fn draw_wall_calendar_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    year: i32,
    month: u32,
    day: u32,
    weekday_idx: i32,
    alpha: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.01 || w < 40.0 || h < 40.0 {
        return;
    }

    let ink = color_rgba(16, 23, 15, 0.94 * a);
    let sub_ink = color_rgba(28, 40, 24, 0.84 * a);
    let rule_ink = color_rgba(24, 35, 21, 0.42 * a);
    let coral = color_rgba(208, 92, 46, 0.92 * a);

    let day_name = match weekday_idx.rem_euclid(7) {
        0 => "MINGGU",
        1 => "SENIN",
        2 => "SELASA",
        3 => "RABU",
        4 => "KAMIS",
        5 => "JUMAT",
        _ => "SABTU",
    };
    let month_short = match month {
        1 => "JAN",
        2 => "FEB",
        3 => "MAR",
        4 => "APR",
        5 => "MEI",
        6 => "JUN",
        7 => "JUL",
        8 => "AGU",
        9 => "SEP",
        10 => "OKT",
        11 => "NOV",
        _ => "DES",
    };

    // Slight natural -1.4° hang tilt matching the hand-drawn wall calendar paper
    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let rot = mat_mul(
            mat_mul(mat_translate(-cx, -cy), mat_rotate_deg(-1.4)),
            mat_translate(cx, cy),
        );
        rt.SetTransform(&mat_mul(rot, prev));
    }

    // Archival olive-sage paper sheet so live date remains razor-sharp over the hanging sticky-note pad
    let pad_r = RectF::new(w * 0.04, h * 0.03, w * 0.96, h * 0.97);
    fill_rounded_rect(rt, pad_r, 4.0, color_rgba(154, 174, 110, 0.92 * a));
    stroke_rounded_rect(rt, pad_r.inflate(-0.5, -0.5), 4.0, 1.0, color_rgba(24, 35, 21, 0.45 * a));

    // 1. Top Year (`2026`)
    let yr_sz = (h * 0.125).clamp(11.0, 22.0);
    let yr_r = RectF::new(w * 0.10, h * 0.05, w * 0.90, h * 0.22);
    ctx.draw_text(rt, &year.to_string(), yr_r, yr_sz, true, ink, ALIGN_CENTER, true);

    // 2. Giant Hand-Inked Day Number (`6` or `23`)
    let day_sz = (h * 0.49).clamp(38.0, 88.0);
    let day_r = RectF::new(w * 0.06, h * 0.16, w * 0.94, h * 0.76);
    ctx.draw_text(rt, &day.to_string(), day_r, day_sz, true, ink, ALIGN_CENTER, true);

    // 3. Hand-drawn thin divider rule + live Month & Weekday footer
    let rule_y = h * 0.77;
    draw_line(rt, w * 0.14, rule_y, w * 0.86, rule_y, 1.1, rule_ink, None);
    fill_circle(rt, w * 0.14, rule_y, 2.0, coral);
    fill_circle(rt, w * 0.86, rule_y, 2.0, coral);

    let meta_sz = (h * 0.095).clamp(8.5, 14.5);
    let meta_txt = format!("{} · {}", day_name, month_short);
    let meta_r = RectF::new(w * 0.06, rule_y + 2.0, w * 0.94, h * 0.96);
    ctx.draw_text(rt, &meta_txt, meta_r, meta_sz, true, sub_ink, ALIGN_CENTER, true);

    unsafe {
        rt.SetTransform(&prev);
    }
}

/// Bespoke diegetic **Laptop Screen** widget for the Retro Vintage lo-fi desk illustration
/// (`x: 56.6..70.3%, y: 54.4..68.8%`): replaces the static `12 15` with a live flip-clock,
/// compact weather + tiling status, live CPU/RAM micro-bars, and Now Playing strip.
fn draw_lofi_laptop_widget_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    v: &DesktopWidgetView,
) -> WidgetHitMap {
    let mut hits = WidgetHitMap::default();
    // Crisp hand-inked dark forest-charcoal typography directly on the bright warm-cream laptop screen!
    let ink = color_rgba(20, 29, 21, 0.96);
    let forest = color_rgba(38, 108, 62, 0.95);
    let coral = color_rgba(204, 86, 40, 0.96);
    let muted = color_rgba(52, 68, 50, 0.86);

    // Subtle +2.5° clockwise tilt matching the angled laptop lid in the illustration
    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let rot = mat_mul(
            mat_mul(mat_translate(-cx, -cy), mat_rotate_deg(2.5)),
            mat_translate(cx, cy),
        );
        rt.SetTransform(&mat_mul(rot, prev));
    }

    let pad_x = (w * 0.06).clamp(8.0, 14.0);
    let pad_y = (h * 0.05).clamp(5.0, 10.0);
    let inner = RectF::new(pad_x, pad_y, w - pad_x, h - pad_y);
    hits.drag_handle = RectF::new(0.0, 0.0, w, h * 0.52);

    // Top-left live theme dot + Top-right weather/tiling micro-pill
    let dot_r = RectF::new(inner.left, inner.top, inner.left + 14.0, inner.top + 14.0);
    hits.theme_dot = dot_r;
    fill_circle(rt, dot_r.mid_x(), dot_r.mid_y(), 3.2, coral);

    let pill_w = (inner.width() * 0.48).clamp(72.0, 110.0);
    let pill_r = RectF::new(inner.right - pill_w, inner.top - 1.0, inner.right, inner.top + 15.0);
    hits.layout_pill = pill_r;
    let pill_txt = if v.weather.available {
        format!("{:.0}°C · {}", v.weather.temp_c, if v.tiling_enabled { v.tiling_layout.label() } else { "Float" })
    } else if v.tiling_enabled {
        format!("{} · {}w", v.tiling_layout.label(), v.managed_windows)
    } else {
        "Float".into()
    };
    fill_rounded_rect(rt, pill_r, 7.5, color_rgba(24, 38, 26, 0.11));
    ctx.draw_text(rt, &pill_txt, pill_r, (h * 0.068).clamp(8.0, 10.0), true, muted, ALIGN_CENTER, true);

    // Hero Bold Live Clock (`22:08`) in crisp ink on the glowing warm-cream laptop screen
    let clk_sz = (h * 0.36).clamp(34.0, 56.0);
    let clk_top = inner.top + (h * 0.11).clamp(11.0, 18.0);
    let clk_bot = clk_top + clk_sz * 1.08;
    let clk_r = RectF::new(inner.left, clk_top, inner.right, clk_bot);
    ctx.draw_text(rt, &v.clock_text, clk_r, clk_sz, true, ink, ALIGN_CENTER, true);

    // Compact Live CPU & RAM Dual Micro-Bars
    let cpu_frac = (v.hardware.cpu_load / 100.0).clamp(0.0, 1.0);
    let ram_frac = if v.hardware.ram_total_gb > 0.1 {
        (v.hardware.ram_used_gb / v.hardware.ram_total_gb).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_top = (clk_bot + (h * 0.04).clamp(3.0, 7.0)).min(inner.bottom - 34.0);
    let half_w = (inner.width() - 10.0) * 0.5;
    let stat_sz = (h * 0.068).clamp(8.0, 10.2);

    // Left bar: CPU
    let cpu_lbl_r = RectF::new(inner.left, bar_top, inner.left + half_w, bar_top + 13.0);
    ctx.draw_text(
        rt,
        &format!("CPU {:.0}%", v.hardware.cpu_load),
        cpu_lbl_r,
        stat_sz,
        true,
        forest,
        ALIGN_LEFT,
        true,
    );
    let cpu_trk = RectF::new(inner.left, bar_top + 14.0, inner.left + half_w, bar_top + 18.5);
    fill_rounded_rect(rt, cpu_trk, 2.2, color_rgba(38, 108, 62, 0.18));
    let cpu_fill_w = (half_w * cpu_frac).max(4.0);
    fill_rounded_rect(
        rt,
        RectF::new(cpu_trk.left, cpu_trk.top, cpu_trk.left + cpu_fill_w, cpu_trk.bottom),
        2.2,
        forest,
    );

    // Right bar: RAM
    let ram_x = inner.left + half_w + 10.0;
    let ram_lbl_r = RectF::new(ram_x, bar_top, inner.right, bar_top + 13.0);
    ctx.draw_text(
        rt,
        &format!("RAM {:.0}%", ram_frac * 100.0),
        ram_lbl_r,
        stat_sz,
        true,
        coral,
        ALIGN_LEFT,
        true,
    );
    let ram_trk = RectF::new(ram_x, bar_top + 14.0, inner.right, bar_top + 18.5);
    fill_rounded_rect(rt, ram_trk, 2.2, color_rgba(204, 86, 40, 0.18));
    let ram_fill_w = (half_w * ram_frac).max(4.0);
    fill_rounded_rect(
        rt,
        RectF::new(ram_trk.left, ram_trk.top, ram_trk.left + ram_fill_w, ram_trk.bottom),
        2.2,
        coral,
    );

    // Optional bottom Now Playing 1-line strip
    let foot_top = bar_top + 22.0;
    if v.media.is_active && foot_top + 14.0 <= inner.bottom + 2.0 {
        let play_r = RectF::new(inner.right - 18.0, foot_top - 1.0, inner.right, foot_top + 15.0);
        hits.media_play_btn = play_r;
        fill_rounded_rect(rt, play_r, 4.0, color_rgba(204, 86, 40, 0.18));
        draw_vector_icon(
            rt,
            ctx,
            if v.media.is_playing { VectorIcon::Pause } else { VectorIcon::Play },
            play_r.inflate(-3.5, -3.5),
            coral,
            1.1,
        );
        let track = if v.media.title.trim().is_empty() {
            "Sedang Diputar"
        } else {
            v.media.title.trim()
        };
        ctx.draw_text(
            rt,
            track,
            RectF::new(inner.left, foot_top, play_r.left - 4.0, foot_top + 14.0),
            (h * 0.066).clamp(8.0, 9.8),
            true,
            muted,
            ALIGN_LEFT,
            false,
        );
    }

    unsafe {
        rt.SetTransform(&prev);
    }
    hits
}

/// Draw **Atelier Canvas** — an original two-part desktop wallpaper composition (`340×310` DIP):
/// 1) Top: Frameless editorial giant typographic clock + date/weather directly over the wallpaper (zero boxy frame).
/// 2) Bottom: Smoked obsidian frosted telemetry ribbon with circular arc gauges for CPU & RAM, Tiling pill, and Now Playing.
pub fn draw_desktop_widget_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    canvas_w: f32,
    canvas_h: f32,
    v: &DesktopWidgetView,
) -> WidgetHitMap {
    let is_vintage = v.theme.id.eq_ignore_ascii_case("retro-vintage");
    if is_vintage {
        return draw_lofi_laptop_widget_frame(rt, ctx, canvas_w, canvas_h, v);
    }
    let mut hits = WidgetHitMap::default();
    let accent = &v.accent_hex;
    let text_col = color_hex(&v.theme.text_hex, 0.96);
    let sub_col = color_hex(&v.theme.secondary_hex, 0.92);
    let hero_col = if is_vintage {
        color_rgba(255, 246, 228, 0.98)
    } else {
        text_col
    };

    // -------------------------------------------------------------------------
    // 1. Frameless Editorial Hero Clock & Weather (aligned to small upper chalkboard in Retro Vintage)
    // -------------------------------------------------------------------------
    hits.drag_handle = RectF::new(10.0, 4.0, canvas_w - 10.0, 108.0);
    let weather_frag = if v.weather.available {
        format!(" · {:.0}° {}", v.weather.temp_c, v.weather.condition)
    } else {
        String::new()
    };
    let meta_line = format!("{}{}", v.date_text, weather_frag);

    if is_vintage {
        // Centered cleanly inside the small upper wooden chalkboard frame (`x: 16.5..28.4%, y: 17.5..26.2%`)
        let clock_r = RectF::new(104.0, 2.0, 286.0, 48.0);
        ctx.draw_text(
            rt,
            &v.clock_text,
            RectF::new(clock_r.left, clock_r.top + 1.5, clock_r.right, clock_r.bottom + 1.5),
            38.0,
            true,
            color_rgba(16, 12, 8, 0.55),
            ALIGN_CENTER,
            true,
        );
        ctx.draw_text(rt, &v.clock_text, clock_r, 38.0, true, hero_col, ALIGN_CENTER, true);

        let short_meta = if v.weather.available {
            format!("{} · {:.0}°C", v.date_text, v.weather.temp_c)
        } else {
            v.date_text.clone()
        };
        let meta_r = RectF::new(102.0, 46.0, 288.0, 68.0);
        ctx.draw_text(
            rt,
            &short_meta,
            RectF::new(meta_r.left, meta_r.top + 1.0, meta_r.right, meta_r.bottom + 1.0),
            10.5,
            true,
            color_rgba(14, 10, 8, 0.50),
            ALIGN_CENTER,
            false,
        );
        ctx.draw_text(rt, &short_meta, meta_r, 10.5, true, color_rgba(244, 232, 208, 0.90), ALIGN_CENTER, false);
    } else {
        let clock_r = RectF::new(14.0, 6.0, canvas_w - 14.0, 74.0);
        ctx.draw_text(
            rt,
            &v.clock_text,
            RectF::new(clock_r.left, clock_r.top + 2.5, clock_r.right, clock_r.bottom + 2.5),
            56.0,
            true,
            color_rgba(32, 20, 12, 0.65),
            ALIGN_LEFT,
            true,
        );
        ctx.draw_text(rt, &v.clock_text, clock_r, 56.0, true, hero_col, ALIGN_LEFT, true);

        let meta_r = RectF::new(18.0, 72.0, canvas_w - 16.0, 96.0);
        ctx.draw_text(
            rt,
            &meta_line,
            RectF::new(meta_r.left, meta_r.top + 1.5, meta_r.right, meta_r.bottom + 1.5),
            13.0,
            true,
            color_rgba(0, 0, 0, 0.55),
            ALIGN_LEFT,
            false,
        );
        ctx.draw_text(rt, &meta_line, meta_r, 13.0, true, color_rgba(255, 255, 255, 0.90), ALIGN_LEFT, false);
    }

    // -------------------------------------------------------------------------
    // 2. Frosted Smoked-Obsidian / Chalkboard Slate Telemetry & Tiling Ribbon
    // -------------------------------------------------------------------------
    let is_pixel = v.theme.id.eq_ignore_ascii_case("pixel-lab");
    let card_h = if v.media.is_active { 186.0 } else { 134.0 };
    let card = if is_vintage {
        RectF::new(8.0, 108.0, canvas_w - 8.0, 108.0 + card_h)
    } else {
        RectF::new(12.0, 108.0, canvas_w - 12.0, 108.0 + card_h)
    };
    let rad = if is_vintage {
        6.0
    } else if is_pixel {
        14.0
    } else {
        v.theme.corner_radius.clamp(16.0, 26.0)
    };
    let op = if is_vintage {
        0.38
    } else if is_pixel {
        v.theme.widget_opacity.clamp(0.36, 0.56)
    } else {
        v.theme.widget_opacity.clamp(0.55, 0.96)
    };

    if !is_vintage {
        draw_soft_shadow(rt, card, rad, if is_pixel { 0.20 } else { 0.50 * op });
    }
    fill_rounded_rect(
        rt,
        card,
        rad,
        if is_vintage {
            color_rgba(24, 21, 18, op)
        } else {
            color_hex(&v.theme.surface_hex, op)
        },
    );
    if is_vintage {
        // Ultra-subtle chalk hairline blending seamlessly inside the wooden-framed chalkboard
        stroke_rounded_rect(rt, card.inflate(-0.5, -0.5), rad, 0.85, color_rgba(242, 224, 190, 0.18));
        draw_line(
            rt,
            card.left + 14.0,
            card.top + 1.0,
            card.right - 14.0,
            card.top + 1.0,
            0.85,
            color_rgba(255, 236, 200, 0.14),
            None,
        );
    } else if is_pixel {
        // Seamless smoked-glass HUD rim that blends directly into the 3D midnight room
        stroke_rounded_rect(
            rt,
            card.inflate(-0.5, -0.5),
            rad,
            1.0,
            color_hex(&v.theme.border_hex, 0.18),
        );
        // Soft top-edge specular reflection
        draw_line(
            rt,
            card.left + 18.0,
            card.top + 1.0,
            card.right - 18.0,
            card.top + 1.0,
            1.0,
            color_rgba(220, 242, 255, 0.22),
            None,
        );
    } else {
        stroke_rounded_rect(
            rt,
            card.inflate(-0.5, -0.5),
            rad,
            1.0,
            color_rgba(255, 255, 255, 0.11),
        );
    }

    // Header row inside ribbon: Theme dot + Tiling Layout Pill
    let dot_r = RectF::new(card.left + 14.0, card.top + 12.0, card.left + 32.0, card.top + 30.0);
    hits.theme_dot = dot_r;
    fill_circle(rt, dot_r.mid_x(), dot_r.mid_y(), 4.5, color_hex(accent, 0.95));
    ctx.draw_text(
        rt,
        &v.theme.name,
        RectF::new(dot_r.right + 2.0, card.top + 11.0, card.right - 126.0, card.top + 31.0),
        11.0,
        true,
        sub_col,
        ALIGN_LEFT,
        false,
    );

    let tile_pill = RectF::new(card.right - 122.0, card.top + 10.0, card.right - 14.0, card.top + 32.0);
    hits.layout_pill = tile_pill;
    let tile_txt = if v.tiling_enabled {
        format!("{} · {} win", v.tiling_layout.label(), v.managed_windows)
    } else {
        "Float Mode".into()
    };
    fill_rounded_rect(
        rt,
        tile_pill,
        11.0,
        if v.tiling_enabled {
            color_hex(accent, 0.22)
        } else if is_vintage {
            color_rgba(242, 224, 190, 0.09)
        } else {
            color_rgba(255, 255, 255, 0.08)
        },
    );
    ctx.draw_text(
        rt,
        &tile_txt,
        tile_pill,
        10.0,
        true,
        if v.tiling_enabled {
            color_hex(accent, 1.0)
        } else {
            sub_col
        },
        ALIGN_CENTER,
        true,
    );

    // Circular Arc Ring Gauges (CPU + RAM) — strictly unified 60/30/10 warm studio tokens in Retro Vintage
    let gauge_cy = card.top + 78.0;
    let cpu_frac = (v.hardware.cpu_load / 100.0).clamp(0.0, 1.0);
    let ram_frac = if v.hardware.ram_total_gb > 0.1 {
        (v.hardware.ram_used_gb / v.hardware.ram_total_gb).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ram_accent = if is_vintage {
        if ram_frac >= 0.85 { "#E06C56" } else { "#D28B5E" }
    } else {
        "#BF5AF2"
    };
    let track_col = if is_vintage {
        color_rgba(242, 224, 190, 0.11)
    } else {
        color_rgba(255, 255, 255, 0.12)
    };

    draw_arc_ring_gauge(
        rt,
        ctx,
        card.left + 58.0,
        gauge_cy,
        28.0,
        cpu_frac,
        &format!("{:.0}%", v.hardware.cpu_load),
        "CPU",
        accent,
        track_col,
        text_col,
        sub_col,
    );
    draw_arc_ring_gauge(
        rt,
        ctx,
        card.left + 138.0,
        gauge_cy,
        28.0,
        ram_frac,
        &format!("{:.0}%", ram_frac * 100.0),
        "RAM",
        ram_accent,
        track_col,
        text_col,
        sub_col,
    );

    // Right column stats beside gauges: RAM GB + City + Network status
    let stat_l = card.left + 186.0;
    let stat_r = card.right - 16.0;
    ctx.draw_text(
        rt,
        &format!("{:.1} / {:.0} GB", v.hardware.ram_used_gb, v.hardware.ram_total_gb),
        RectF::new(stat_l, card.top + 52.0, stat_r, card.top + 70.0),
        12.0,
        true,
        text_col,
        ALIGN_RIGHT,
        true,
    );
    let city_str = if v.weather.city.is_empty() {
        "Desktop"
    } else {
        &v.weather.city
    };
    ctx.draw_text(
        rt,
        city_str,
        RectF::new(stat_l, card.top + 71.0, stat_r, card.top + 88.0),
        10.5,
        false,
        sub_col,
        ALIGN_RIGHT,
        false,
    );
    let net_lbl = if v.hardware.wifi_online {
        "Online"
    } else {
        "Offline"
    };
    ctx.draw_text(
        rt,
        net_lbl,
        RectF::new(stat_l, card.top + 88.0, stat_r, card.top + 104.0),
        10.0,
        true,
        if v.hardware.wifi_online {
            if is_vintage {
                color_rgba(143, 214, 164, 0.94)
            } else {
                color_rgba(48, 209, 88, 0.92)
            }
        } else {
            color_rgba(230, 169, 92, 0.92)
        },
        ALIGN_RIGHT,
        false,
    );

    // Optional Now-Playing editorial strip inside ribbon (concentric radii + DPI-independent vector icons)
    if v.media.is_active {
        let sep_y = card.top + 126.0;
        draw_line(
            rt,
            card.left + 16.0,
            sep_y,
            card.right - 16.0,
            sep_y,
            0.85,
            if is_vintage {
                color_rgba(242, 224, 190, 0.12)
            } else {
                color_rgba(255, 255, 255, 0.08)
            },
            None,
        );
        let art_r = RectF::new(card.left + 16.0, sep_y + 10.0, card.left + 52.0, sep_y + 46.0);
        let art_rad = if is_vintage { 5.0 } else { 8.0 };
        let mut drew_art = false;
        if let Some(bytes) = &v.media.thumbnail_bytes {
            if let Some(bmp) = ctx.decode_bitmap(rt, bytes) {
                ctx.draw_rounded_bitmap(rt, &bmp, art_r, art_rad, 1.0);
                // Subtle 1px pure inset outline per craft floor
                stroke_rounded_rect(rt, art_r.inflate(-0.5, -0.5), art_rad, 1.0, color_rgba(255, 255, 255, 0.11));
                drew_art = true;
            }
        }
        if !drew_art {
            fill_rounded_rect(rt, art_r, art_rad, color_hex(accent, 0.18));
            draw_vector_icon(rt, ctx, VectorIcon::Music, art_r.inflate(-8.0, -8.0), color_hex(accent, 0.96), 1.15);
        }

        let play_r = RectF::new(card.right - 46.0, sep_y + 13.0, card.right - 16.0, sep_y + 43.0);
        hits.media_play_btn = play_r;
        fill_rounded_rect(rt, play_r, 15.0, color_hex(accent, 0.20));
        stroke_rounded_rect(rt, play_r.inflate(-0.5, -0.5), 15.0, 0.85, color_hex(accent, 0.34));
        if v.media.is_playing {
            draw_vector_icon(rt, ctx, VectorIcon::Pause, play_r.inflate(-8.5, -8.5), color_hex(accent, 1.0), 1.25);
        } else {
            // Optical +1.2px right nudge so Play triangle reads centered inside circle
            let mut pr = play_r.inflate(-8.5, -8.5);
            pr.left += 1.2;
            pr.right += 1.2;
            draw_vector_icon(rt, ctx, VectorIcon::Play, pr, color_hex(accent, 1.0), 1.25);
        }

        ctx.draw_text(
            rt,
            &v.media.title,
            RectF::new(art_r.right + 10.0, sep_y + 10.0, play_r.left - 8.0, sep_y + 28.0),
            12.0,
            true,
            text_col,
            ALIGN_LEFT,
            false,
        );
        ctx.draw_text(
            rt,
            if v.media.artist.is_empty() {
                &v.media.source_app
            } else {
                &v.media.artist
            },
            RectF::new(art_r.right + 10.0, sep_y + 27.0, play_r.left - 8.0, sep_y + 45.0),
            10.5,
            false,
            sub_col,
            ALIGN_LEFT,
            false,
        );
    }

    hits
}

/// Crisp segmented circular arc gauge drawn purely in Direct2D (zero extra GPU textures!).
#[allow(clippy::too_many_arguments)]
fn draw_arc_ring_gauge(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    cx: f32,
    cy: f32,
    radius: f32,
    fraction: f32,
    value_label: &str,
    sub_label: &str,
    accent_hex: &str,
    track_col: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    text_col: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    sub_col: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
) {
    let steps = 36usize;
    let start_deg = 135.0_f32;
    let sweep_deg = 270.0_f32;
    let fill_col = color_hex(accent_hex, 0.96);
    let filled_steps = ((fraction.clamp(0.0, 1.0) * steps as f32).round() as usize).min(steps);

    for i in 0..steps {
        let a0 = (start_deg + (i as f32 / steps as f32) * sweep_deg).to_radians();
        let a1 = (start_deg + ((i + 1) as f32 / steps as f32) * sweep_deg).to_radians();
        let x0 = cx + radius * a0.cos();
        let y0 = cy + radius * a0.sin();
        let x1 = cx + radius * a1.cos();
        let y1 = cy + radius * a1.sin();
        let col = if i < filled_steps { fill_col } else { track_col };
        draw_line(rt, x0, y0, x1, y1, 3.8, col, Some(&ctx.round_stroke));
    }

    ctx.draw_text(
        rt,
        value_label,
        RectF::new(cx - radius, cy - 11.5, cx + radius, cy + 7.5),
        13.0,
        true,
        text_col,
        ALIGN_CENTER,
        true,
    );
    ctx.draw_text(
        rt,
        sub_label,
        RectF::new(cx - radius, cy + 7.0, cx + radius, cy + 20.0),
        8.5,
        true,
        sub_col,
        ALIGN_CENTER,
        false,
    );
}

// =============================================================================
// Atelier Desk Notes — Clickable Editorial Desktop File & App Organizer Card
// =============================================================================

pub const NOTES_W_DIP: u32 = 236;
pub const NOTES_H_DIP: u32 = 266;
pub const NOTES_COMPACT_W_DIP: u32 = 248;
pub const NOTES_COMPACT_H_DIP: u32 = 266;
pub const NOTES_COLLAPSED_H_DIP: u32 = 46;
pub const NOTES_PAGE_SIZE: usize = 5;

#[derive(Debug, Clone, Default)]
pub struct DesktopNotesHitMap {
    pub drag_header: RectF,
    pub refresh_btn: RectF,
    pub collapse_btn: RectF,
    pub cat_pills: Vec<(RectF, DesktopNoteCategory)>,
    pub rows: Vec<(RectF, String)>,
    pub prev_page_btn: RectF,
    pub next_page_btn: RectF,
    pub clean_desk_btn: RectF,
}

#[derive(Debug, Clone)]
pub struct DesktopNotesView {
    pub title: String,
    pub items: Vec<DesktopNoteItem>,
    pub category: DesktopNoteCategory,
    pub page: usize,
    pub page_size: usize,
    pub collapsed: bool,
    pub hovered_row: Option<usize>,
    pub clean_desktop_icons: bool,
    pub show_clean_toggle: bool,
    pub card_accent_hex: String,
    pub theme: CustomTheme,
    pub accent_hex: String,
}

impl Default for DesktopNotesView {
    fn default() -> Self {
        Self {
            title: "PROGRAM".into(),
            items: Vec::new(),
            category: DesktopNoteCategory::Apps,
            page: 0,
            page_size: NOTES_PAGE_SIZE,
            collapsed: false,
            hovered_row: None,
            clean_desktop_icons: true,
            show_clean_toggle: false,
            card_accent_hex: "#7CE8B5".into(),
            theme: CustomTheme::pixel_lab(),
            accent_hex: "#7CE8B5".into(),
        }
    }
}

pub fn draw_desktop_notes_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    canvas_w: f32,
    canvas_h: f32,
    v: &DesktopNotesView,
) -> DesktopNotesHitMap {
    let mut hits = DesktopNotesHitMap::default();
    let is_pixel = v.theme.id.eq_ignore_ascii_case("pixel-lab");
    let is_vintage = v.theme.id.eq_ignore_ascii_case("retro-vintage");
    let is_diegetic = is_pixel || is_vintage;
    let accent = if v.card_accent_hex.starts_with('#') {
        v.card_accent_hex.as_str()
    } else {
        v.accent_hex.as_str()
    };
    let tokens = v.theme.tokens();
    let is_crt_card = is_vintage && !v.show_clean_toggle;
    let text_col = if is_crt_card {
        // Warm dark forest ink matching the hand-inked illustration & laptop display
        color_rgba(22, 31, 22, 0.96)
    } else {
        color_tuple(tokens.foreground, 0.97)
    };
    let sub_col = if is_crt_card {
        color_rgba(72, 89, 64, 0.92)
    } else {
        color_tuple(tokens.muted_foreground, 0.92)
    };
    let op = if is_vintage {
        0.84
    } else if is_pixel {
        0.96
    } else {
        (v.theme.widget_opacity + 0.04).clamp(0.80, 0.95)
    };
    let rad = if is_crt_card {
        0.0
    } else if is_vintage {
        7.0
    } else if is_pixel {
        5.0
    } else {
        v.theme.corner_radius.clamp(16.0, 24.0)
    };

    let card = if is_crt_card {
        // 100% edge-to-edge flush pane sitting cleanly inside the green monitor bezel (zero gaps!)
        RectF::new(0.0, 0.0, canvas_w, canvas_h)
    } else {
        RectF::new(8.0, 8.0, canvas_w - 8.0, canvas_h - 8.0)
    };
    if is_crt_card {
        // Sunlit warm-cream studio app canvas harmonizing with the hand-inked monitor & laptop
        fill_rounded_rect(rt, card, 0.0, color_rgba(244, 237, 212, 0.97));
        // Sleek olive-parchment top toolbar matching the illustrated studio window chrome
        fill_rounded_rect(
            rt,
            RectF::new(card.left, card.top, card.right, card.top + 35.0),
            0.0,
            color_rgba(222, 213, 181, 0.98),
        );
        // Subtle top bezel shadow so the glass sits recessed inside the physical green monitor frame
        draw_line(rt, card.left, card.top + 0.5, card.right, card.top + 0.5, 1.5, color_rgba(32, 46, 28, 0.42), None);
        // Crisp 1px vertical pane splitter between PROGRAM (left) and DOKUMEN (right)
        if v.category == DesktopNoteCategory::Apps {
            draw_line(
                rt,
                card.right - 0.5,
                card.top,
                card.right - 0.5,
                card.bottom,
                1.0,
                color_rgba(74, 92, 62, 0.42),
                None,
            );
        } else {
            draw_line(
                rt,
                card.left + 0.5,
                card.top,
                card.left + 0.5,
                card.bottom,
                1.0,
                color_rgba(255, 252, 238, 0.55),
                None,
            );
        }
        // Soft sunlit warm screen glaze across the bottom
        draw_line(rt, card.left, card.bottom - 0.5, card.right, card.bottom - 0.5, 1.0, color_rgba(44, 62, 36, 0.28), None);
    } else {
        // Soft ambient shadow cast onto the studio backdrop
        draw_soft_shadow(rt, card, rad, if is_diegetic { 0.44 } else { 0.46 * op });
        fill_rounded_rect(rt, card, rad, color_hex(&v.theme.surface_hex, if is_vintage { 0.86 } else { op }));
    }

    let hdr_b = if is_crt_card { card.top + 35.0 } else { card.top + 40.0 };
    if is_diegetic {
        // Sleek accent top bar
        fill_rounded_rect(
            rt,
            RectF::new(card.left + 12.0, card.top + if is_crt_card { 2.0 } else { 1.0 }, card.left + 58.0, card.top + if is_crt_card { 4.0 } else { 3.0 }),
            1.5,
            color_hex(accent, 0.94),
        );
        if is_vintage && !is_crt_card {
            stroke_rounded_rect(
                rt,
                card.inflate(-0.5, -0.5),
                rad,
                0.9,
                color_hex(&v.theme.border_hex, 0.34),
            );
            draw_line(
                rt,
                card.left + 14.0,
                card.top + 1.0,
                card.right - 14.0,
                card.top + 1.0,
                1.0,
                color_rgba(255, 224, 180, 0.14),
                None,
            );
        } else if !is_crt_card {
            stroke_rounded_rect(
                rt,
                card.inflate(-0.5, -0.5),
                rad,
                1.0,
                color_tuple(tokens.border_strong, 0.55),
            );
        }
        // Optical 3D radially shaded metallic pin head (wall/bookshelf cards only, never on CRT screen!)
        if !is_crt_card {
            let pin_cx = card.mid_x();
            let pin_cy = card.top + 3.5;
            ctx.fill_radial_ellipse(
                rt,
                pin_cx + 1.4,
                pin_cy + 2.4,
                6.5,
                5.0,
                color_rgba(0, 0, 0, 0.46),
                color_rgba(0, 0, 0, 0.18),
                color_rgba(0, 0, 0, 0.0),
            );
            if is_vintage {
                ctx.fill_radial_ellipse(
                    rt,
                    pin_cx,
                    pin_cy,
                    4.0,
                    4.0,
                    color_rgba(255, 242, 206, 0.96),
                    color_hex("#D49546", 0.98),
                    color_rgba(88, 52, 20, 0.95),
                );
            } else {
                ctx.fill_radial_ellipse(
                    rt,
                    pin_cx,
                    pin_cy,
                    4.0,
                    4.0,
                    color_rgba(255, 255, 255, 0.85),
                    color_hex(accent, 0.98),
                    color_rgba(24, 34, 48, 0.95),
                );
            }
        }

        // Crisp hairline header divider
        draw_line(
            rt,
            if is_crt_card { card.left + 8.0 } else { card.left + 12.0 },
            hdr_b,
            if is_crt_card { card.right - 8.0 } else { card.right - 12.0 },
            hdr_b,
            0.85,
            if is_crt_card { color_rgba(62, 78, 54, 0.34) } else { color_hex(accent, 0.24) },
            None,
        );
        if is_vintage && !is_crt_card {
            draw_line(
                rt,
                card.left + 12.0,
                card.top + 40.5,
                card.right - 12.0,
                card.top + 40.5,
                0.7,
                color_hex(&v.theme.border_hex, 0.22),
                None,
            );
        }
    } else {
        stroke_rounded_rect(
            rt,
            card.inflate(-0.5, -0.5),
            rad,
            1.0,
            color_tuple(tokens.border_strong, 0.35),
        );
        fill_rounded_rect(
            rt,
            RectF::new(card.left + 18.0, card.top + 1.0, card.left + 64.0, card.top + 3.2),
            1.5,
            color_hex(accent, 0.92),
        );
    }

    // Header row (draggable)
    hits.drag_header = RectF::new(card.left, card.top, card.right - 64.0, hdr_b);

    // Crisp 24×24 CPUI-style vector category icon in header
    let compact_hdr = card.width() < 224.0;
    let hdr_icon = match v.category {
        DesktopNoteCategory::Apps => VectorIcon::AppGrid,
        DesktopNoteCategory::Folders => VectorIcon::Folder,
        _ => VectorIcon::FileText,
    };
    let hdr_ico_y = card.top + if is_crt_card { 11.5 } else { 14.0 };
    let hdr_ico_r = if compact_hdr {
        RectF::new(card.left + 8.0, hdr_ico_y, card.left + 21.0, hdr_ico_y + 13.0)
    } else {
        RectF::new(card.left + 11.0, hdr_ico_y - 1.0, card.left + 26.0, hdr_ico_y + 14.0)
    };
    draw_vector_icon(rt, ctx, hdr_icon, hdr_ico_r, color_hex(accent, 0.98), 1.15);

    let filtered = filter_desktop_notes(&v.items, v.category);
    let hdr_top = card.top + if is_crt_card { 7.0 } else { 9.0 };
    let hdr_bot = hdr_top + 22.0;
    let (title_r, title_sz, badge_r, ref_r, col_r) = if compact_hdr {
        (
            RectF::new(card.left + 24.0, hdr_top, card.right - 71.0, hdr_bot),
            10.2,
            RectF::new(card.right - 70.0, hdr_top + 2.5, card.right - 47.0, hdr_bot - 2.5),
            RectF::new(card.right - 44.0, hdr_top + 1.0, card.right - 26.0, hdr_bot - 1.0),
            RectF::new(card.right - 24.0, hdr_top + 1.0, card.right - 6.0, hdr_bot - 1.0),
        )
    } else {
        (
            RectF::new(card.left + 30.0, hdr_top, card.right - 94.0, hdr_bot),
            11.2,
            RectF::new(card.right - 92.0, hdr_top + 2.5, card.right - 60.0, hdr_bot - 2.5),
            RectF::new(card.right - 56.0, hdr_top, card.right - 34.0, hdr_bot),
            RectF::new(card.right - 30.0, hdr_top, card.right - 8.0, hdr_bot),
        )
    };
    hits.drag_header = RectF::new(card.left, card.top, ref_r.left - 2.0, hdr_b);
    ctx.draw_text(rt, &v.title, title_r, title_sz, true, text_col, ALIGN_LEFT, false);

    // Count pill (retro LED badge)
    fill_rounded_rect(
        rt,
        badge_r,
        if is_diegetic { 3.5 } else { 8.5 },
        color_hex(accent, if is_crt_card { 0.16 } else { 0.18 }),
    );
    ctx.draw_text(
        rt,
        &format!("{}", filtered.len()),
        badge_r,
        if compact_hdr { 9.0 } else { 10.0 },
        true,
        color_hex(accent, 0.98),
        ALIGN_CENTER,
        true,
    );

    // Refresh & Collapse buttons (rendered with crisp 24×24 vector icons!)
    hits.refresh_btn = ref_r;
    hits.collapse_btn = col_r;
    let btn_rad = if is_diegetic { 4.0 } else { 7.0 };
    let subtle_fill = if is_crt_card {
        color_rgba(40, 56, 36, 0.09)
    } else if is_vintage {
        color_rgba(255, 224, 182, 0.085)
    } else {
        color_tuple(tokens.muted, 0.55)
    };
    let ico_pad = if compact_hdr { -3.5 } else { -5.0 };
    fill_rounded_rect(rt, ref_r, btn_rad, subtle_fill);
    draw_vector_icon(rt, ctx, VectorIcon::Refresh, ref_r.inflate(ico_pad, ico_pad), sub_col, 1.1);
    fill_rounded_rect(rt, col_r, btn_rad, subtle_fill);
    draw_vector_icon(
        rt,
        ctx,
        if v.collapsed { VectorIcon::ChevronDown } else { VectorIcon::ChevronUp },
        col_r.inflate(ico_pad, ico_pad),
        sub_col,
        1.15,
    );

    if v.collapsed || canvas_h < 96.0 {
        return hits;
    }

    // Paginated clickable rows
    let page_size = v.page_size.max(3);
    let total_pages = (filtered.len().max(1) + page_size - 1) / page_size;
    let cur_page = v.page.min(total_pages.saturating_sub(1));
    let start = cur_page * page_size;

    let list_top = hdr_b + if is_crt_card { 3.0 } else if is_vintage { 3.0 } else { 6.0 };
    let foot_y = card.bottom - if is_crt_card { 28.0 } else if is_vintage { 33.0 } else { 38.0 };
    let avail_h = (foot_y - list_top - 3.0).max(40.0);
    let row_h = if is_vintage {
        (avail_h / page_size as f32).clamp(23.0, 38.0)
    } else {
        (avail_h / page_size as f32).clamp(32.0, 44.0)
    };
    let row_rad = if is_pixel { 4.5 } else { 8.5 };

    if filtered.is_empty() {
        ctx.draw_text(
            rt,
            "Kosong",
            RectF::new(card.left + 14.0, list_top + 28.0, card.right - 14.0, list_top + 54.0),
            11.5,
            false,
            sub_col,
            ALIGN_CENTER,
            false,
        );
    } else {
        for (i, item) in filtered.iter().skip(start).take(page_size).enumerate() {
            let ry = list_top + i as f32 * row_h;
            if ry + row_h > foot_y + 2.0 {
                break;
            }
            let row_r = RectF::new(card.left + 10.0, ry + 1.5, card.right - 10.0, ry + row_h - 1.5);
            hits.rows.push((row_r, item.full_path.clone()));
            let is_hovered = v.hovered_row == Some(i);

            if is_hovered {
                fill_rounded_rect(rt, row_r, row_rad, color_hex(accent, 0.16));
                stroke_rounded_rect(
                    rt,
                    row_r.inflate(-0.5, -0.5),
                    row_rad,
                    1.0,
                    color_hex(accent, 0.52),
                );
            } else if i % 2 == 0 {
                fill_rounded_rect(
                    rt,
                    row_r,
                    row_rad,
                    if is_crt_card {
                        color_rgba(58, 76, 48, 0.065)
                    } else if is_vintage {
                        color_rgba(255, 228, 192, 0.042)
                    } else if is_pixel {
                        color_rgba(255, 255, 255, 0.032)
                    } else {
                        color_rgba(255, 255, 255, 0.036)
                    },
                );
            }

            let fallback_icon = match item.category {
                DesktopNoteCategory::Apps => VectorIcon::AppGrid,
                DesktopNoteCategory::Folders => VectorIcon::Folder,
                _ => VectorIcon::FileText,
            };

            let ico_sz = (row_h - 10.0).clamp(22.0, 26.0);
            let ico_y = row_r.top + (row_r.height() - ico_sz) * 0.5;
            let ico_r = RectF::new(row_r.left + 6.0, ico_y, row_r.left + 6.0 + ico_sz, ico_y + ico_sz);
            let mut drew_icon = false;
            if let Some(png) = &item.icon_png {
                if let Some(bmp) = ctx.decode_bitmap(rt, png) {
                    ctx.draw_rounded_bitmap(rt, &bmp, ico_r, if is_pixel { 3.5 } else { 6.0 }, 1.0);
                    drew_icon = true;
                }
            }
            if !drew_icon {
                fill_rounded_rect(rt, ico_r, if is_diegetic { 3.5 } else { 6.5 }, color_hex(accent, 0.18));
                draw_vector_icon(rt, ctx, fallback_icon, ico_r.inflate(-4.0, -4.0), color_hex(accent, 0.98), 1.15);
            }

            let tag_r = RectF::new(row_r.right - 50.0, row_r.top + 6.5, row_r.right - 5.0, row_r.bottom - 6.5);
            fill_rounded_rect(
                rt,
                tag_r,
                if is_diegetic { 3.5 } else { 5.5 },
                if is_hovered {
                    color_hex(accent, 0.24)
                } else if is_crt_card {
                    color_rgba(44, 62, 38, 0.11)
                } else if is_vintage {
                    color_rgba(255, 224, 182, 0.09)
                } else {
                    color_rgba(255, 255, 255, 0.06)
                },
            );
            ctx.draw_text(
                rt,
                &item.ext_label,
                tag_r,
                8.5,
                true,
                if is_hovered { color_hex(accent, 1.0) } else { sub_col },
                ALIGN_CENTER,
                true,
            );

            let name_r = RectF::new(ico_r.right + 8.0, row_r.top + 1.0, tag_r.left - 6.0, row_r.bottom - 1.0);
            if is_pixel {
                ctx.draw_text(
                    rt,
                    &item.name,
                    RectF::new(name_r.left, name_r.top + 1.0, name_r.right, name_r.bottom + 1.0),
                    11.5,
                    is_hovered,
                    color_rgba(0, 0, 0, 0.52),
                    ALIGN_LEFT,
                    false,
                );
            }
            ctx.draw_text(
                rt,
                &item.name,
                name_r,
                11.5,
                is_hovered,
                text_col,
                ALIGN_LEFT,
                false,
            );
        }
    }

    // Footer: Pagination + Optional Clean Desktop toggle
    draw_line(
        rt,
        card.left + 10.0,
        foot_y,
        card.right - 10.0,
        foot_y,
        1.0,
        if is_pixel || is_vintage {
            color_hex(&v.theme.border_hex, 0.30)
        } else {
            color_rgba(255, 255, 255, 0.08)
        },
        None,
    );

    let compact_foot = card.width() < 230.0;
    let btn_top = foot_y + if is_crt_card { 3.0 } else if is_vintage { 5.0 } else { 7.0 };
    let btn_bot = btn_top + if is_crt_card { 21.0 } else { 23.0 };
    let (prev_r, next_r) = if compact_foot {
        (
            RectF::new(card.left + 8.0, btn_top, card.left + 28.0, btn_bot),
            RectF::new(card.left + 62.0, btn_top, card.left + 82.0, btn_bot),
        )
    } else {
        (
            RectF::new(card.left + 10.0, btn_top, card.left + 34.0, btn_bot),
            RectF::new(card.left + 80.0, btn_top, card.left + 104.0, btn_bot),
        )
    };
    hits.prev_page_btn = prev_r;
    hits.next_page_btn = next_r;
    fill_rounded_rect(rt, prev_r, btn_rad, subtle_fill);
    fill_rounded_rect(rt, next_r, btn_rad, subtle_fill);
    let chev_pad = if compact_foot { -4.5 } else { -5.5 };
    draw_vector_icon(rt, ctx, VectorIcon::ChevronLeft, prev_r.inflate(chev_pad, chev_pad), text_col, 1.2);
    draw_vector_icon(rt, ctx, VectorIcon::ChevronRight, next_r.inflate(chev_pad, chev_pad), text_col, 1.2);
    ctx.draw_text(
        rt,
        &format!("{}/{}", cur_page + 1, total_pages),
        RectF::new(prev_r.right + 1.0, btn_top, next_r.left - 1.0, btn_bot),
        if compact_foot { 9.2 } else { 10.0 },
        true,
        sub_col,
        ALIGN_CENTER,
        true,
    );

    if v.show_clean_toggle {
        let clean_left = if compact_foot {
            (next_r.right + 6.0).min(card.right - 34.0)
        } else {
            card.right - 120.0
        };
        let clean_r = RectF::new(clean_left, btn_top, card.right - 8.0, btn_bot);
        hits.clean_desk_btn = clean_r;
        fill_rounded_rect(
            rt,
            clean_r,
            if is_diegetic { 4.0 } else { 11.0 },
            if v.clean_desktop_icons {
                color_hex(accent, 0.20)
            } else {
                subtle_fill
            },
        );
        let eye_col = if v.clean_desktop_icons { color_hex(accent, 1.0) } else { sub_col };
        let eye_icon = if v.clean_desktop_icons { VectorIcon::EyeOff } else { VectorIcon::Eye };
        if clean_r.width() < 56.0 {
            draw_vector_icon(rt, ctx, eye_icon, clean_r.inflate(-5.0, -4.5), eye_col, 1.15);
        } else {
            let eye_r = RectF::new(clean_r.left + 5.0, clean_r.top + 4.5, clean_r.left + 19.0, clean_r.bottom - 4.5);
            draw_vector_icon(rt, ctx, eye_icon, eye_r, eye_col, 1.15);
            let lbl = if compact_foot {
                if v.clean_desktop_icons { "Bersih" } else { "Ikon" }
            } else if v.clean_desktop_icons {
                "Ikon Sembunyi"
            } else {
                "Ikon Tampil"
            };
            ctx.draw_text(
                rt,
                lbl,
                RectF::new(eye_r.right + 2.0, clean_r.top, clean_r.right - 4.0, clean_r.bottom),
                if compact_foot { 8.8 } else { 9.2 },
                true,
                eye_col,
                ALIGN_CENTER,
                false,
            );
        }
    } else if card.width() >= 200.0 {
        ctx.draw_text(
            rt,
            "Klik buka · Scroll",
            RectF::new(next_r.right + 8.0, btn_top, card.right - 12.0, btn_bot),
            9.5,
            false,
            sub_col,
            ALIGN_RIGHT,
            false,
        );
    }

    hits
}
