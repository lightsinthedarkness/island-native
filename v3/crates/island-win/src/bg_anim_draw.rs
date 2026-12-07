use crate::d2d::{
    color_rgba, draw_line, fill_circle, fill_rounded_rect, mat_mul, mat_rotate_deg, mat_scale,
    mat_translate, D2dContext, ALIGN_CENTER,
};
use island_core::geometry::RectF;
use std::f32::consts::{PI, TAU};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
};

/// Feathered HD sleeping-cat sprites extracted directly from the active `lofi4` wallpaper.
const LOFI3_CAT_CENTER_PNG: &[u8] = include_bytes!("../assets/lofi3-cat-center.png");
const LOFI3_CAT_RIGHT_PNG: &[u8] = include_bytes!("../assets/lofi3-cat-right.png");

/// Draw Zone A (`pixel-lab`): Live glowing mint-green oscilloscope waveform (reacts to WASAPI FFT audio energy!).
pub fn draw_oscilloscope_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
    fft_bands: &[f32; 12],
) {
    let pad_x = w * 0.08;
    let pad_y = h * 0.14;
    let draw_w = (w - pad_x * 2.0).max(16.0);
    let mid_y = h * 0.50;
    let energy = audio_energy.clamp(0.0, 1.0);
    let base_amp = (h * 0.24) * (1.0 + energy * 0.55);

    fill_rounded_rect(
        rt,
        RectF::new(2.0, 2.0, w - 2.0, h - 2.0),
        6.0,
        color_rgba(14, 34, 38, 0.72),
    );
    draw_line(rt, pad_x, mid_y, w - pad_x, mid_y, 0.7, color_rgba(124, 232, 181, 0.14), None);
    draw_line(rt, w * 0.5, pad_y, w * 0.5, h - pad_y, 0.7, color_rgba(124, 232, 181, 0.14), None);

    const SEGS: usize = 24;
    let mut prev_x = pad_x;
    let mut prev_y = mid_y;
    for i in 0..=SEGS {
        let t = i as f32 / SEGS as f32;
        let x = pad_x + t * draw_w;
        let band_idx = ((t * 11.0).round() as usize).min(11);
        let fft_boost = fft_bands[band_idx].clamp(0.0, 1.0) * 0.65;
        let env = (t * PI).sin();
        let wave = (t * TAU * 1.65 - phase_sec * 3.1).sin()
            + 0.35 * (t * TAU * 3.2 + phase_sec * 2.0).sin() * (0.25 + energy + fft_boost);
        let y = mid_y + wave * base_amp * (0.45 + 0.55 * env);

        if i > 0 {
            draw_line(rt, prev_x, prev_y, x, y, 4.2, color_rgba(124, 232, 181, 0.22), Some(&ctx.round_stroke));
            draw_line(rt, prev_x, prev_y, x, y, 1.7, color_rgba(155, 250, 205, 0.94), Some(&ctx.round_stroke));
        }
        prev_x = x;
        prev_y = y;
    }
}

/// Draw Zone B (`pixel-lab`): Rising cyan bubbles & subtle surface shimmer inside the 3D mini-aquarium.
pub fn draw_aquarium_anim(rt: &ID2D1RenderTarget, w: f32, h: f32, phase_sec: f32) {
    const BUBBLES: [(f32, f32, f32, f32); 9] = [
        (0.18, 0.14, 3.0, 0.0),
        (0.28, 0.19, 2.2, 0.31),
        (0.37, 0.12, 3.4, 0.62),
        (0.49, 0.21, 2.0, 0.15),
        (0.56, 0.15, 2.8, 0.48),
        (0.66, 0.17, 2.4, 0.77),
        (0.74, 0.13, 3.2, 0.22),
        (0.82, 0.20, 2.1, 0.55),
        (0.43, 0.16, 2.6, 0.89),
    ];

    let shimmer_a = 0.08 + 0.05 * (phase_sec * 1.8).sin();
    fill_rounded_rect(
        rt,
        RectF::new(w * 0.08, h * 0.05, w * 0.92, h * 0.14),
        6.0,
        color_rgba(122, 215, 240, shimmer_a),
    );

    for &(bx_frac, speed, rad, offset) in &BUBBLES {
        let prog = (phase_sec * speed + offset).fract();
        let y = h * (0.90 - prog * 0.80);
        let sway = (phase_sec * 2.1 + offset * TAU).sin() * 5.5;
        let x = (w * bx_frac + sway).clamp(rad + 2.0, w - rad - 2.0);
        let alpha = (prog * 5.0).min(1.0) * ((1.0 - prog) * 4.0).min(1.0);
        if alpha <= 0.02 {
            continue;
        }
        fill_circle(rt, x, y, rad, color_rgba(148, 232, 255, 0.34 * alpha));
        fill_circle(rt, x - rad * 0.32, y - rad * 0.32, (rad * 0.36).max(0.9), color_rgba(240, 252, 255, 0.72 * alpha));
    }
}

