use crate::d2d::{
    color_hex, color_rgba, draw_line, draw_soft_shadow, fill_circle, fill_rounded_rect,
    stroke_rounded_rect, D2dContext, ALIGN_CENTER, ALIGN_LEFT,
};
use crate::text_input::TextInputState;
use island_core::geometry::RectF;
use island_core::launcher_index::{LauncherCategory, LauncherEntry};
use island_core::theme::CustomTheme;
use island_core::tiling::TileLayout;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

pub const LAUNCHER_W_DIP: u32 = 680;
pub const LAUNCHER_H_DIP: u32 = 420;

#[derive(Debug, Clone, Default)]
pub struct LauncherHitMap {
    pub filter_tabs: Vec<(usize, RectF)>,
    pub result_rows: Vec<(usize, RectF)>,
    pub quick_chips: Vec<(String, RectF)>,
    pub panel_rect: RectF,
}

#[derive(Debug, Clone)]
pub struct LauncherViewState {
    pub input: TextInputState,
    pub filter_idx: usize,
    pub results: Vec<LauncherEntry>,
    pub selected: usize,
    pub now_ms: i64,
    pub tiling_enabled: bool,
    pub tiling_layout: TileLayout,
    pub theme: CustomTheme,
    pub accent_hex: String,
}

impl Default for LauncherViewState {
    fn default() -> Self {
        Self {
            input: TextInputState::default(),
            filter_idx: 0,
            results: Vec::new(),
            selected: 0,
            now_ms: 0,
            tiling_enabled: false,
            tiling_layout: TileLayout::Bsp,
            theme: CustomTheme::default(),
            accent_hex: "#38BDF8".into(),
        }
    }
}

