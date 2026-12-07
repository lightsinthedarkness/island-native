use crate::bg_anim_draw::{
    draw_lofi_blinds_and_clock_anim, draw_lofi_cat_center_anim, draw_lofi_cat_right_anim,
    draw_lofi_keyboard_glow_anim, draw_lofi_lamp_glow_anim,
};
use crate::d2d::{
    color_hex, color_rgba, draw_line, fill_circle, fill_rounded_rect, stroke_rounded_rect,
    D2dContext, ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT,
};
use crate::vector_icons::{draw_vector_icon, VectorIcon};
use crate::widget_draw::draw_wall_calendar_frame;
use island_core::geometry::RectF;
use island_core::scene::LOFI4_SCENE;
use island_core::{MediaSnapshot, WeatherSnapshot};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1RenderTarget, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LockScreenMode {
    #[default]
    StudioLock,
    BootIntroCold,
    BootIntroUnlock,
}

impl LockScreenMode {
    pub fn is_boot_intro(self) -> bool {
        matches!(self, Self::BootIntroCold | Self::BootIntroUnlock)
    }
}

#[derive(Debug, Clone, Default)]
pub struct LockScreenHitMap {
    pub win_lock_btn: RectF,
    pub media_play_btn: RectF,
}

pub struct LockScreenView<'a> {
    pub mode: LockScreenMode,
    pub clock_text: String,
    pub date_text: String,
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday_idx: i32,
    pub user_name: String,
    pub weather: WeatherSnapshot,
    pub media: MediaSnapshot,
    pub cpu_percent: f32,
    pub ram_percent: f32,
    pub wifi_online: bool,
    pub battery_percent: i32,
    pub is_charging: bool,
    pub has_battery: bool,
    pub unread_chat_count: u32,
    pub phase_sec: f32,
    /// Exponential ease-out reveal `0.0..=1.0` driving curtain lift and editorial typography entrance.
    pub reveal: f32,
    pub audio_energy: f32,
    pub fft_bands: [f32; 12],
    pub accent_hex: String,
    pub bg_bitmap: Option<&'a ID2D1Bitmap>,
    pub bg_bytes: Option<&'a [u8]>,
}

fn ease_out_cubic(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    1.0 - (1.0 - c).powi(3)
}

fn draw_crt_reticles_and_scanlines(
    rt: &ID2D1RenderTarget,
    crt: RectF,
    phase_sec: f32,
    rev: f32,
    accent: &str,
) {
    // Subtle retro CRT phosphor horizontal scanlines inside glass (single reused brush per frame!)
    let scan_col = color_rgba(143, 214, 164, 0.042 * rev);
    unsafe {
        if let Ok(scan_brush) = rt.CreateSolidColorBrush(&scan_col, None) {
            let mut y = crt.top + 4.0;
            while y < crt.bottom - 3.0 {
                rt.DrawLine(
                    D2D_POINT_2F { x: crt.left + 6.0, y },
                    D2D_POINT_2F { x: crt.right - 6.0, y },
                    &scan_brush,
                    0.75,
                    None,
                );
                y += 4.0;
            }
        }
    }

    // Gentle traveling horizontal phosphor sweep glint every 4.2s
    let sweep_frac = (phase_sec % 4.2) / 4.2;
    let sweep_y = crt.top + 8.0 + sweep_frac * (crt.height() - 16.0);
    fill_rounded_rect(
        rt,
        RectF::new(crt.left + 6.0, sweep_y - 4.0, crt.right - 6.0, sweep_y + 4.0),
        2.0,
        color_rgba(143, 214, 164, 0.055 * rev),
    );

    // Crisp futuristic-retro corner reticle brackets (10px L-corners, single reused brush)
    let br = color_hex(accent, 0.42 * rev);
    let pad = 7.0;
    let len = (crt.height() * 0.045).clamp(7.0, 11.0);
    let l = crt.left + pad;
    let r = crt.right - pad;
    let t = crt.top + pad;
    let b = crt.bottom - pad;
    unsafe {
        if let Ok(br_brush) = rt.CreateSolidColorBrush(&br, None) {
            let segs = [
                (l, t, l + len, t),
                (l, t, l, t + len),
                (r - len, t, r, t),
                (r, t, r, t + len),
                (l, b, l + len, b),
                (l, b - len, l, b),
                (r - len, b, r, b),
                (r, b - len, r, b),
            ];
            for (x1, y1, x2, y2) in segs {
                rt.DrawLine(
                    D2D_POINT_2F { x: x1, y: y1 },
                    D2D_POINT_2F { x: x2, y: y2 },
                    &br_brush,
                    1.2,
                    None,
                );
            }
        }
    }
}