/// Draw Zone C (`pixel-lab`): Dreamy floating "z z Z" particles above the sleeping 3D gray cat + breathing CRT glow.
pub fn draw_cat_sleep_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    const ZZZ: [(&str, f32, f32, f32); 3] = [
        ("z", 11.0, 0.00, 0.42),
        ("z", 13.5, 0.33, 0.50),
        ("Z", 16.0, 0.66, 0.58),
    ];

    for &(glyph, sz, offset, base_x_frac) in &ZZZ {
        let prog = (phase_sec * 0.22 + offset).fract();
        let y = h * (0.52 - prog * 0.44);
        let x = w * base_x_frac + (prog * TAU).sin() * 10.0 + prog * 18.0;
        let alpha = (prog * 3.5).min(1.0) * ((1.0 - prog) * 2.5).min(1.0);
        if alpha <= 0.02 {
            continue;
        }
        let r = RectF::new(x - 14.0, y - 12.0, x + 14.0, y + 12.0);
        ctx.draw_text(rt, glyph, RectF::new(r.left, r.top + 1.0, r.right, r.bottom + 1.0), sz, true, color_rgba(0, 0, 0, 0.35 * alpha), ALIGN_CENTER, false);
        ctx.draw_text(rt, glyph, r, sz, true, color_rgba(166, 232, 255, 0.78 * alpha), ALIGN_CENTER, false);
    }

    let led_a = 0.35 + 0.55 * (0.5 + 0.5 * (phase_sec * 1.4).sin());
    let lx = w * 0.78;
    let ly = h * 0.90;
    fill_circle(rt, lx, ly, 5.5, color_rgba(124, 232, 181, 0.22 * led_a));
    fill_circle(rt, lx, ly, 2.2, color_rgba(148, 255, 208, 0.92 * led_a));
}

/// Warm sunset sunbeams streaming from upper-left window + drifting golden bokeh dust motes.
pub fn draw_desk_sunbeam_dust_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    let breathe = 0.62 + 0.38 * (phase_sec * 0.95).sin();
    let sway = (phase_sec * 0.55).sin() * w * 0.025;
    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }
    for &(cx_f, cy_f, rx_f, ry_f, ang, base_a) in &[
        (0.24f32, 0.24f32, 0.16f32, 0.48f32, -32.0f32, 0.145f32),
        (0.48, 0.32, 0.13, 0.42, -28.0, 0.115),
    ] {
        let cx = w * cx_f + sway;
        let cy = h * cy_f;
        let m = mat_mul(
            mat_translate(-cx, -cy),
            mat_mul(mat_rotate_deg(ang), mat_translate(cx, cy)),
        );
        unsafe {
            rt.SetTransform(&mat_mul(m, prev));
        }
        ctx.fill_radial_ellipse(
            rt,
            cx,
            cy,
            w * rx_f,
            h * ry_f,
            color_rgba(255, 240, 190, base_a * breathe),
            color_rgba(255, 214, 138, base_a * 0.44 * breathe),
            color_rgba(255, 192, 110, 0.0),
        );
    }
    unsafe {
        rt.SetTransform(&prev);
    }

    const MOTES: [(f32, f32, f32, f32, f32); 18] = [
        (0.08, 0.16, 4.2, 0.00, 0.085),
        (0.20, 0.12, 3.2, 0.09, 0.072),
        (0.34, 0.22, 5.0, 0.17, 0.092),
        (0.14, 0.36, 3.4, 0.24, 0.078),
        (0.48, 0.18, 4.4, 0.32, 0.088),
        (0.28, 0.44, 4.6, 0.40, 0.068),
        (0.58, 0.30, 3.2, 0.48, 0.095),
        (0.42, 0.54, 4.0, 0.55, 0.074),
        (0.18, 0.62, 3.8, 0.63, 0.082),
        (0.66, 0.42, 3.0, 0.71, 0.090),
        (0.32, 0.32, 4.2, 0.79, 0.076),
        (0.52, 0.48, 3.6, 0.87, 0.084),
        (0.24, 0.26, 2.8, 0.13, 0.102),
        (0.40, 0.38, 3.8, 0.29, 0.080),
        (0.62, 0.22, 3.4, 0.44, 0.070),
        (0.12, 0.50, 4.4, 0.60, 0.086),
        (0.74, 0.52, 3.2, 0.75, 0.094),
        (0.46, 0.68, 3.8, 0.92, 0.078),
    ];
    for &(bx, by, rad, off, spd) in &MOTES {
        let prog = (phase_sec * spd + off).fract();
        let x = w * (bx + prog * 0.14) + (phase_sec * 0.85 + off * TAU).sin() * 11.0;
        let y = h * (by + prog * 0.16) + (phase_sec * 0.65 + off * TAU).cos() * 6.5;
        let fade = (prog * 4.5).min(1.0) * ((1.0 - prog) * 3.5).min(1.0);
        let tw = (0.50 + 0.50 * (phase_sec * 1.9 + off * TAU).sin()) * fade;
        if tw <= 0.03 {
            continue;
        }
        ctx.fill_radial_ellipse(
            rt,
            x,
            y,
            rad,
            rad,
            color_rgba(255, 250, 224, 0.78 * tw),
            color_rgba(255, 222, 146, 0.32 * tw),
            color_rgba(255, 195, 110, 0.0),
        );
        fill_circle(rt, x, y, (rad * 0.26).max(0.9), color_rgba(255, 252, 236, 0.86 * tw));
    }
}