/// Draw **Atelier Lens** — an original Split-Pane Obsidian Editorial launcher (`680×420` DIP).
/// Distinct from Rofi / Seelen-UI: left list with hairline active rail + right Live Context Inspector & quick actions.
pub fn draw_launcher_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    canvas_w: f32,
    canvas_h: f32,
    v: &LauncherViewState,
) -> LauncherHitMap {
    let mut hits = LauncherHitMap::default();
    let pad = 16.0_f32;
    let panel = RectF::new(pad, pad, canvas_w - pad, canvas_h - pad);
    hits.panel_rect = panel;
    let rad = v.theme.corner_radius.clamp(16.0, 26.0);
    let accent = &v.accent_hex;

    // Soft editorial ambient elevation
    draw_soft_shadow(rt, panel, rad, 0.55);

    // Deep obsidian/studio shell with theme-unified hairline rim
    let is_vintage = v.theme.id.eq_ignore_ascii_case("retro-vintage");
    fill_rounded_rect(rt, panel, rad, color_hex(&v.theme.surface_hex, 0.96));
    stroke_rounded_rect(
        rt,
        panel.inflate(-0.5, -0.5),
        rad,
        1.0,
        if is_vintage {
            color_hex(&v.theme.border_hex, 0.42)
        } else {
            color_rgba(255, 255, 255, 0.12)
        },
    );

    // Top Search Header (clean editorial underline, no heavy input box)
    let search_top = panel.top + 14.0;
    let search_h = 44.0_f32;
    let glyph_r = RectF::new(panel.left + 18.0, search_top, panel.left + 44.0, search_top + search_h);
    ctx.draw_glyph(rt, "\u{E721}", glyph_r, 16.0, color_hex(accent, 0.95));

    let text_r = RectF::new(
        glyph_r.right + 8.0,
        search_top,
        panel.right - 130.0,
        search_top + search_h,
    );
    if v.input.text.is_empty() {
        ctx.draw_text(
            rt,
            "Cari jendela (@), RDP/SSH, '+ catatan Obsidian', '> cmd'…",
            text_r,
            14.2,
            false,
            color_rgba(148, 163, 184, 0.72),
            ALIGN_LEFT,
            false,
        );
    } else {
        if v.input.select_all {
            let sw = ctx.measure_text_width(&v.input.text, 15.5, false).min(text_r.width());
            fill_rounded_rect(
                rt,
                RectF::new(text_r.left, text_r.mid_y() - 10.0, text_r.left + sw + 3.0, text_r.mid_y() + 10.0),
                4.0,
                color_hex(accent, 0.35),
            );
        }
        ctx.draw_text(
            rt,
            &v.input.text,
            text_r,
            15.5,
            false,
            color_hex(&v.theme.text_hex, 1.0),
            ALIGN_LEFT,
            false,
        );
    }
    if v.input.caret_visible(v.now_ms) {
        let pw = ctx.measure_text_width(v.input.text_before_cursor(), 15.5, false);
        let cx = (text_r.left + pw).min(text_r.right - 2.0);
        draw_line(
            rt,
            cx,
            text_r.mid_y() - 9.0,
            cx,
            text_r.mid_y() + 9.0,
            1.6,
            color_hex(accent, 1.0),
            None,
        );
    }

    // Top-right Atelier Lens pill tag
    let badge_r = RectF::new(panel.right - 118.0, search_top + 10.0, panel.right - 18.0, search_top + 34.0);
    fill_rounded_rect(rt, badge_r, 12.0, color_hex(accent, 0.16));
    ctx.draw_text(
        rt,
        "Atelier Lens",
        badge_r,
        10.5,
        true,
        color_hex(accent, 0.96),
        ALIGN_CENTER,
        false,
    );

    // Accent hairline divider under search header
    let sep_y = search_top + search_h + 4.0;
    draw_line(
        rt,
        panel.left + 16.0,
        sep_y,
        panel.right - 16.0,
        sep_y,
        1.0,
        color_rgba(255, 255, 255, 0.08),
        None,
    );
    draw_line(
        rt,
        panel.left + 16.0,
        sep_y,
        panel.left + 150.0,
        sep_y,
        1.5,
        color_hex(accent, 0.85),
        None,
    );

    // Filter tabs row (Semua | Jendela | Remote | Aplikasi | Sistem)
    let tab_y = sep_y + 10.0;
    let tabs = ["Semua", "Jendela", "Remote", "Aplikasi", "Sistem"];
    let mut tx = panel.left + 18.0;
    for (idx, lbl) in tabs.iter().enumerate() {
        let tw = (ctx.measure_text_width(lbl, 11.0, true) + 20.0).max(54.0);
        let tr = RectF::new(tx, tab_y, tx + tw, tab_y + 24.0);
        hits.filter_tabs.push((idx, tr));
        let active = idx == v.filter_idx;
        if active {
            fill_rounded_rect(rt, tr, 12.0, color_hex(&v.theme.card_hex, 1.0));
            stroke_rounded_rect(rt, tr.inflate(-0.5, -0.5), 12.0, 1.0, color_hex(accent, 0.45));
        }
        ctx.draw_text(
            rt,
            lbl,
            tr,
            11.0,
            active,
            if active {
                color_hex(&v.theme.text_hex, 1.0)
            } else {
                color_hex(&v.theme.secondary_hex, 0.85)
            },
            ALIGN_CENTER,
            false,
        );
        tx += tw + 6.0;
    }

    // Split-Pane body: Left Results (60%) | Right Live Inspector (40%)
    let body_top = tab_y + 34.0;
    let body_bottom = panel.bottom - 34.0;
    let split_x = panel.left + (panel.width() * 0.60).round();

    draw_line(
        rt,
        split_x,
        body_top + 4.0,
        split_x,
        body_bottom - 4.0,
        1.0,
        color_rgba(255, 255, 255, 0.07),
        None,
    );

    // Left Pane: fuzzy results (up to 5 spacious rows with clean breathing room above footer)
    let mut ry = body_top;
    if v.results.is_empty() {
        ctx.draw_text(
            rt,
            "Tidak ada hasil cocok — ketik '> perintah' untuk shell",
            RectF::new(panel.left + 20.0, body_top + 40.0, split_x - 16.0, body_top + 72.0),
            12.0,
            false,
            color_hex(&v.theme.secondary_hex, 0.8),
            ALIGN_CENTER,
            false,
        );
    } else {
        let win_start = v.selected.saturating_sub(4);
        for (idx, item) in v.results.iter().enumerate().skip(win_start).take(5) {
            let row = RectF::new(panel.left + 14.0, ry, split_x - 12.0, ry + 42.0);
            hits.result_rows.push((idx, row));
            let sel = idx == v.selected;
            if sel {
                fill_rounded_rect(rt, row, 12.0, color_hex(&v.theme.card_hex, 0.96));
                // Signature thin vertical accent rail on left edge
                fill_rounded_rect(
                    rt,
                    RectF::new(row.left + 3.0, row.top + 9.0, row.left + 6.0, row.bottom - 9.0),
                    1.5,
                    color_hex(accent, 1.0),
                );
            }

            let icon_r = RectF::new(row.left + 12.0, row.mid_y() - 13.0, row.left + 38.0, row.mid_y() + 13.0);
            draw_entry_icon(rt, ctx, icon_r, item, accent, &v.theme.card_hex);

            ctx.draw_text(
                rt,
                &item.title,
                RectF::new(icon_r.right + 10.0, row.top + 4.0, row.right - 10.0, row.top + 22.0),
                12.5,
                sel,
                color_hex(&v.theme.text_hex, if sel { 1.0 } else { 0.88 }),
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text(
                rt,
                &item.subtitle,
                RectF::new(icon_r.right + 10.0, row.top + 21.0, row.right - 10.0, row.bottom - 4.0),
                10.5,
                false,
                color_hex(&v.theme.secondary_hex, 0.82),
                ALIGN_LEFT,
                false,
            );
            ry += 44.0;
        }
    }

    // Right Pane: Live Context Inspector + Quick Atelier Chips
    let ins_l = split_x + 14.0;
    let ins_r = panel.right - 16.0;
    if let Some(sel_item) = v.results.get(v.selected) {
        let hero_card = RectF::new(ins_l, body_top, ins_r, body_top + 132.0);
        fill_rounded_rect(rt, hero_card, 16.0, color_hex(&v.theme.card_hex, 0.85));
        stroke_rounded_rect(
            rt,
            hero_card.inflate(-0.5, -0.5),
            16.0,
            1.0,
            color_rgba(255, 255, 255, 0.08),
        );

        let big_icon = RectF::new(
            hero_card.mid_x() - 22.0,
            hero_card.top + 14.0,
            hero_card.mid_x() + 22.0,
            hero_card.top + 58.0,
        );
        draw_entry_icon(rt, ctx, big_icon, sel_item, accent, &v.theme.surface_hex);

        ctx.draw_text(
            rt,
            &sel_item.title,
            RectF::new(hero_card.left + 12.0, big_icon.bottom + 8.0, hero_card.right - 12.0, big_icon.bottom + 28.0),
            13.0,
            true,
            color_hex(&v.theme.text_hex, 1.0),
            ALIGN_CENTER,
            false,
        );
        ctx.draw_text(
            rt,
            sel_item.category.label(),
            RectF::new(hero_card.left + 12.0, big_icon.bottom + 28.0, hero_card.right - 12.0, big_icon.bottom + 44.0),
            10.5,
            true,
            color_hex(accent, 0.95),
            ALIGN_CENTER,
            false,
        );
        ctx.draw_text(
            rt,
            &sel_item.subtitle,
            RectF::new(hero_card.left + 12.0, big_icon.bottom + 44.0, hero_card.right - 12.0, hero_card.bottom - 8.0),
            10.0,
            false,
            color_hex(&v.theme.secondary_hex, 0.85),
            ALIGN_CENTER,
            false,
        );
    }

    // Quick Atelier Actions Grid (2×2 chips) in bottom-right inspector
    let q_top = body_top + 144.0;
    let cw = (ins_r - ins_l - 8.0) * 0.5;
    let ch = 36.0_f32;
    let chips: [(&str, &str, bool); 4] = [
        ("Remote RDP/SSH", "tab:remote", v.filter_idx == 2),
        ("Jendela Aktif", "tab:windows", v.filter_idx == 1),
        ("Screen OCR", "sys:screen_ocr", false),
        ("Bersihkan Temp", "sys:clean_temp", false),
    ];
    for (i, (label, act, highlighted)) in chips.iter().enumerate() {
        let r = i / 2;
        let c = i % 2;
        let cr = RectF::new(
            ins_l + c as f32 * (cw + 8.0),
            q_top + r as f32 * (ch + 8.0),
            ins_l + c as f32 * (cw + 8.0) + cw,
            q_top + r as f32 * (ch + 8.0) + ch,
        );
        hits.quick_chips.push(((*act).to_string(), cr));
        fill_rounded_rect(
            rt,
            cr,
            11.0,
            if *highlighted {
                color_hex(accent, 0.24)
            } else {
                color_hex(&v.theme.card_hex, 0.90)
            },
        );
        ctx.draw_text(
            rt,
            label,
            cr,
            10.5,
            true,
            if *highlighted {
                color_hex(accent, 1.0)
            } else {
                color_hex(&v.theme.text_hex, 0.90)
            },
            ALIGN_CENTER,
            false,
        );
    }

    // Footer keyboard legend
    let foot_y = panel.bottom - 28.0;
    draw_line(
        rt,
        panel.left + 16.0,
        foot_y - 4.0,
        panel.right - 16.0,
        foot_y - 4.0,
        1.0,
        color_rgba(255, 255, 255, 0.06),
        None,
    );
    fill_circle(rt, panel.left + 22.0, foot_y + 9.0, 3.0, color_hex(accent, 0.9));
    ctx.draw_text(
        rt,
        "Enter Buka  ·  Tab Filter  ·  @ Jendela  ·  + Obsidian  ·  Esc Tutup",
        RectF::new(panel.left + 32.0, foot_y, panel.right - 18.0, foot_y + 18.0),
        10.0,
        false,
        color_hex(&v.theme.secondary_hex, 0.78),
        ALIGN_LEFT,
        false,
    );

    hits
}

fn draw_entry_icon(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    item: &LauncherEntry,
    accent: &str,
    bg_hex: &str,
) {
    let r = (rect.width() * 0.28).clamp(7.0, 13.0);
    if let Some(png) = &item.icon_png {
        if let Some(bmp) = ctx.decode_bitmap(rt, png) {
            fill_rounded_rect(rt, rect, r, color_hex(bg_hex, 0.95));
            ctx.draw_rounded_bitmap(rt, &bmp, rect.inflate(-3.0, -3.0), (r - 2.0).max(4.0), 1.0);
            return;
        }
    }
    let (glyph, tint) = match item.category {
        LauncherCategory::Window => ("\u{E737}", "#38BDF8"),
        LauncherCategory::Remote => ("\u{E7F4}", "#30D158"),
        LauncherCategory::Note => ("\u{E70B}", "#BF5AF2"),
        LauncherCategory::App => ("\u{E71D}", accent),
        LauncherCategory::Tiling => ("\u{F0E2}", "#30D158"),
        LauncherCategory::System => ("\u{E713}", "#BF5AF2"),
        LauncherCategory::Math => ("\u{E8EF}", "#FF9F0A"),
        LauncherCategory::Shell => ("\u{E756}", "#38BDF8"),
        LauncherCategory::Web => ("\u{E774}", "#64D2FF"),
    };
    fill_rounded_rect(rt, rect, r, color_hex(tint, 0.18));
    ctx.draw_glyph(rt, glyph, rect, (rect.width() * 0.48).clamp(12.0, 22.0), color_hex(tint, 0.96));
}