fn draw_crt_phosphor_oscilloscope(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    crt: RectF,
    y_mid: f32,
    amp_px: f32,
    phase_sec: f32,
    audio_energy: f32,
    fft_bands: &[f32; 12],
    rev: f32,
) {
    let x0 = crt.left + 22.0;
    let xw = (crt.width() - 44.0).max(40.0);
    let energy = audio_energy.clamp(0.0, 1.0);
    let glow_col = color_rgba(143, 214, 164, (0.22 + 0.14 * energy) * rev);
    let core_col = color_rgba(182, 248, 204, (0.78 + 0.18 * energy) * rev);
    unsafe {
        let Ok(glow_br) = rt.CreateSolidColorBrush(&glow_col, None) else {
            return;
        };
        let Ok(core_br) = rt.CreateSolidColorBrush(&core_col, None) else {
            return;
        };
        const SEGS: usize = 36;
        let mut prev = D2D_POINT_2F { x: x0, y: y_mid };
        for i in 0..=SEGS {
            let t = i as f32 / SEGS as f32;
            let x = x0 + t * xw;
            let env = (t * std::f32::consts::PI).sin();
            let band = fft_bands[((t * 11.0).round() as usize).min(11)].clamp(0.0, 1.0);
            let w1 = (t * std::f32::consts::TAU * 2.2 - phase_sec * 2.6).sin();
            let w2 = (t * std::f32::consts::TAU * 4.5 + phase_sec * 1.9).sin()
                * (0.30 + 0.55 * energy + 0.45 * band);
            let y = y_mid + (w1 + w2) * amp_px * (0.28 + 0.72 * env);
            let cur = D2D_POINT_2F { x, y };
            if i > 0 {
                rt.DrawLine(prev, cur, &glow_br, 4.2, Some(&ctx.round_stroke));
                rt.DrawLine(prev, cur, &core_br, 1.5, Some(&ctx.round_stroke));
            }
            prev = cur;
        }
    }
}

fn draw_crt_power_on_beam(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    crt: RectF,
    phase_sec: f32,
    rev: f32,
) {
    if phase_sec >= 0.48 {
        return;
    }
    let cx = crt.mid_x();
    let cy = crt.mid_y();
    let h_grow = ease_out_cubic((phase_sec / 0.18).clamp(0.0, 1.0));
    let v_grow = ease_out_cubic(((phase_sec - 0.14) / 0.28).clamp(0.0, 1.0));
    let fade = (1.0 - ((phase_sec - 0.22) / 0.26).clamp(0.0, 1.0)) * rev;

    let half_w = (crt.width() * 0.48) * (0.08 + 0.92 * h_grow);
    let half_h = (crt.height() * 0.46) * (0.015 + 0.985 * v_grow);

    ctx.fill_radial_ellipse(
        rt,
        cx,
        cy,
        half_w * 1.05,
        half_h.max(10.0) * 1.2,
        color_rgba(220, 255, 232, 0.55 * fade),
        color_rgba(143, 214, 164, 0.24 * fade),
        color_rgba(143, 214, 164, 0.0),
    );
    fill_rounded_rect(
        rt,
        RectF::new(cx - half_w, cy - half_h.max(1.5), cx + half_w, cy + half_h.max(1.5)),
        2.0,
        color_rgba(242, 255, 246, 0.72 * fade * (1.0 - v_grow * 0.65)),
    );
}

fn with_offset(
    rt: &ID2D1RenderTarget,
    x: f32,
    y: f32,
    f: impl FnOnce(&ID2D1RenderTarget),
) {
    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
        let mut m = prev;
        m.M31 = prev.M31 + x * prev.M11 + y * prev.M21;
        m.M32 = prev.M32 + x * prev.M12 + y * prev.M22;
        rt.SetTransform(&m);
    }
    f(rt);
    unsafe {
        rt.SetTransform(&prev);
    }
}