/// Subtle warm lamp glow under the green desk lamp + cute Soot Sprite (`Susuwatari`)
/// periodic blink & red-star twinkle.
pub fn draw_lofi_lamp_glow_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    let pulse = 0.72 + 0.28 * (phase_sec * 1.15).sin();
    ctx.fill_radial_ellipse(
        rt,
        w * 0.62,
        h * 0.36,
        w * 0.44,
        h * 0.30,
        color_rgba(255, 214, 150, 0.16 * pulse),
        color_rgba(232, 131, 75, 0.065 * pulse),
        color_rgba(232, 131, 75, 0.0),
    );

    let star_x = w * 0.850;
    let star_y = h * 0.595;
    let tw = 0.55 + 0.45 * (phase_sec * 2.4 + 0.8).sin();
    ctx.fill_radial_ellipse(
        rt,
        star_x,
        star_y,
        w * 0.085 * (0.85 + 0.25 * tw),
        w * 0.085 * (0.85 + 0.25 * tw),
        color_rgba(255, 198, 138, 0.26 * tw),
        color_rgba(232, 92, 62, 0.10 * tw),
        color_rgba(232, 92, 62, 0.0),
    );

    let blink_cycle = phase_sec % 4.2;
    if blink_cycle > 3.96 && blink_cycle < 4.14 {
        let eye_y = h * 0.772;
        let eye_l = w * 0.822;
        let eye_r = w * 0.882;
        let er = (w * 0.024).clamp(3.2, 7.0);
        fill_circle(rt, eye_l, eye_y, er, color_rgba(14, 18, 14, 0.92));
        fill_circle(rt, eye_r, eye_y, er, color_rgba(14, 18, 14, 0.92));
    }
}

/// Living Sleeping Black Cat #1 (under the center monitor): feathered HD sprite with organic
/// chest breathing, inhale rim shimmer, and floating sleepy `z z Z`.
pub fn draw_lofi_cat_center_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    let Some(cat) = ctx.decode_bitmap(rt, LOFI3_CAT_CENTER_PNG) else {
        return;
    };
    let breath = 0.5 - 0.5 * (phase_sec * (TAU / 3.8)).cos();
    let sx = 1.0 + 0.014 * breath;
    let sy = 1.0 + 0.044 * breath;
    let dy = -2.2 * breath;

    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }
    let pivot_x = w * 0.50;
    let pivot_y = h * 0.84;
    let m = mat_mul(
        mat_translate(-pivot_x, -pivot_y),
        mat_mul(mat_scale(sx, sy), mat_translate(pivot_x, pivot_y + dy)),
    );
    let dst = D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h };
    unsafe {
        rt.SetTransform(&mat_mul(m, prev));
        rt.DrawBitmap(&cat, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        rt.SetTransform(&prev);
    }

    ctx.fill_radial_ellipse(
        rt,
        w * 0.44,
        h * 0.36 + dy,
        w * 0.24,
        h * 0.13,
        color_rgba(168, 212, 152, 0.11 * breath),
        color_rgba(143, 196, 134, 0.04 * breath),
        color_rgba(143, 196, 134, 0.0),
    );

    for (idx, offset) in [0.0f32, 0.35, 0.70].iter().enumerate() {
        let p = (phase_sec * 0.24 + offset).fract();
        let alpha = (p * 4.0).min(1.0) * ((1.0 - p) * 2.5).min(1.0) * 0.78;
        if alpha <= 0.02 {
            continue;
        }
        let zx = w * 0.74 + p * w * 0.14 + (p * TAU).sin() * 3.5;
        let zy = h * 0.36 - p * h * 0.30;
        let sz = [9.0f32, 11.0, 13.0][idx];
        let glyph = if idx == 2 { "Z" } else { "z" };
        ctx.draw_text(
            rt,
            glyph,
            RectF::new(zx - 10.0, zy - 10.0, zx + 10.0, zy + 10.0),
            sz,
            true,
            color_rgba(220, 232, 196, alpha),
            ALIGN_CENTER,
            false,
        );
    }
}

