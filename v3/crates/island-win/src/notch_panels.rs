use crate::d2d::{
    color_hex, color_rgba, fill_circle, fill_rounded_rect, stroke_rounded_rect, D2dContext,
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT,
};
use crate::notch_draw::{NotchHitMap, NotchViewState};
use island_core::geometry::RectF;
use island_core::settings::AppSettings;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

fn fmt_mmss(sec: f64) -> String {
    let s = sec.max(0.0).round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

// =========================================================================
// 1. Media Panel (440x208)
// =========================================================================

pub fn draw_media_panel(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let accent_hex = if v.media.is_active {
        &v.media_accent_hex
    } else {
        &settings.palette().accent_hex
    };
    let accent = color_hex(accent_hex, ca);

    // 64x64 r14 Album Art
    let art_r = RectF::new(rect.left + 18.0, rect.top + 12.0, rect.left + 82.0, rect.top + 76.0);
    let mut drew_art = false;
    if let Some(bytes) = &v.media.thumbnail_bytes {
        if let Some(bmp) = ctx.decode_bitmap(rt, bytes) {
            ctx.draw_rounded_bitmap(rt, &bmp, art_r, 14.0, ca);
            drew_art = true;
        }
    }
    if !drew_art {
        fill_rounded_rect(rt, art_r, 14.0, color_rgba(28, 28, 30, ca));
        ctx.draw_glyph(rt, "\u{E8D6}", art_r, 26.0, accent);
    }

    let title = if v.media.title.is_empty() {
        "Tidak Ada Media"
    } else {
        &v.media.title
    };
    let artist = if v.media.artist.is_empty() {
        if v.media.source_app.is_empty() {
            "Putar musik di Spotify / YouTube / Brave"
        } else {
            &v.media.source_app
        }
    } else {
        &v.media.artist
    };

    ctx.draw_text(
        rt,
        title,
        RectF::new(art_r.right + 14.0, art_r.top + 4.0, rect.right - 92.0, art_r.top + 26.0),
        15.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_LEFT,
        false,
    );
    ctx.draw_text(
        rt,
        artist,
        RectF::new(art_r.right + 14.0, art_r.top + 26.0, rect.right - 92.0, art_r.top + 44.0),
        12.5,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_LEFT,
        false,
    );

    // Synced lyrics preview line
    if settings.lyrics_enabled && !v.current_lyric.is_empty() {
        ctx.draw_text(
            rt,
            &v.current_lyric,
            RectF::new(art_r.right + 14.0, art_r.top + 46.0, rect.right - 18.0, art_r.top + 64.0),
            11.5,
            false,
            color_hex(accent_hex, 0.92 * ca),
            ALIGN_LEFT,
            false,
        );
    }

    // 12-band mini FFT visualizer top-right
    let viz_x = rect.right - 84.0;
    let viz_base_y = art_r.top + 38.0;
    for i in 0..12 {
        let e = if v.media.is_playing && settings.audio_fft_enabled {
            v.fft_bands[i].max(0.14)
        } else {
            0.12
        };
        let bh = 3.0 + e * 22.0;
        let x = viz_x + i as f32 * 5.6;
        fill_rounded_rect(
            rt,
            RectF::new(x, viz_base_y - bh, x + 3.0, viz_base_y),
            1.5,
            color_hex(accent_hex, (0.55 + e * 0.45) * ca),
        );
    }

    // Seekable 4px progress bar + tabular elapsed / remaining
    let live_pos = v.media.live_position_sec(v.now_ms);
    let dur = v.media.duration_sec.max(0.0);
    let ratio = if dur > 0.0 {
        (live_pos / dur).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let prog_y = art_r.bottom + 18.0;
    ctx.draw_text(
        rt,
        &fmt_mmss(live_pos),
        RectF::new(rect.left + 18.0, prog_y - 8.0, rect.left + 58.0, prog_y + 10.0),
        11.0,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_LEFT,
        true,
    );
    let rem_str = if dur > 0.0 {
        format!("-{}", fmt_mmss((dur - live_pos).max(0.0)))
    } else {
        "0:00".into()
    };
    ctx.draw_text(
        rt,
        &rem_str,
        RectF::new(rect.right - 60.0, prog_y - 8.0, rect.right - 18.0, prog_y + 10.0),
        11.0,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_RIGHT,
        true,
    );

    let bar_r = RectF::new(rect.left + 62.0, prog_y - 2.0, rect.right - 64.0, prog_y + 2.0);
    hits.media_seek_bar = bar_r.inflate(0.0, 8.0);
    fill_rounded_rect(rt, bar_r, 2.0, color_rgba(44, 44, 46, ca));
    if ratio > 0.005 {
        let fill_w = bar_r.width() * ratio;
        fill_rounded_rect(
            rt,
            RectF::new(bar_r.left, bar_r.top, bar_r.left + fill_w, bar_r.bottom),
            2.0,
            color_rgba(255, 255, 255, 0.92 * ca),
        );
        fill_circle(rt, bar_r.left + fill_w, bar_r.mid_y(), 4.5, color_rgba(255, 255, 255, ca));
    }

    // Transport controls (Prev / Play-Pause / Next)
    let cy = rect.bottom - 30.0;
    let cx = rect.mid_x();
    let prev_r = RectF::new(cx - 82.0, cy - 18.0, cx - 44.0, cy + 18.0);
    let play_r = RectF::new(cx - 22.0, cy - 20.0, cx + 22.0, cy + 20.0);
    let next_r = RectF::new(cx + 44.0, cy - 18.0, cx + 82.0, cy + 18.0);
    hits.media_prev = prev_r;
    hits.media_play = play_r;
    hits.media_next = next_r;

    fill_rounded_rect(rt, prev_r, 18.0, color_rgba(28, 28, 30, 0.8 * ca));
    ctx.draw_glyph(rt, "\u{E892}", prev_r, 16.0, color_rgba(255, 255, 255, 0.92 * ca));

    fill_rounded_rect(rt, play_r, 20.0, color_rgba(255, 255, 255, ca));
    let play_glyph = if v.media.is_playing { "\u{E769}" } else { "\u{E768}" };
    ctx.draw_glyph(rt, play_glyph, play_r, 17.0, color_rgba(0, 0, 0, ca));

    fill_rounded_rect(rt, next_r, 18.0, color_rgba(28, 28, 30, 0.8 * ca));
    ctx.draw_glyph(rt, "\u{E893}", next_r, 16.0, color_rgba(255, 255, 255, 0.92 * ca));
}

// =========================================================================
// 2. Hardware & Control Center Panel (468x252)
// =========================================================================

pub fn draw_hardware_panel(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let hw = &v.hardware;
    let card_w = (rect.width() - 48.0) / 3.0;
    let card_y = rect.top + 12.0;

    let ram_pct = if hw.ram_total_gb > 0.1 {
        (hw.ram_used_gb / hw.ram_total_gb * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let cpu_sub = hw
        .cpu_temp
        .map(|t| format!("{:.0}°C", t))
        .unwrap_or_else(|| "—".into());
    let gpu_sub = hw
        .gpu_temp
        .map(|t| format!("{:.0}°C", t))
        .unwrap_or_else(|| "—".into());
    let ram_sub = format!("{:.1}/{:.0} GB", hw.ram_used_gb, hw.ram_total_gb);

    let cards = [
        ("CPU", format!("{:.0}%", hw.cpu_load), cpu_sub, hw.cpu_load / 100.0, "#0A84FF"),
        ("GPU", format!("{:.0}%", hw.gpu_load), gpu_sub, hw.gpu_load / 100.0, "#30D158"),
        ("RAM", format!("{:.0}%", ram_pct), ram_sub, ram_pct / 100.0, "#BF5AF2"),
    ];

    for (i, (title, val, sub, frac, col_hex)) in cards.iter().enumerate() {
        let x = rect.left + 16.0 + i as f32 * (card_w + 8.0);
        let cr = RectF::new(x, card_y, x + card_w, card_y + 72.0);
        fill_rounded_rect(rt, cr, 14.0, color_rgba(28, 28, 30, ca));
        ctx.draw_text(
            rt,
            title,
            RectF::new(cr.left + 10.0, cr.top + 8.0, cr.left + 54.0, cr.top + 22.0),
            10.5,
            true,
            color_rgba(152, 152, 157, ca),
            ALIGN_LEFT,
            false,
        );
        ctx.draw_text(
            rt,
            sub,
            RectF::new(cr.left + 48.0, cr.top + 8.0, cr.right - 10.0, cr.top + 22.0),
            10.5,
            false,
            color_rgba(152, 152, 157, ca),
            ALIGN_RIGHT,
            true,
        );
        ctx.draw_text(
            rt,
            val,
            RectF::new(cr.left + 10.0, cr.top + 24.0, cr.right - 10.0, cr.top + 50.0),
            19.0,
            true,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            true,
        );
        let bar = RectF::new(cr.left + 10.0, cr.bottom - 12.0, cr.right - 10.0, cr.bottom - 8.0);
        fill_rounded_rect(rt, bar, 2.0, color_rgba(44, 44, 46, ca));
        fill_rounded_rect(
            rt,
            RectF::new(bar.left, bar.top, bar.left + bar.width() * frac.clamp(0.0, 1.0), bar.bottom),
            2.0,
            color_hex(col_hex, ca),
        );
    }

    // Control Center Sliders: Volume & Brightness
    let vol_y = card_y + 84.0;
    let vol_row = RectF::new(rect.left + 16.0, vol_y, rect.right - 16.0, vol_y + 28.0);
    fill_rounded_rect(rt, vol_row, 14.0, color_rgba(28, 28, 30, ca));
    ctx.draw_glyph(
        rt,
        if v.volume_muted { "\u{E74F}" } else { "\u{E767}" },
        RectF::new(vol_row.left + 8.0, vol_row.top, vol_row.left + 32.0, vol_row.bottom),
        13.5,
        color_rgba(255, 255, 255, ca),
    );
    let vol_bar = RectF::new(vol_row.left + 38.0, vol_row.mid_y() - 3.0, vol_row.right - 46.0, vol_row.mid_y() + 3.0);
    hits.vol_bar = vol_bar.inflate(0.0, 10.0);
    fill_rounded_rect(rt, vol_bar, 3.0, color_rgba(58, 58, 60, ca));
    fill_rounded_rect(
        rt,
        RectF::new(vol_bar.left, vol_bar.top, vol_bar.left + vol_bar.width() * (v.volume_percent as f32 / 100.0).clamp(0.0, 1.0), vol_bar.bottom),
        3.0,
        color_hex(&settings.palette().accent_hex, ca),
    );
    ctx.draw_text(
        rt,
        &format!("{}%", v.volume_percent),
        RectF::new(vol_row.right - 42.0, vol_row.top, vol_row.right - 10.0, vol_row.bottom),
        11.0,
        true,
        color_rgba(229, 229, 234, ca),
        ALIGN_RIGHT,
        true,
    );

    let br_y = vol_y + 34.0;
    let br_row = RectF::new(rect.left + 16.0, br_y, rect.right - 16.0, br_y + 28.0);
    fill_rounded_rect(rt, br_row, 14.0, color_rgba(28, 28, 30, ca));
    ctx.draw_glyph(
        rt,
        "\u{E706}",
        RectF::new(br_row.left + 8.0, br_row.top, br_row.left + 32.0, br_row.bottom),
        13.5,
        color_rgba(255, 214, 10, ca),
    );
    let br_bar = RectF::new(br_row.left + 38.0, br_row.mid_y() - 3.0, br_row.right - 46.0, br_row.mid_y() + 3.0);
    hits.bright_bar = br_bar.inflate(0.0, 10.0);
    fill_rounded_rect(rt, br_bar, 3.0, color_rgba(58, 58, 60, ca));
    fill_rounded_rect(
        rt,
        RectF::new(br_bar.left, br_bar.top, br_bar.left + br_bar.width() * (v.brightness_percent as f32 / 100.0).clamp(0.0, 1.0), br_bar.bottom),
        3.0,
        color_rgba(255, 214, 10, ca),
    );
    ctx.draw_text(
        rt,
        &format!("{}%", v.brightness_percent),
        RectF::new(br_row.right - 42.0, br_row.top, br_row.right - 10.0, br_row.bottom),
        11.0,
        true,
        color_rgba(229, 229, 234, ca),
        ALIGN_RIGHT,
        true,
    );

    // Quick Toggle Pills bottom row
    let q_y = br_y + 36.0;
    let qw = (rect.width() - 56.0) / 4.0;
    let q_specs = [
        (if v.is_mic_muted { "Mic Off" } else { "Mic On" }, v.is_mic_muted, "#FF453A"),
        (if v.volume_muted { "Audio Off" } else { "Audio On" }, v.volume_muted, "#FF9F0A"),
        ("Snipping", false, "#0A84FF"),
        ("Pengaturan", false, "#98989D"),
    ];
    for (i, (lbl, active, active_hex)) in q_specs.iter().enumerate() {
        let x = rect.left + 16.0 + i as f32 * (qw + 8.0);
        let qr = RectF::new(x, q_y, x + qw, q_y + 30.0);
        match i {
            0 => hits.ctrl_mic_btn = qr,
            1 => hits.ctrl_mute_btn = qr,
            2 => hits.ctrl_snip_btn = qr,
            _ => hits.ctrl_settings_btn = qr,
        }
        fill_rounded_rect(
            rt,
            qr,
            12.0,
            if *active {
                color_hex(active_hex, 0.25 * ca)
            } else {
                color_rgba(28, 28, 30, ca)
            },
        );
        ctx.draw_text(
            rt,
            lbl,
            qr,
            11.5,
            true,
            if *active {
                color_hex(active_hex, ca)
            } else {
                color_rgba(242, 242, 247, ca)
            },
            ALIGN_CENTER,
            false,
        );
    }
}

// =========================================================================
// 3. Focus Timer Panel (440x198)
// =========================================================================

pub fn draw_focus_panel(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let accent_hex = &settings.palette().accent_hex;
    let mins = v.focus_remain_sec / 60;
    let secs = v.focus_remain_sec % 60;
    let timer_str = format!("{:02}:{:02}", mins, secs);

    ctx.draw_text(
        rt,
        &timer_str,
        RectF::new(rect.left + 20.0, rect.top + 12.0, rect.right - 20.0, rect.top + 66.0),
        42.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_CENTER,
        true,
    );

    // Progress bar
    let bar = RectF::new(rect.left + 40.0, rect.top + 74.0, rect.right - 40.0, rect.top + 79.0);
    fill_rounded_rect(rt, bar, 2.5, color_rgba(44, 44, 46, ca));
    let frac = if v.focus_total_sec > 0 {
        (v.focus_remain_sec as f32 / v.focus_total_sec as f32).clamp(0.0, 1.0)
    } else {
        1.0
    };
    fill_rounded_rect(
        rt,
        RectF::new(bar.left, bar.top, bar.left + bar.width() * frac, bar.bottom),
        2.5,
        if v.is_focus_running {
            color_rgba(48, 209, 88, ca)
        } else {
            color_hex(accent_hex, ca)
        },
    );

    // Preset chips: 15m, 25m, 45m
    let py = rect.top + 90.0;
    let presets = [(15, "15 mnt"), (25, "25 mnt"), (45, "45 mnt")];
    let pw = 68.0;
    let start_x = rect.mid_x() - (pw * 3.0 + 16.0) * 0.5;
    for (i, (m, lbl)) in presets.iter().enumerate() {
        let pr = RectF::new(start_x + i as f32 * (pw + 8.0), py, start_x + i as f32 * (pw + 8.0) + pw, py + 24.0);
        hits.focus_presets.push((*m, pr));
        let active = v.focus_total_sec == m * 60;
        fill_rounded_rect(
            rt,
            pr,
            12.0,
            if active {
                color_rgba(44, 44, 46, ca)
            } else {
                color_rgba(28, 28, 30, ca)
            },
        );
        ctx.draw_text(
            rt,
            lbl,
            pr,
            11.0,
            active,
            if active {
                color_rgba(255, 255, 255, ca)
            } else {
                color_rgba(152, 152, 157, ca)
            },
            ALIGN_CENTER,
            true,
        );
    }

    // Start/Pause + Reset pills
    let by = rect.bottom - 38.0;
    let toggle_r = RectF::new(rect.mid_x() - 104.0, by, rect.mid_x() + 18.0, by + 30.0);
    let reset_r = RectF::new(toggle_r.right + 10.0, by, rect.mid_x() + 104.0, by + 30.0);
    hits.focus_toggle = toggle_r;
    hits.focus_reset = reset_r;

    fill_rounded_rect(
        rt,
        toggle_r,
        15.0,
        if v.is_focus_running {
            color_rgba(255, 159, 10, 0.28 * ca)
        } else {
            color_hex(accent_hex, ca)
        },
    );
    ctx.draw_text(
        rt,
        if v.is_focus_running { "Jeda Fokus" } else { "Mulai Fokus" },
        toggle_r,
        12.5,
        true,
        if v.is_focus_running {
            color_rgba(255, 159, 10, ca)
        } else {
            color_rgba(255, 255, 255, ca)
        },
        ALIGN_CENTER,
        false,
    );

    fill_rounded_rect(rt, reset_r, 15.0, color_rgba(44, 44, 46, ca));
    ctx.draw_text(rt, "Reset", reset_r, 12.0, true, color_rgba(229, 229, 234, ca), ALIGN_CENTER, false);
}

// =========================================================================
// 4. Shelf Panel: Files + Local AirDrop QR + Pinned Clipboard (460x224)
// =========================================================================

pub fn draw_shelf_panel(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let accent_hex = &settings.palette().accent_hex;

    // Inline AirDrop QR View takes over the Shelf panel cleanly when sharing a file!
    if let Some(qr) = &v.active_qr {
        let qr_box = RectF::new(rect.left + 20.0, rect.top + 14.0, rect.left + 162.0, rect.top + 156.0);
        fill_rounded_rect(rt, qr_box, 12.0, color_rgba(255, 255, 255, ca));
        if qr.size > 0 && qr.modules.len() == qr.size * qr.size {
            let pad = 14.0;
            let cell = (qr_box.width() - pad * 2.0) / qr.size as f32;
            let black = color_rgba(0, 0, 0, ca);
            for row in 0..qr.size {
                for col in 0..qr.size {
                    if qr.modules[row * qr.size + col] {
                        let mx = qr_box.left + pad + col as f32 * cell;
                        let my = qr_box.top + pad + row as f32 * cell;
                        fill_rounded_rect(rt, RectF::new(mx, my, mx + cell + 0.35, my + cell + 0.35), 0.2, black);
                    }
                }
            }
        }

        let rx = qr_box.right + 16.0;
        ctx.draw_text(
            rt,
            "AirDrop Lokal · Scan QR di HP",
            RectF::new(rx, rect.top + 18.0, rect.right - 16.0, rect.top + 36.0),
            13.0,
            true,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            false,
        );
        ctx.draw_text(
            rt,
            &qr.file_name,
            RectF::new(rx, rect.top + 38.0, rect.right - 16.0, rect.top + 56.0),
            12.0,
            false,
            color_rgba(229, 229, 234, ca),
            ALIGN_LEFT,
            false,
        );
        let url_box = RectF::new(rx, rect.top + 62.0, rect.right - 16.0, rect.top + 92.0);
        fill_rounded_rect(rt, url_box, 10.0, color_rgba(28, 28, 30, ca));
        ctx.draw_text(
            rt,
            &qr.url,
            url_box.inflate(-8.0, 0.0),
            11.0,
            false,
            color_hex(accent_hex, ca),
            ALIGN_LEFT,
            true,
        );

        let copy_r = RectF::new(rx, rect.top + 104.0, rx + 114.0, rect.top + 134.0);
        let close_r = RectF::new(copy_r.right + 8.0, rect.top + 104.0, rect.right - 16.0, rect.top + 134.0);
        hits.shelf_qr_copy = copy_r;
        hits.shelf_qr_close = close_r;
        fill_rounded_rect(rt, copy_r, 12.0, color_hex(accent_hex, ca));
        ctx.draw_text(rt, "Salin URL", copy_r, 12.0, true, color_rgba(255, 255, 255, ca), ALIGN_CENTER, false);
        fill_rounded_rect(rt, close_r, 12.0, color_rgba(44, 44, 46, ca));
        ctx.draw_text(rt, "Tutup QR", close_r, 12.0, true, color_rgba(229, 229, 234, ca), ALIGN_CENTER, false);
        return;
    }

    // Top sub-bar: Berkas | Clipboard + "+ QR File ke HP" + "Hapus"
    let top_y = rect.top + 10.0;
    let tab_f = RectF::new(rect.left + 16.0, top_y, rect.left + 96.0, top_y + 24.0);
    let tab_c = RectF::new(tab_f.right + 6.0, top_y, tab_f.right + 98.0, top_y + 24.0);
    let qr_btn = RectF::new(rect.right - 178.0, top_y, rect.right - 70.0, top_y + 24.0);
    let clr_btn = RectF::new(rect.right - 64.0, top_y, rect.right - 16.0, top_y + 24.0);
    hits.shelf_tab_files = tab_f;
    hits.shelf_tab_clip = tab_c;
    hits.shelf_pick_qr = qr_btn;
    hits.shelf_clear = clr_btn;

    fill_rounded_rect(rt, tab_f, 12.0, if !v.shelf_show_clipboard { color_rgba(44, 44, 46, ca) } else { color_rgba(28, 28, 30, ca) });
    ctx.draw_text(rt, &format!("Berkas ({})", v.shelf_files.len()), tab_f, 11.0, !v.shelf_show_clipboard, color_rgba(255, 255, 255, ca), ALIGN_CENTER, true);

    fill_rounded_rect(rt, tab_c, 12.0, if v.shelf_show_clipboard { color_rgba(44, 44, 46, ca) } else { color_rgba(28, 28, 30, ca) });
    ctx.draw_text(rt, &format!("Clipboard ({})", v.clipboard_items.len()), tab_c, 11.0, v.shelf_show_clipboard, color_rgba(255, 255, 255, ca), ALIGN_CENTER, true);

    fill_rounded_rect(rt, qr_btn, 12.0, color_hex(accent_hex, 0.24 * ca));
    ctx.draw_text(rt, "+ QR File ke HP", qr_btn, 10.5, true, color_hex(accent_hex, ca), ALIGN_CENTER, false);

    fill_rounded_rect(rt, clr_btn, 12.0, color_rgba(28, 28, 30, ca));
    ctx.draw_text(rt, "Hapus", clr_btn, 10.5, false, color_rgba(152, 152, 157, ca), ALIGN_CENTER, false);

    let mut y = top_y + 32.0;
    if !v.shelf_show_clipboard {
        if v.shelf_files.is_empty() {
            ctx.draw_text(
                rt,
                "Tarik & lepas file ke Notch atau klik '+ QR File ke HP'",
                RectF::new(rect.left + 16.0, y + 24.0, rect.right - 16.0, y + 64.0),
                12.0,
                false,
                color_rgba(152, 152, 157, ca),
                ALIGN_CENTER,
                false,
            );
            return;
        }
        for (idx, f) in v.shelf_files.iter().take(4).enumerate() {
            let row = RectF::new(rect.left + 16.0, y, rect.right - 16.0, y + 32.0);
            fill_rounded_rect(rt, row, 10.0, color_rgba(28, 28, 30, ca));
            let ext_r = RectF::new(row.left + 8.0, row.mid_y() - 9.0, row.left + 48.0, row.mid_y() + 9.0);
            fill_rounded_rect(rt, ext_r, 6.0, color_hex(accent_hex, 0.20 * ca));
            ctx.draw_text(rt, &f.extension, ext_r, 9.5, true, color_hex(accent_hex, ca), ALIGN_CENTER, false);

            let qbtn = RectF::new(row.right - 46.0, row.mid_y() - 10.0, row.right - 8.0, row.mid_y() + 10.0);
            hits.shelf_qr_btns.push((idx, qbtn));
            hits.shelf_file_rows.push((idx, RectF::new(row.left, row.top, qbtn.left - 4.0, row.bottom)));

            fill_rounded_rect(rt, qbtn, 8.0, color_rgba(44, 44, 46, ca));
            ctx.draw_text(rt, "QR", qbtn, 10.0, true, color_rgba(255, 255, 255, ca), ALIGN_CENTER, false);

            ctx.draw_text(
                rt,
                &f.file_name,
                RectF::new(ext_r.right + 10.0, row.top, qbtn.left - 56.0, row.bottom),
                12.0,
                true,
                color_rgba(255, 255, 255, ca),
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text(
                rt,
                &f.size_text,
                RectF::new(qbtn.left - 54.0, row.top, qbtn.left - 6.0, row.bottom),
                10.5,
                false,
                color_rgba(152, 152, 157, ca),
                ALIGN_RIGHT,
                true,
            );
            y += 36.0;
        }
    } else {
        if v.clipboard_items.is_empty() {
            ctx.draw_text(
                rt,
                "Belum ada riwayat teks clipboard",
                RectF::new(rect.left + 16.0, y + 24.0, rect.right - 16.0, y + 64.0),
                12.0,
                false,
                color_rgba(152, 152, 157, ca),
                ALIGN_CENTER,
                false,
            );
            return;
        }
        for (idx, c) in v.clipboard_items.iter().take(4).enumerate() {
            let row = RectF::new(rect.left + 16.0, y, rect.right - 16.0, y + 32.0);
            fill_rounded_rect(rt, row, 10.0, color_rgba(28, 28, 30, ca));
            let pin_r = RectF::new(row.right - 34.0, row.mid_y() - 11.0, row.right - 8.0, row.mid_y() + 11.0);
            hits.clip_pin_btns.push((idx, pin_r));
            hits.clip_rows.push((idx, RectF::new(row.left, row.top, pin_r.left - 4.0, row.bottom)));

            fill_rounded_rect(
                rt,
                pin_r,
                8.0,
                if c.is_pinned {
                    color_rgba(255, 214, 10, 0.24 * ca)
                } else {
                    color_rgba(44, 44, 46, ca)
                },
            );
            ctx.draw_text(
                rt,
                if c.is_pinned { "★" } else { "☆" },
                pin_r,
                12.5,
                true,
                if c.is_pinned {
                    color_rgba(255, 214, 10, ca)
                } else {
                    color_rgba(152, 152, 157, ca)
                },
                ALIGN_CENTER,
                false,
            );

            let preview = c.text.replace('\n', " ");
            ctx.draw_text(
                rt,
                &preview,
                RectF::new(row.left + 12.0, row.top, pin_r.left - 8.0, row.bottom),
                11.5,
                c.is_pinned,
                color_rgba(242, 242, 247, ca),
                ALIGN_LEFT,
                false,
            );
            y += 36.0;
        }
    }
}

// =========================================================================
// 5. Calendar + Weather + To-Do Panel (468x274, 2 Columns)
// =========================================================================

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Sakamoto's algorithm: 0 = Sun .. 6 = Sat
fn weekday_of_first(year: i32, month: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let m = (month.clamp(1, 12) - 1) as usize;
    ((y + y / 4 - y / 100 + y / 400 + T[m] + 1).rem_euclid(7)) as u32
}

fn month_name_id(month: u32) -> &'static str {
    match month {
        1 => "Januari",
        2 => "Februari",
        3 => "Maret",
        4 => "April",
        5 => "Mei",
        6 => "Juni",
        7 => "Juli",
        8 => "Agustus",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        _ => "Desember",
    }
}

pub fn draw_calendar_panel(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let accent_hex = &settings.palette().accent_hex;
    let left_col = RectF::new(rect.left + 16.0, rect.top + 10.0, rect.left + 224.0, rect.bottom - 12.0);
    let right_col = RectF::new(left_col.right + 12.0, rect.top + 10.0, rect.right - 16.0, rect.bottom - 12.0);

    // Left column: Month header + prev/next
    let prev_r = RectF::new(left_col.left, left_col.top, left_col.left + 22.0, left_col.top + 22.0);
    let next_r = RectF::new(left_col.right - 22.0, left_col.top, left_col.right, left_col.top + 22.0);
    hits.cal_prev = prev_r;
    hits.cal_next = next_r;
    fill_rounded_rect(rt, prev_r, 8.0, color_rgba(28, 28, 30, ca));
    ctx.draw_text(rt, "‹", prev_r, 13.0, true, color_rgba(229, 229, 234, ca), ALIGN_CENTER, false);
    fill_rounded_rect(rt, next_r, 8.0, color_rgba(28, 28, 30, ca));
    ctx.draw_text(rt, "›", next_r, 13.0, true, color_rgba(229, 229, 234, ca), ALIGN_CENTER, false);

    ctx.draw_text(
        rt,
        &format!("{} {}", month_name_id(v.cal_month), v.cal_year),
        RectF::new(prev_r.right + 4.0, left_col.top, next_r.left - 4.0, left_col.top + 22.0),
        12.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_CENTER,
        true,
    );

    // Day-of-week header
    let dows = ["M", "S", "S", "R", "K", "J", "S"];
    let cell_w = left_col.width() / 7.0;
    let dow_y = left_col.top + 26.0;
    for (i, d) in dows.iter().enumerate() {
        ctx.draw_text(
            rt,
            d,
            RectF::new(left_col.left + i as f32 * cell_w, dow_y, left_col.left + (i + 1) as f32 * cell_w, dow_y + 14.0),
            9.5,
            true,
            color_rgba(142, 142, 147, ca),
            ALIGN_CENTER,
            false,
        );
    }

    // Calendar grid
    let start_wd = weekday_of_first(v.cal_year, v.cal_month);
    let total_days = days_in_month(v.cal_year, v.cal_month);
    let grid_top = dow_y + 16.0;
    let row_h = 19.0;
    for day in 1..=total_days {
        let idx = start_wd + (day - 1);
        let r = idx / 7;
        let c = idx % 7;
        let cell = RectF::new(
            left_col.left + c as f32 * cell_w,
            grid_top + r as f32 * row_h,
            left_col.left + (c + 1) as f32 * cell_w,
            grid_top + (r + 1) as f32 * row_h,
        );
        let is_today = v.cal_year == v.today_year && v.cal_month == v.today_month && day == v.today_day;
        if is_today {
            fill_circle(rt, cell.mid_x(), cell.mid_y(), 8.5, color_hex(accent_hex, ca));
        }
        ctx.draw_text(
            rt,
            &day.to_string(),
            cell,
            10.5,
            is_today,
            if is_today {
                color_rgba(255, 255, 255, ca)
            } else {
                color_rgba(229, 229, 234, 0.9 * ca)
            },
            ALIGN_CENTER,
            true,
        );
    }

    // Weather card bottom-left
    let w_card = RectF::new(left_col.left, left_col.bottom - 46.0, left_col.right, left_col.bottom);
    fill_rounded_rect(rt, w_card, 12.0, color_rgba(28, 28, 30, ca));
    let temp_str = if v.weather.available {
        format!("{:.0}°", v.weather.temp_c)
    } else {
        v.weather_temp_text.clone()
    };
    ctx.draw_text(
        rt,
        &temp_str,
        RectF::new(w_card.left + 10.0, w_card.top, w_card.left + 58.0, w_card.bottom),
        20.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_LEFT,
        true,
    );
    ctx.draw_text(
        rt,
        &v.weather.condition,
        RectF::new(w_card.left + 60.0, w_card.top + 6.0, w_card.right - 8.0, w_card.top + 23.0),
        11.5,
        true,
        color_rgba(229, 229, 234, ca),
        ALIGN_LEFT,
        false,
    );
    ctx.draw_text(
        rt,
        &v.weather.city,
        RectF::new(w_card.left + 60.0, w_card.top + 23.0, w_card.right - 8.0, w_card.bottom - 4.0),
        10.5,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_LEFT,
        false,
    );

    // Right column: To-Do header + list
    let clr_done = RectF::new(right_col.right - 82.0, right_col.top, right_col.right, right_col.top + 20.0);
    hits.todo_clear_done = clr_done;
    ctx.draw_text(
        rt,
        &format!("Daftar Tugas ({})", v.todos.len()),
        RectF::new(right_col.left, right_col.top, clr_done.left - 4.0, right_col.top + 20.0),
        12.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_LEFT,
        true,
    );
    ctx.draw_text(
        rt,
        "Hapus selesai",
        clr_done,
        10.0,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_RIGHT,
        false,
    );

    let mut ty = right_col.top + 26.0;
    if v.todos.is_empty() {
        ctx.draw_text_wrapped(
            rt,
            "Belum ada tugas. Tambah di bawah atau lewat Ctrl+Alt+Space.",
            RectF::new(right_col.left, ty + 14.0, right_col.right, ty + 64.0),
            11.0,
            false,
            color_rgba(142, 142, 147, ca),
        );
    } else {
        for todo in v.todos.iter().take(4) {
            let tr = RectF::new(right_col.left, ty, right_col.right, ty + 30.0);
            hits.todo_rows.push((todo.id.clone(), tr));
            fill_rounded_rect(rt, tr, 9.0, color_rgba(28, 28, 30, ca));
            let chk = RectF::new(tr.left + 8.0, tr.mid_y() - 7.0, tr.left + 22.0, tr.mid_y() + 7.0);
            if todo.done {
                fill_rounded_rect(rt, chk, 7.0, color_rgba(48, 209, 88, ca));
                ctx.draw_text(rt, "✓", chk, 9.5, true, color_rgba(0, 0, 0, ca), ALIGN_CENTER, false);
            } else {
                stroke_rounded_rect(rt, chk, 7.0, 1.3, color_rgba(142, 142, 147, ca));
            }
            ctx.draw_text(
                rt,
                &todo.text,
                RectF::new(chk.right + 8.0, tr.top, tr.right - 8.0, tr.bottom),
                11.5,
                !todo.done,
                if todo.done {
                    color_rgba(142, 142, 147, ca)
                } else {
                    color_rgba(242, 242, 247, ca)
                },
                ALIGN_LEFT,
                false,
            );
            ty += 34.0;
        }
    }

    // Inline "+ Tambah tugas..." input box at bottom-right
    let inp_top = right_col.bottom - 28.0;
    let add_r = RectF::new(right_col.right - 28.0, inp_top, right_col.right, right_col.bottom);
    let inp_r = RectF::new(right_col.left, inp_top, add_r.left - 6.0, right_col.bottom);
    hits.todo_input_box = inp_r;
    hits.todo_add_btn = add_r;

    fill_rounded_rect(rt, inp_r, 9.0, color_rgba(28, 28, 30, ca));
    if v.todo_input.focused {
        stroke_rounded_rect(rt, inp_r, 9.0, 1.0, color_hex(accent_hex, 0.8 * ca));
    } else {
        stroke_rounded_rect(rt, inp_r, 9.0, 1.0, color_rgba(255, 255, 255, 0.08 * ca));
    }
    let inner_inp = RectF::new(inp_r.left + 8.0, inp_r.top, inp_r.right - 6.0, inp_r.bottom);
    if v.todo_input.text.is_empty() {
        ctx.draw_text(
            rt,
            "+ Tambah tugas...",
            inner_inp,
            11.0,
            false,
            color_rgba(142, 142, 147, ca),
            ALIGN_LEFT,
            false,
        );
    } else {
        ctx.draw_text(
            rt,
            &v.todo_input.text,
            inner_inp,
            11.0,
            false,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            false,
        );
    }
    if v.todo_input.caret_visible(v.now_ms) {
        let pre_w = ctx.measure_text_width(v.todo_input.text_before_cursor(), 11.0, false);
        let cx = (inner_inp.left + pre_w).min(inner_inp.right - 2.0);
        crate::d2d::draw_line(
            rt,
            cx,
            inp_r.top + 6.0,
            cx,
            inp_r.bottom - 6.0,
            1.2,
            color_hex(accent_hex, ca),
            None,
        );
    }
    fill_rounded_rect(rt, add_r, 9.0, color_hex(accent_hex, if v.todo_input.text.trim().is_empty() { 0.25 * ca } else { ca }));
    ctx.draw_text(rt, "+", add_r, 14.0, true, color_rgba(255, 255, 255, ca), ALIGN_CENTER, false);
}

// =========================================================================
// 6. Tray & Notification History Panel (468x232)
// =========================================================================

pub fn draw_tray_panel(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let accent_hex = &settings.palette().accent_hex;
    let top_y = rect.top + 10.0;

    let tab_n = RectF::new(rect.left + 16.0, top_y, rect.left + 144.0, top_y + 24.0);
    let tab_i = RectF::new(tab_n.right + 6.0, top_y, tab_n.right + 118.0, top_y + 24.0);
    hits.tray_tab_notifs = tab_n;
    hits.tray_tab_icons = tab_i;

    let tab_n_label = if v.unread_chat_count > 0 {
        format!("Inbox Chat ({})", v.unread_chat_count)
    } else {
        format!("Notifikasi ({})", v.notif_history.len())
    };
    fill_rounded_rect(
        rt,
        tab_n,
        12.0,
        if !v.tray_show_icons {
            if v.unread_chat_count > 0 {
                color_rgba(56, 189, 248, 0.22 * ca)
            } else {
                color_rgba(44, 44, 46, ca)
            }
        } else {
            color_rgba(28, 28, 30, ca)
        },
    );
    if v.unread_chat_count > 0 {
        stroke_rounded_rect(rt, tab_n, 12.0, 0.9, color_rgba(56, 189, 248, 0.55 * ca));
    }
    ctx.draw_text(
        rt,
        &tab_n_label,
        tab_n,
        11.0,
        !v.tray_show_icons || v.unread_chat_count > 0,
        if v.unread_chat_count > 0 {
            color_rgba(224, 242, 254, ca)
        } else {
            color_rgba(255, 255, 255, ca)
        },
        ALIGN_CENTER,
        true,
    );

    fill_rounded_rect(rt, tab_i, 12.0, if v.tray_show_icons { color_rgba(44, 44, 46, ca) } else { color_rgba(28, 28, 30, ca) });
    ctx.draw_text(rt, &format!("Ikon Tray ({})", v.tray_icons.len()), tab_i, 11.0, v.tray_show_icons, color_rgba(255, 255, 255, ca), ALIGN_CENTER, true);

    if !v.tray_show_icons && v.unread_chat_count > 0 {
        let read_r = RectF::new(rect.right - 108.0, top_y, rect.right - 16.0, top_y + 24.0);
        hits.tray_mark_all_read = read_r;
        fill_rounded_rect(rt, read_r, 12.0, color_rgba(48, 209, 88, 0.18 * ca));
        stroke_rounded_rect(rt, read_r, 12.0, 0.8, color_rgba(48, 209, 88, 0.45 * ca));
        ctx.draw_text(rt, "Tandai Dibaca", read_r, 10.5, true, color_rgba(134, 239, 172, ca), ALIGN_CENTER, false);
    } else {
        let ref_r = RectF::new(rect.right - 84.0, top_y, rect.right - 16.0, top_y + 24.0);
        hits.tray_refresh = ref_r;
        fill_rounded_rect(rt, ref_r, 12.0, color_hex(accent_hex, 0.22 * ca));
        ctx.draw_text(rt, "Segarkan", ref_r, 11.0, true, color_hex(accent_hex, ca), ALIGN_CENTER, false);
    }

    let mut y = top_y + 32.0;
    if !v.tray_show_icons {
        if v.unread_inbox.is_empty() && v.notif_history.is_empty() {
            ctx.draw_text(
                rt,
                "Belum ada notifikasi masuk",
                RectF::new(rect.left + 16.0, y + 36.0, rect.right - 16.0, y + 66.0),
                12.0,
                false,
                color_rgba(152, 152, 157, ca),
                ALIGN_CENTER,
                false,
            );
            return;
        }

        let mut shown = 0usize;
        // 1. Render persistent Unread Chat Inbox rows first with 1-click "Balas"
        for (u_idx, entry) in v.unread_inbox.iter().enumerate() {
            if shown >= 4 {
                break;
            }
            let n = &entry.item;
            let row = RectF::new(rect.left + 16.0, y, rect.right - 16.0, y + 34.0);
            let reply_r = RectF::new(row.right - 56.0, row.mid_y() - 10.5, row.right - 8.0, row.mid_y() + 10.5);
            hits.tray_unread_reply_btns.push((u_idx, reply_r));
            hits.tray_unread_rows.push((u_idx, RectF::new(row.left, row.top, reply_r.left - 4.0, row.bottom)));

            fill_rounded_rect(rt, row, 10.0, color_rgba(24, 34, 46, 0.94 * ca));
            stroke_rounded_rect(rt, row, 10.0, 0.9, color_hex(&n.accent_hex, 0.45 * ca));

            let dot = RectF::new(row.left + 10.0, row.mid_y() - 9.0, row.left + 28.0, row.mid_y() + 9.0);
            fill_rounded_rect(rt, dot, 6.0, color_hex(&n.accent_hex, 0.28 * ca));
            let init = n.app_name.chars().next().unwrap_or('C').to_string();
            ctx.draw_text(rt, &init, dot, 10.5, true, color_hex(&n.accent_hex, ca), ALIGN_CENTER, false);
            // Tiny live unread pip on top-right of app badge
            fill_circle(rt, dot.right - 1.0, dot.top + 1.0, 3.0, color_rgba(56, 189, 248, ca));

            let title_right = if entry.unread_count > 1 {
                let cnt_r = RectF::new(reply_r.left - 30.0, row.top + 3.0, reply_r.left - 6.0, row.top + 17.0);
                fill_rounded_rect(rt, cnt_r, 7.0, color_hex(&n.accent_hex, 0.26 * ca));
                ctx.draw_text(
                    rt,
                    &entry.unread_count.to_string(),
                    cnt_r,
                    9.5,
                    true,
                    color_hex(&n.accent_hex, ca),
                    ALIGN_CENTER,
                    true,
                );
                cnt_r.left - 6.0
            } else {
                reply_r.left - 8.0
            };

            ctx.draw_text(
                rt,
                &format!("{} · {}", n.sender, n.app_name),
                RectF::new(dot.right + 10.0, row.top + 2.0, title_right, row.top + 17.0),
                11.5,
                true,
                color_rgba(255, 255, 255, ca),
                ALIGN_LEFT,
                false,
            );
            let single_line = n.message.replace('\n', " · ");
            ctx.draw_text(
                rt,
                &single_line,
                RectF::new(dot.right + 10.0, row.top + 16.0, reply_r.left - 8.0, row.bottom - 2.0),
                10.5,
                false,
                color_rgba(209, 213, 219, 0.92 * ca),
                ALIGN_LEFT,
                false,
            );

            fill_rounded_rect(rt, reply_r, 8.0, color_hex(&n.accent_hex, 0.28 * ca));
            stroke_rounded_rect(rt, reply_r, 8.0, 0.8, color_hex(&n.accent_hex, 0.62 * ca));
            ctx.draw_text(rt, "Balas", reply_r, 10.0, true, color_rgba(255, 255, 255, ca), ALIGN_CENTER, false);

            y += 38.0;
            shown += 1;
        }

        // 2. Fill remaining visible rows with recent notification history (skipping already-shown unread chats)
        for (idx, n) in v.notif_history.iter().enumerate() {
            if shown >= 4 {
                break;
            }
            let already_unread = n.is_chat
                && v.unread_inbox
                    .iter()
                    .any(|u| island_core::state_machine::same_conversation(&u.item, n));
            if already_unread {
                continue;
            }
            let row = RectF::new(rect.left + 16.0, y, rect.right - 16.0, y + 34.0);
            let text_right = if n.is_chat {
                let reply_r = RectF::new(row.right - 52.0, row.mid_y() - 10.0, row.right - 8.0, row.mid_y() + 10.0);
                hits.tray_notif_reply_btns.push((idx, reply_r));
                hits.tray_notif_rects.push((idx, RectF::new(row.left, row.top, reply_r.left - 4.0, row.bottom)));
                fill_rounded_rect(rt, row, 10.0, color_rgba(28, 28, 30, ca));
                fill_rounded_rect(rt, reply_r, 8.0, color_rgba(44, 44, 46, ca));
                ctx.draw_text(rt, "Balas", reply_r, 9.8, true, color_rgba(229, 229, 234, ca), ALIGN_CENTER, false);
                reply_r.left - 8.0
            } else {
                hits.tray_notif_rects.push((idx, row));
                fill_rounded_rect(rt, row, 10.0, color_rgba(28, 28, 30, ca));
                row.right - 12.0
            };

            let dot = RectF::new(row.left + 10.0, row.mid_y() - 9.0, row.left + 28.0, row.mid_y() + 9.0);
            fill_rounded_rect(rt, dot, 6.0, color_hex(&n.accent_hex, 0.24 * ca));
            let init = n.app_name.chars().next().unwrap_or('N').to_string();
            ctx.draw_text(rt, &init, dot, 10.5, true, color_hex(&n.accent_hex, ca), ALIGN_CENTER, false);

            ctx.draw_text(
                rt,
                &format!("{} · {}", n.sender, n.app_name),
                RectF::new(dot.right + 10.0, row.top + 2.0, text_right, row.top + 17.0),
                11.5,
                true,
                color_rgba(255, 255, 255, ca),
                ALIGN_LEFT,
                false,
            );
            let single_line = n.message.replace('\n', " · ");
            ctx.draw_text(
                rt,
                &single_line,
                RectF::new(dot.right + 10.0, row.top + 16.0, text_right, row.bottom - 2.0),
                10.5,
                false,
                color_rgba(152, 152, 157, ca),
                ALIGN_LEFT,
                false,
            );
            y += 38.0;
            shown += 1;
        }
    } else {
        // 6-column macOS-style tray icon tile grid (up to 12 tiles)
        let cols = 6;
        let gap = 8.0;
        let tile_w = (rect.width() - 32.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let tile_h = 58.0;
        for (idx, icon) in v.tray_icons.iter().take(12).enumerate() {
            let r = idx / cols;
            let c = idx % cols;
            let tr = RectF::new(
                rect.left + 16.0 + c as f32 * (tile_w + gap),
                y + r as f32 * (tile_h + 8.0),
                rect.left + 16.0 + c as f32 * (tile_w + gap) + tile_w,
                y + r as f32 * (tile_h + 8.0) + tile_h,
            );
            hits.tray_tile_rects.push((idx, tr));
            fill_rounded_rect(rt, tr, 12.0, color_rgba(28, 28, 30, ca));

            let ir = RectF::new(tr.mid_x() - 13.0, tr.top + 8.0, tr.mid_x() + 13.0, tr.top + 34.0);
            let mut drew = false;
            if let Some(png) = &icon.icon_png {
                if let Some(bmp) = ctx.decode_bitmap(rt, png) {
                    ctx.draw_rounded_bitmap(rt, &bmp, ir, 6.0, ca);
                    drew = true;
                }
            }
            if !drew {
                fill_rounded_rect(rt, ir, 7.0, color_rgba(44, 44, 46, ca));
                let init = icon.name.chars().next().unwrap_or('A').to_string();
                ctx.draw_text(rt, &init, ir, 12.0, true, color_rgba(255, 255, 255, ca), ALIGN_CENTER, false);
            }
            ctx.draw_text(
                rt,
                &icon.name,
                RectF::new(tr.left + 4.0, tr.top + 38.0, tr.right - 4.0, tr.bottom - 4.0),
                9.5,
                false,
                color_rgba(209, 209, 214, ca),
                ALIGN_CENTER,
                false,
            );
        }

        ctx.draw_text(
            rt,
            &v.tray_status,
            RectF::new(rect.left + 16.0, rect.bottom - 20.0, rect.right - 16.0, rect.bottom - 4.0),
            10.0,
            false,
            color_rgba(142, 142, 147, ca),
            ALIGN_LEFT,
            false,
        );
    }
}