/// Render the live animated Sunlit Vintage Studio Lock Screen & Retro-Futuristic CRT Boot/Login Intro
/// (`Direct2D` 30fps): real studio wallpaper + 5 living desk animations + CRT telemetry/intro + unlock bar.
pub fn draw_lock_screen_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    sw: f32,
    sh: f32,
    v: &LockScreenView<'_>,
) -> LockScreenHitMap {
    let mut hits = LockScreenHitMap::default();
    let rev = v.reveal.clamp(0.0, 1.0);
    let accent = if v.accent_hex.is_empty() {
        "#E6A95C"
    } else {
        &v.accent_hex
    };

    // 1. Full-bleed studio backdrop (prefer caller-cached ID2D1Bitmap -> 0 per-frame hash/decode)
    let full = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: sw,
        bottom: sh,
    };
    if let Some(bmp) = v.bg_bitmap {
        unsafe {
            rt.DrawBitmap(bmp, Some(&full), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    } else if let Some(bytes) = v.bg_bytes {
        if let Some(bmp) = ctx.decode_bitmap(rt, bytes) {
            unsafe {
                rt.DrawBitmap(&bmp, Some(&full), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
        } else {
            fill_rounded_rect(rt, RectF::new(0.0, 0.0, sw, sh), 0.0, color_rgba(24, 19, 15, 1.0));
        }
    } else {
        fill_rounded_rect(rt, RectF::new(0.0, 0.0, sw, sh), 0.0, color_rgba(24, 19, 15, 1.0));
    }

    // 2. All 5 living ambient micro-animations aligned from single source of truth `LOFI4_SCENE`
    let (bx, by, bw, bh) = LOFI4_SCENE.anim_blinds_clock.tuple();
    with_offset(rt, sw * bx, sh * by, |rt| {
        draw_lofi_blinds_and_clock_anim(rt, ctx, sw * bw, sh * bh, v.phase_sec);
    });
    let (cx, cy, cw, ch) = LOFI4_SCENE.anim_cat_center.tuple();
    with_offset(rt, sw * cx, sh * cy, |rt| {
        draw_lofi_cat_center_anim(rt, ctx, sw * cw, sh * ch, v.phase_sec);
    });
    let (rx, ry, rw, rh) = LOFI4_SCENE.anim_cat_right.tuple();
    with_offset(rt, sw * rx, sh * ry, |rt| {
        draw_lofi_cat_right_anim(rt, ctx, sw * rw, sh * rh, v.phase_sec);
    });
    let (lx, ly, lw, lh) = LOFI4_SCENE.anim_lamp_soot.tuple();
    with_offset(rt, sw * lx, sh * ly, |rt| {
        draw_lofi_lamp_glow_anim(rt, ctx, sw * lw, sh * lh, v.phase_sec);
    });
    let (kx, ky, kw, kh) = LOFI4_SCENE.anim_keyboard.tuple();
    with_offset(rt, sw * kx, sh * ky, |rt| {
        draw_lofi_keyboard_glow_anim(
            rt,
            ctx,
            sw * kw,
            sh * kh,
            v.phase_sec,
            v.audio_energy,
            &v.fft_bands,
        );
    });

    // 2b. Live Hand-Inked Wall Tear-Off Calendar directly on the hanging calendar pad
    let cal = LOFI4_SCENE.wall_calendar;
    with_offset(rt, sw * cal.x, sh * cal.y, |rt| {
        draw_wall_calendar_frame(
            rt,
            ctx,
            sw * cal.w,
            sh * cal.h,
            v.year,
            v.month,
            v.day,
            v.weekday_idx,
            1.0,
        );
    });

    // 2c. Crisp dark-ink live clock directly on the bright warm-cream laptop screen
    let lap_a = LOFI4_SCENE.laptop_screen;
    let lap = RectF::new(
        sw * (lap_a.x + 0.002),
        sh * (lap_a.y + 0.012),
        sw * (lap_a.right() - 0.002),
        sh * (lap_a.bottom() - 0.008),
    );
    ctx.draw_text(
        rt,
        &v.clock_text,
        lap,
        (lap.height() * 0.44).clamp(24.0, 52.0),
        true,
        color_rgba(20, 29, 21, 0.92 * rev),
        ALIGN_CENTER,
        true,
    );

    // 3. Soft ambient forest-ink veil (slightly deeper during Boot Intro so monitor telemetry leads)
    let veil_a = if v.mode.is_boot_intro() {
        0.26 * rev
    } else {
        0.16 * rev
    };
    fill_rounded_rect(
        rt,
        RectF::new(0.0, 0.0, sw, sh),
        0.0,
        color_rgba(12, 16, 12, veil_a),
    );

    // 4. Center Monitor Glass region flush inside green bezel (`LOFI4_SCENE.center_monitor`)
    let mon = LOFI4_SCENE.center_monitor;
    let crt = RectF::new(sw * mon.x, sh * mon.y, sw * mon.right(), sh * mon.bottom());
    fill_rounded_rect(rt, crt, 0.0, color_rgba(12, 18, 14, 0.92 * rev));
    let crt_cx = crt.mid_x();
    let crt_w = crt.width().max(160.0);
    let s = (crt.height() / 260.0).clamp(0.66, 1.12);

    // Subtle phosphor ambient bloom inside CRT tube
    ctx.fill_radial_ellipse(
        rt,
        crt_cx,
        crt.mid_y(),
        crt_w * 0.55,
        crt.height() * 0.52,
        color_rgba(143, 214, 164, 0.08 * rev),
        color_rgba(18, 28, 22, 0.22 * rev),
        color_rgba(12, 16, 14, 0.0),
    );
    draw_crt_reticles_and_scanlines(rt, crt, v.phase_sec, rev, accent);

    if v.mode.is_boot_intro() {
        draw_boot_login_intro_crt(rt, ctx, sw, sh, crt, s, v, rev, accent);
        draw_crt_power_on_beam(rt, ctx, crt, v.phase_sec, rev);
        return hits;
    }

    // 5. Studio Lock Screen — Top-of-CRT Live Telemetry Strip (non-overlapping left/right rects)
    let tel_h = (16.0 * s).max(13.0);
    let tel_r = RectF::new(
        crt.left + 14.0 * s,
        crt.top + 10.0 * s,
        crt.right - 14.0 * s,
        crt.top + 10.0 * s + tel_h,
    );
    let dot_col = if v.wifi_online {
        color_rgba(143, 214, 164, 0.92 * rev)
    } else {
        color_rgba(224, 108, 86, 0.92 * rev)
    };
    fill_circle(rt, tel_r.left + 4.0, tel_r.mid_y(), 2.4, dot_col);
    let left_tel = format!("CPU {:.0}% · RAM {:.0}%", v.cpu_percent, v.ram_percent);
    let left_end = if v.unread_chat_count > 0 {
        let chat_w = (62.0 * s).max(52.0);
        let chat_r = RectF::new(tel_r.right - chat_w, tel_r.top, tel_r.right, tel_r.bottom);
        fill_rounded_rect(rt, chat_r, tel_h * 0.5, color_rgba(56, 189, 248, 0.22 * rev));
        stroke_rounded_rect(rt, chat_r, tel_h * 0.5, 0.8, color_rgba(56, 189, 248, 0.55 * rev));
        let lbl = format!("{} CHAT", v.unread_chat_count.min(99));
        ctx.draw_text(rt, &lbl, chat_r, (9.2 * s).max(8.2), true, color_rgba(224, 242, 254, rev), ALIGN_CENTER, true);
        chat_r.left - 6.0
    } else {
        let net = if v.wifi_online { "ONLINE" } else { "OFFLINE" };
        let right_tel = if v.has_battery {
            if v.is_charging {
                format!("{} · ⚡{}%", net, v.battery_percent)
            } else {
                format!("{} · {}%", net, v.battery_percent)
            }
        } else {
            net.to_string()
        };
        let split_x = tel_r.left + tel_r.width() * 0.56;
        ctx.draw_text(
            rt,
            &right_tel,
            RectF::new(split_x + 4.0, tel_r.top, tel_r.right, tel_r.bottom),
            (9.4 * s).max(8.2),
            true,
            color_rgba(214, 198, 172, 0.82 * rev),
            ALIGN_RIGHT,
            true,
        );
        split_x
    };
    ctx.draw_text(
        rt,
        &left_tel,
        RectF::new(tel_r.left + 10.0, tel_r.top, left_end.max(tel_r.left + 40.0), tel_r.bottom),
        (9.6 * s).max(8.2),
        true,
        color_rgba(204, 216, 200, 0.86 * rev),
        ALIGN_LEFT,
        true,
    );

    // Editorial Clock & Date/Weather inside center CRT (DPI-proportional so 150-175% never clips!)
    let lift_y = (1.0 - rev) * 12.0 * s;
    let clk_font = (66.0 * s).clamp(44.0, 74.0);
    let clk_h = (clk_font * 1.18).round();
    let clock_top = if v.media.is_active {
        tel_r.bottom + crt.height() * 0.04 + lift_y
    } else {
        crt.top + crt.height() * 0.26 + lift_y
    };
    let clock_r = RectF::new(crt.left + 8.0, clock_top, crt.right - 8.0, clock_top + clk_h);
    ctx.draw_text(
        rt,
        &v.clock_text,
        RectF::new(clock_r.left, clock_r.top + 2.5, clock_r.right, clock_r.bottom + 2.5),
        clk_font,
        true,
        color_rgba(8, 12, 9, 0.55 * rev),
        ALIGN_CENTER,
        true,
    );
    ctx.draw_text(
        rt,
        &v.clock_text,
        clock_r,
        clk_font,
        true,
        color_rgba(250, 243, 228, 0.98 * rev),
        ALIGN_CENTER,
        true,
    );

    let meta_txt = if v.weather.available {
        format!("{} · {:.0}°C {}", v.date_text, v.weather.temp_c, v.weather.condition)
    } else {
        v.date_text.clone()
    };
    let meta_r = RectF::new(
        crt.left + 10.0,
        clock_r.bottom + 1.0,
        crt.right - 10.0,
        clock_r.bottom + (21.0 * s).max(16.0),
    );
    ctx.draw_text(
        rt,
        &meta_txt,
        meta_r,
        (12.0 * s).clamp(9.5, 13.0),
        true,
        color_rgba(218, 206, 182, 0.90 * rev),
        ALIGN_CENTER,
        false,
    );

    // Subtle reactive phosphor oscilloscope waveform along lower CRT glass (signature retro-futuristic pulse)
    if !v.media.is_active {
        let wave_y = (meta_r.bottom + (crt.bottom - meta_r.bottom) * 0.56).min(crt.bottom - 20.0 * s);
        if crt.bottom - meta_r.bottom >= 26.0 {
            draw_crt_phosphor_oscilloscope(
                rt,
                ctx,
                crt,
                wave_y,
                (9.0 * s).clamp(5.0, 11.0),
                v.phase_sec,
                v.audio_energy,
                &v.fft_bands,
                rev,
            );
        }
    }

    // Optional Now Playing Phosphor-Slate Strip + live mini FFT visualizer tucked inside lower CRT glass
    if v.media.is_active {
        let pill_w = (crt.width() - 24.0 * s).clamp(140.0, 310.0);
        let pill_h = (48.0 * s).clamp(38.0, 52.0);
        let px = crt_cx - pill_w * 0.5;
        let py = (crt.bottom - pill_h - 12.0 * s).max(meta_r.bottom + 4.0) + (1.0 - rev) * 8.0;
        let pill = RectF::new(px, py, px + pill_w, py + pill_h);
        fill_rounded_rect(rt, pill, 10.0, color_rgba(16, 22, 18, 0.68 * rev));
        stroke_rounded_rect(
            rt,
            pill.inflate(-0.5, -0.5),
            10.0,
            0.9,
            color_rgba(242, 224, 190, 0.16 * rev),
        );

        let art_r = RectF::new(pill.left + 6.0, pill.top + 6.0, pill.left + 42.0, pill.bottom - 8.0);
        let mut drew_art = false;
        if let Some(bytes) = &v.media.thumbnail_bytes {
            if let Some(bmp) = ctx.decode_bitmap(rt, bytes) {
                ctx.draw_rounded_bitmap(rt, &bmp, art_r, 6.0, rev);
                stroke_rounded_rect(
                    rt,
                    art_r.inflate(-0.5, -0.5),
                    6.0,
                    1.0,
                    color_rgba(255, 255, 255, 0.12 * rev),
                );
                drew_art = true;
            }
        }
        if !drew_art {
            fill_rounded_rect(rt, art_r, 6.0, color_hex(accent, 0.20 * rev));
            draw_vector_icon(
                rt,
                ctx,
                VectorIcon::Music,
                art_r.inflate(-7.5, -7.5),
                color_hex(accent, 0.96 * rev),
                1.15,
            );
        }

        let play_r = RectF::new(pill.right - 38.0, pill.top + 9.0, pill.right - 8.0, pill.bottom - 11.0);
        hits.media_play_btn = play_r;
        fill_rounded_rect(rt, play_r, 15.0, color_hex(accent, 0.22 * rev));
        stroke_rounded_rect(
            rt,
            play_r.inflate(-0.5, -0.5),
            15.0,
            0.85,
            color_hex(accent, 0.36 * rev),
        );
        if v.media.is_playing {
            draw_vector_icon(
                rt,
                ctx,
                VectorIcon::Pause,
                play_r.inflate(-8.0, -8.0),
                color_hex(accent, rev),
                1.25,
            );
        } else {
            let mut pr = play_r.inflate(-8.0, -8.0);
            pr.left += 1.2;
            pr.right += 1.2;
            draw_vector_icon(rt, ctx, VectorIcon::Play, pr, color_hex(accent, rev), 1.25);
        }

        ctx.draw_text(
            rt,
            &v.media.title,
            RectF::new(art_r.right + 9.0, pill.top + 5.0, play_r.left - 8.0, pill.top + 23.0),
            11.5,
            true,
            color_rgba(250, 242, 226, 0.96 * rev),
            ALIGN_LEFT,
            false,
        );
        let sub = if v.media.artist.is_empty() {
            &v.media.source_app
        } else {
            &v.media.artist
        };
        ctx.draw_text(
            rt,
            sub,
            RectF::new(art_r.right + 9.0, pill.top + 22.0, play_r.left - 8.0, pill.bottom - 8.0),
            10.0,
            false,
            color_rgba(206, 188, 160, 0.86 * rev),
            ALIGN_LEFT,
            false,
        );

        // Reactive phosphor micro-equalizer along bottom edge of Now Playing strip
        if v.media.is_playing {
            let eq_l = pill.left + 14.0;
            let eq_w = pill.width() - 28.0;
            let bars = 12usize;
            let gap = 3.0;
            let bw = ((eq_w - gap * (bars - 1) as f32) / bars as f32).max(4.0);
            for i in 0..bars {
                let amp = v.fft_bands[i]
                    .max(0.18 + 0.14 * (v.phase_sec * 4.5 + i as f32 * 0.7).sin().abs())
                    .clamp(0.12, 1.0);
                let bh = 1.5 + amp * 2.5;
                let bx = eq_l + i as f32 * (bw + gap);
                fill_rounded_rect(
                    rt,
                    RectF::new(bx, pill.bottom - 2.0 - bh, bx + bw, pill.bottom - 2.0),
                    1.0,
                    color_rgba(143, 214, 164, (0.35 + 0.50 * amp) * rev),
                );
            }
        }
    }

    // 6. Quiet Bottom Interaction Pill along lower wood desk apron (click/space to enter + Windows Lock)
    let bar_w = 440.0_f32;
    let bar_h = 38.0_f32;
    let bar_x = (sw - bar_w) * 0.5;
    let bar_y = sh - 54.0 + (1.0 - rev) * 12.0;
    let bar = RectF::new(bar_x, bar_y, bar_x + bar_w, bar_y + bar_h);
    fill_rounded_rect(rt, bar, 20.0, color_rgba(22, 17, 13, 0.74 * rev));
    stroke_rounded_rect(
        rt,
        bar.inflate(-0.5, -0.5),
        20.0,
        0.9,
        color_rgba(242, 224, 190, 0.16 * rev),
    );

    let win_btn = RectF::new(bar.right - 148.0, bar.top + 5.0, bar.right - 6.0, bar.bottom - 5.0);
    hits.win_lock_btn = win_btn;
    fill_rounded_rect(rt, win_btn, 15.0, color_hex(accent, 0.22 * rev));
    stroke_rounded_rect(
        rt,
        win_btn.inflate(-0.5, -0.5),
        15.0,
        0.85,
        color_hex(accent, 0.36 * rev),
    );
    ctx.draw_text(
        rt,
        "Kunci Windows (L)",
        win_btn,
        10.5,
        true,
        color_rgba(250, 240, 220, 0.95 * rev),
        ALIGN_CENTER,
        false,
    );

    // Subtle breathing cue opacity on wake instruction
    let cue_a = (0.76 + 0.16 * (v.phase_sec * 1.4).sin()) * rev;
    ctx.draw_text(
        rt,
        "Klik atau tekan Space untuk masuk",
        RectF::new(bar.left + 16.0, bar.top, win_btn.left - 10.0, bar.bottom),
        11.2,
        false,
        color_rgba(232, 214, 184, cue_a),
        ALIGN_LEFT,
        false,
    );

    draw_crt_power_on_beam(rt, ctx, crt, v.phase_sec, rev);
    hits
}

/// Retro-Futuristic CRT Boot/Login Intro rendered inside the monitor glass (total ~2.35s, auto-dismisses).
#[allow(clippy::too_many_arguments)]
fn draw_boot_login_intro_crt(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    sw: f32,
    sh: f32,
    crt: RectF,
    s: f32,
    v: &LockScreenView<'_>,
    rev: f32,
    accent: &str,
) {
    let t = v.phase_sec;
    // Phase 1 (0.18..1.25s): terminal boot telemetry lines
    // Phase 2 (1.15..2.35s): crossfade into clean editorial Welcome + Clock lock-in
    let welcome_t = ease_out_cubic(((t - 1.15) / 0.36).clamp(0.0, 1.0));
    let term_a = ((1.0 - welcome_t) * ease_out_cubic(((t - 0.14) / 0.22).clamp(0.0, 1.0))) * rev;

    if term_a > 0.02 {
        let pad_x = 16.0 * s;
        let hdr_r = RectF::new(
            crt.left + pad_x,
            crt.top + 14.0 * s,
            crt.right - pad_x,
            crt.top + 30.0 * s,
        );
        let pulse = 0.65 + 0.35 * (t * 8.0).sin().abs();
        fill_circle(rt, hdr_r.left + 4.0, hdr_r.mid_y(), 2.5, color_rgba(143, 214, 164, pulse * term_a));
        ctx.draw_text(
            rt,
            "ISLAND//OS v3.0 · RUST ENGINE",
            RectF::new(hdr_r.left + 11.0, hdr_r.top, hdr_r.right - 44.0 * s, hdr_r.bottom),
            (10.0 * s).max(8.4),
            true,
            color_rgba(143, 214, 164, 0.96 * term_a),
            ALIGN_LEFT,
            true,
        );
        ctx.draw_text(
            rt,
            &v.clock_text,
            RectF::new(hdr_r.right - 46.0 * s, hdr_r.top, hdr_r.right, hdr_r.bottom),
            (10.0 * s).max(8.4),
            true,
            color_rgba(245, 236, 216, 0.88 * term_a),
            ALIGN_RIGHT,
            true,
        );
        draw_line(
            rt,
            crt.left + pad_x,
            hdr_r.bottom + 3.0 * s,
            crt.right - pad_x,
            hdr_r.bottom + 3.0 * s,
            0.8,
            color_rgba(143, 214, 164, 0.28 * term_a),
            None,
        );

        let env_line = if v.weather.available {
            format!(
                "{} · {:.0}°C {}",
                if v.wifi_online { "ONLINE" } else { "OFFLINE" },
                v.weather.temp_c,
                v.weather.condition
            )
        } else if v.wifi_online {
            "LINK ONLINE · SYNC OK".to_string()
        } else {
            "LOCAL MODE · READY".to_string()
        };
        let chat_line = if v.unread_chat_count > 0 {
            format!("{} CHAT BELUM DIBACA", v.unread_chat_count)
        } else {
            "NOTCH · DOCK · CHAT QUEUE".to_string()
        };
        let lines = [
            ("BOOT", "DIRECT2D ENGINE · 0KB IDLE", 0.20_f32),
            (
                "STAT",
                &format!("CPU {:.0}% · RAM {:.0}%", v.cpu_percent, v.ram_percent),
                0.35_f32,
            ),
            ("ENV ", &env_line, 0.50_f32),
            ("DESK", &chat_line, 0.65_f32),
        ];

        let row_h = (18.0 * s).max(14.0);
        let row_step = (24.0 * s).max(18.0);
        let tag_w = (40.0 * s).max(32.0);
        let mut ly = hdr_r.bottom + 10.0 * s;
        for (tag, body, start_s) in lines {
            let lt = ease_out_cubic(((t - start_s) / 0.20).clamp(0.0, 1.0));
            if lt <= 0.01 {
                ly += row_step;
                continue;
            }
            let dy = (1.0 - lt) * 5.0 * s;
            let la = lt * term_a;
            let tag_r = RectF::new(crt.left + pad_x, ly + dy, crt.left + pad_x + tag_w, ly + dy + row_h);
            fill_rounded_rect(rt, tag_r, 4.0, color_rgba(143, 214, 164, 0.16 * la));
            ctx.draw_text(rt, tag, tag_r, (9.0 * s).max(7.8), true, color_rgba(143, 214, 164, la), ALIGN_CENTER, true);
            ctx.draw_text(
                rt,
                body,
                RectF::new(tag_r.right + 7.0 * s, ly + dy, crt.right - pad_x, ly + dy + row_h),
                (10.0 * s).max(8.4),
                false,
                color_rgba(244, 236, 220, 0.94 * la),
                ALIGN_LEFT,
                true,
            );
            ly += row_step;
        }

        // Sweeping boot progress bar inside lower CRT
        let prog = ease_out_cubic(((t - 0.18) / 0.96).clamp(0.0, 1.0));
        let bar_t = crt.bottom - 22.0 * s;
        let bar_r = RectF::new(crt.left + pad_x, bar_t, crt.right - pad_x, bar_t + 4.5);
        fill_rounded_rect(rt, bar_r, 2.25, color_rgba(255, 255, 255, 0.12 * term_a));
        let fill_w = (bar_r.width() * prog).max(4.0);
        fill_rounded_rect(
            rt,
            RectF::new(bar_r.left, bar_r.top, bar_r.left + fill_w, bar_r.bottom),
            2.25,
            color_hex(accent, 0.92 * term_a),
        );
        fill_circle(
            rt,
            bar_r.left + fill_w,
            bar_r.mid_y(),
            3.0,
            color_rgba(245, 255, 240, 0.95 * term_a),
        );
    }

    // Phase 2: Clean Welcome Lock-In inside CRT glass (scaled proportionally for all DPIs)
    if welcome_t > 0.01 {
        let wa = welcome_t * rev;
        let lift = (1.0 - welcome_t) * 9.0 * s;
        let badge_w = (150.0 * s).min(crt.width() - 28.0);
        let badge_h = (19.0 * s).max(15.0);
        let badge_top = crt.top + crt.height() * 0.14 + lift;
        let badge_r = RectF::new(
            crt.mid_x() - badge_w * 0.5,
            badge_top,
            crt.mid_x() + badge_w * 0.5,
            badge_top + badge_h,
        );
        fill_rounded_rect(rt, badge_r, badge_h * 0.5, color_rgba(143, 214, 164, 0.18 * wa));
        stroke_rounded_rect(rt, badge_r, badge_h * 0.5, 0.8, color_rgba(143, 214, 164, 0.45 * wa));
        let badge_lbl = match v.mode {
            LockScreenMode::BootIntroCold => "SISTEM SIAP · RUST v3",
            _ => "SESI AKTIF · STUDIO",
        };
        ctx.draw_text(rt, badge_lbl, badge_r, (9.0 * s).max(8.0), true, color_rgba(176, 234, 194, wa), ALIGN_CENTER, true);

        let clk_font = (60.0 * s).clamp(40.0, 68.0);
        let clk_h = (clk_font * 1.16).round();
        let clk_top = badge_r.bottom + 6.0 * s;
        let clk_r = RectF::new(crt.left + 8.0, clk_top, crt.right - 8.0, clk_top + clk_h);
        ctx.draw_text(
            rt,
            &v.clock_text,
            clk_r,
            clk_font,
            true,
            color_rgba(250, 243, 228, 0.98 * wa),
            ALIGN_CENTER,
            true,
        );

        let user_upper = if v.user_name.trim().is_empty() {
            "STUDIO".to_string()
        } else {
            v.user_name.trim().to_ascii_uppercase()
        };
        let greet = match v.mode {
            LockScreenMode::BootIntroCold => format!("SELAMAT DATANG, {}", user_upper),
            _ => format!("SELAMAT DATANG KEMBALI, {}", user_upper),
        };
        let greet_h = (20.0 * s).max(15.0);
        ctx.draw_text(
            rt,
            &greet,
            RectF::new(crt.left + 12.0, clk_r.bottom + 2.0, crt.right - 12.0, clk_r.bottom + 2.0 + greet_h),
            (11.8 * s).clamp(9.2, 12.8),
            true,
            color_hex(accent, 0.96 * wa),
            ALIGN_CENTER,
            false,
        );

        let sub = if v.weather.available {
            format!("{} · {:.0}°C {}", v.date_text, v.weather.temp_c, v.weather.condition)
        } else {
            v.date_text.clone()
        };
        ctx.draw_text(
            rt,
            &sub,
            RectF::new(
                crt.left + 12.0,
                clk_r.bottom + 3.0 + greet_h,
                crt.right - 12.0,
                (clk_r.bottom + 3.0 + greet_h + 18.0 * s).min(crt.bottom - 10.0),
            ),
            (10.2 * s).clamp(8.5, 11.2),
            false,
            color_rgba(218, 206, 182, 0.86 * wa),
            ALIGN_CENTER,
            false,
        );
    }

    // Subtle transient bottom pill with progress & skip cue
    let bar_w = 340.0_f32;
    let bar_h = 30.0_f32;
    let bar_x = (sw - bar_w) * 0.5;
    let bar_y = sh - 48.0 + (1.0 - rev) * 10.0;
    let bar = RectF::new(bar_x, bar_y, bar_x + bar_w, bar_y + bar_h);
    fill_rounded_rect(rt, bar, 15.0, color_rgba(18, 14, 11, 0.70 * rev));
    stroke_rounded_rect(rt, bar.inflate(-0.5, -0.5), 15.0, 0.8, color_rgba(242, 224, 190, 0.14 * rev));
    ctx.draw_text(
        rt,
        "Memuat Studio · Klik atau Esc untuk lewati",
        bar,
        10.2,
        false,
        color_rgba(228, 212, 184, 0.86 * rev),
        ALIGN_CENTER,
        false,
    );
}