/// Living Sleeping Black Cat #2 (on the right shelf under the green lamp): independent out-of-phase
/// organic breathing + warm green-lamp highlight shimmer.
pub fn draw_lofi_cat_right_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    let Some(cat) = ctx.decode_bitmap(rt, LOFI3_CAT_RIGHT_PNG) else {
        return;
    };
    let breath = 0.5 - 0.5 * (phase_sec * (TAU / 4.5) + 1.7).cos();
    let sx = 1.0 + 0.015 * breath;
    let sy = 1.0 + 0.046 * breath;
    let dy = -2.3 * breath;

    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }
    let pivot_x = w * 0.52;
    let pivot_y = h * 0.84;
    let m = mat_mul(
        mat_translate(-pivot_x, -pivot_y),
        mat_mul(mat_scale(sx, sy), mat_translate(pivot_x, pivot_y + dy)),
    );
    let dst = D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h };
    unsafe {
        rt.SetTransform(&mat_mul(m, prev));
        rt.DrawBitmap(&cat, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        rt.SetTransform(&prev);
    }

    ctx.fill_radial_ellipse(
        rt,
        w * 0.56,
        h * 0.32 + dy,
        w * 0.26,
        h * 0.14,
        color_rgba(255, 212, 148, 0.14 * breath),
        color_rgba(232, 131, 75, 0.05 * breath),
        color_rgba(232, 131, 75, 0.0),
    );

    for (idx, offset) in [0.15f32, 0.62].iter().enumerate() {
        let p = (phase_sec * 0.21 + offset).fract();
        let alpha = (p * 4.0).min(1.0) * ((1.0 - p) * 2.5).min(1.0) * 0.72;
        if alpha <= 0.02 {
            continue;
        }
        let zx = w * 0.20 - p * w * 0.10 + (p * TAU).sin() * 3.0;
        let zy = h * 0.34 - p * h * 0.28;
        let sz = [9.0f32, 11.0][idx];
        ctx.draw_text(
            rt,
            "z",
            RectF::new(zx - 9.0, zy - 9.0, zx + 9.0, zy + 9.0),
            sz,
            true,
            color_rgba(244, 214, 174, alpha),
            ALIGN_CENTER,
            false,
        );
    }
}

/// Left Sunset Blinds Dust Motes + Live Quartz-Ticking Analog Alarm Clock.
pub fn draw_lofi_blinds_and_clock_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    draw_desk_sunbeam_dust_anim(rt, ctx, w, h, phase_sec);

    let cx = w * 0.341;
    let cy = h * 0.790;
    let rad = (h * 0.048).clamp(11.0, 28.0);
    let sec_step = phase_sec.floor();
    let frac = (phase_sec - sec_step).clamp(0.0, 1.0);
    let tick_ease = (frac / 0.12).clamp(0.0, 1.0);
    let angle = ((sec_step + tick_ease * tick_ease * (3.0 - 2.0 * tick_ease)) / 60.0) * TAU - PI * 0.5;
    let tip_x = cx + angle.cos() * rad;
    let tip_y = cy + angle.sin() * rad;
    draw_line(rt, cx, cy, tip_x, tip_y, 1.25, color_rgba(216, 78, 42, 0.88), Some(&ctx.round_stroke));
    fill_circle(rt, cx, cy, 1.8, color_rgba(32, 24, 20, 0.92));
}

/// Audio-Reactive Mechanical Keyboard Lo-Fi Glow Wave.
pub fn draw_lofi_keyboard_glow_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
    fft_bands: &[f32; 12],
) {
    let energy = audio_energy.clamp(0.0, 1.0);
    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let m = mat_mul(
            mat_mul(mat_translate(-cx, -cy), mat_rotate_deg(5.5)),
            mat_translate(cx, cy),
        );
        rt.SetTransform(&mat_mul(m, prev));
    }

    for i in 0..10 {
        let t = i as f32 / 9.0;
        let kx = w * (0.12 + t * 0.76);
        let ky = h * 0.52;
        let band = fft_bands[(i * 11 / 9).min(11)].clamp(0.0, 1.0);
        let wave = 0.5 + 0.5 * (phase_sec * 1.8 - t * TAU * 0.85).sin();
        let glow = (0.06 + 0.08 * wave + 0.22 * band + 0.14 * energy).clamp(0.0, 0.36);
        let col_core = if i % 2 == 0 {
            color_rgba(244, 152, 88, glow)
        } else {
            color_rgba(143, 214, 164, glow)
        };
        ctx.fill_radial_ellipse(
            rt,
            kx,
            ky,
            w * 0.075,
            h * 0.24,
            col_core,
            color_rgba(232, 131, 75, glow * 0.35),
            color_rgba(232, 131, 75, 0.0),
        );
    }

    unsafe {
        rt.SetTransform(&prev);
    }
}
