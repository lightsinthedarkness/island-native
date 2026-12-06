use crate::d2d::{
    color_rgba, draw_line, fill_circle, fill_radial_ellipse, fill_rounded_rect, mat_mul,
    mat_rotate_deg, mat_scale, mat_translate, stroke_ellipse, D2dContext, ALIGN_CENTER,
};
use island_core::geometry::RectF;
use std::f32::consts::{PI, TAU};
use std::sync::{Mutex, OnceLock};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
};

/// Draw Zone A: Live glowing mint-green oscilloscope waveform (reacts to WASAPI FFT audio energy!).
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

    // Subtle dark-mint CRT phosphor veil so the new animated wave cleanly replaces the static wave
    fill_rounded_rect(
        rt,
        RectF::new(2.0, 2.0, w - 2.0, h - 2.0),
        6.0,
        color_rgba(14, 34, 38, 0.72),
    );

    // Faint retro oscilloscope reticle grid
    draw_line(
        rt,
        pad_x,
        mid_y,
        w - pad_x,
        mid_y,
        0.7,
        color_rgba(124, 232, 181, 0.14),
        None,
    );
    draw_line(
        rt,
        w * 0.5,
        pad_y,
        w * 0.5,
        h - pad_y,
        0.7,
        color_rgba(124, 232, 181, 0.14),
        None,
    );

    // Smooth 24-segment glowing waveform (outer glow + crisp mint core)
    const SEGS: usize = 24;
    let mut prev_x = pad_x;
    let mut prev_y = mid_y;
    for i in 0..=SEGS {
        let t = i as f32 / SEGS as f32;
        let x = pad_x + t * draw_w;
        let band_idx = ((t * 11.0).round() as usize).min(11);
        let fft_boost = fft_bands[band_idx].clamp(0.0, 1.0) * 0.65;
        let env = (t * std::f32::consts::PI).sin(); // smooth taper at edges
        let wave = (t * TAU * 1.65 - phase_sec * 3.1).sin()
            + 0.35 * (t * TAU * 3.2 + phase_sec * 2.0).sin() * (0.25 + energy + fft_boost);
        let y = mid_y + wave * base_amp * (0.45 + 0.55 * env);

        if i > 0 {
            draw_line(
                rt,
                prev_x,
                prev_y,
                x,
                y,
                4.2,
                color_rgba(124, 232, 181, 0.22),
                Some(&ctx.round_stroke),
            );
            draw_line(
                rt,
                prev_x,
                prev_y,
                x,
                y,
                1.7,
                color_rgba(155, 250, 205, 0.94),
                Some(&ctx.round_stroke),
            );
        }
        prev_x = x;
        prev_y = y;
    }
}

/// Draw Zone B: Rising cyan bubbles & subtle surface shimmer inside the 3D mini-aquarium.
pub fn draw_aquarium_anim(rt: &ID2D1RenderTarget, w: f32, h: f32, phase_sec: f32) {
    // 9 deterministic bubbles rising smoothly at varied speeds and radii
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

    // Soft pulsing cyan caustic shimmer near top water surface
    let shimmer_a = 0.08 + 0.05 * (phase_sec * 1.8).sin();
    fill_rounded_rect(
        rt,
        RectF::new(w * 0.08, h * 0.05, w * 0.92, h * 0.14),
        6.0,
        color_rgba(122, 215, 240, shimmer_a),
    );

    for &(bx_frac, speed, rad, offset) in &BUBBLES {
        let prog = (phase_sec * speed + offset).fract(); // 0 (bottom) -> 1 (top)
        let y = h * (0.90 - prog * 0.80);
        let sway = (phase_sec * 2.1 + offset * TAU).sin() * 5.5;
        let x = (w * bx_frac + sway).clamp(rad + 2.0, w - rad - 2.0);
        // Smooth fade in at bottom & pop-fade near surface
        let alpha = (prog * 5.0).min(1.0) * ((1.0 - prog) * 4.0).min(1.0);
        if alpha <= 0.02 {
            continue;
        }
        fill_circle(rt, x, y, rad, color_rgba(148, 232, 255, 0.34 * alpha));
        fill_circle(
            rt,
            x - rad * 0.32,
            y - rad * 0.32,
            (rad * 0.36).max(0.9),
            color_rgba(240, 252, 255, 0.72 * alpha),
        );
    }
}

/// Photorealistic cropped/feathered sprites extracted directly from the active vintage wallpaper.
const RETRO_DESK_CAT_PNG: &[u8] = include_bytes!("../assets/retro-desk-cat.png");
const LOFI3_CAT_CENTER_PNG: &[u8] = include_bytes!("../assets/lofi3-cat-center.png");
const LOFI3_CAT_RIGHT_PNG: &[u8] = include_bytes!("../assets/lofi3-cat-right.png");
const SLEEP_AQUARIUM_WATER_PNG: &[u8] = include_bytes!("../assets/sleep-aquarium-water.png");
const SLEEP_CAT_TORSO_PNG: &[u8] = include_bytes!("../assets/sleep-cat-torso.png");
const SLEEP_SCOPE_BG_PNG: &[u8] = include_bytes!("../assets/sleep-scope-bg.png");
const SLEEP_JELLYFISH_BG_PNG: &[u8] = include_bytes!("../assets/sleep-jellyfish-bg.png");
const SLEEP_JELLYFISH_PNG: &[u8] = include_bytes!("../assets/sleep-jellyfish.png");

struct WaterBaseTexture {
    w: usize,
    h: usize,
    pbgra: Vec<u8>,
}

static AQUARIUM_WATER_TEX: OnceLock<Option<WaterBaseTexture>> = OnceLock::new();
static JELLYFISH_WATER_TEX: OnceLock<Option<WaterBaseTexture>> = OnceLock::new();
static AQUARIUM_SCRATCH: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
static JELLYFISH_SCRATCH: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn build_aquarium_water_texture(ctx: &D2dContext) -> Option<WaterBaseTexture> {
    let (sw, sh, src) = ctx.decode_pbgra_pixels(SLEEP_AQUARIUM_WATER_PNG)?;
    let dst_w = 210usize;
    let dst_h = 118usize;
    let mut dst = vec![0u8; dst_w * dst_h * 4];
    let sw_i = sw as usize;
    let sh_i = sh as usize;
    for y in 0..dst_h {
        let v = y as f32 / (dst_h - 1) as f32;
        let fy = v * (sh_i - 1) as f32;
        let y0 = (fy.floor() as usize).min(sh_i - 1);
        let y1 = (y0 + 1).min(sh_i - 1);
        let wy = fy - y0 as f32;
        for x in 0..dst_w {
            let u = x as f32 / (dst_w - 1) as f32;
            // Smooth feathered mask excluding left walnut post (`u < 0.112`), top rim, and front trim.
            let mx = smoothstep(0.112, 0.178, u) * smoothstep(0.992, 0.930, u);
            let my = smoothstep(0.055, 0.125, v) * smoothstep(0.955, 0.820, v);
            let mask_a = (mx * my * 238.0).round().clamp(0.0, 238.0);
            let out_i = (y * dst_w + x) * 4;
            if mask_a < 1.0 {
                continue;
            }
            let fx = u * (sw_i - 1) as f32;
            let x0 = (fx.floor() as usize).min(sw_i - 1);
            let x1 = (x0 + 1).min(sw_i - 1);
            let wx = fx - x0 as f32;
            let idx = |px: usize, py: usize| (py * sw_i + px) * 4;
            let i00 = idx(x0, y0);
            let i10 = idx(x1, y0);
            let i01 = idx(x0, y1);
            let i11 = idx(x1, y1);
            let a_scale = mask_a / 255.0;
            for c in 0..3 {
                let c0 = src[i00 + c] as f32 * (1.0 - wx) + src[i10 + c] as f32 * wx;
                let c1 = src[i01 + c] as f32 * (1.0 - wx) + src[i11 + c] as f32 * wx;
                let col = ((c0 * (1.0 - wy) + c1 * wy) * a_scale).round().clamp(0.0, mask_a);
                dst[out_i + c] = col as u8;
            }
            dst[out_i + 3] = mask_a as u8;
        }
    }
    Some(WaterBaseTexture { w: dst_w, h: dst_h, pbgra: dst })
}

fn build_jellyfish_water_texture(ctx: &D2dContext) -> Option<WaterBaseTexture> {
    let (sw, sh, src) = ctx.decode_pbgra_pixels(SLEEP_JELLYFISH_BG_PNG)?;
    Some(WaterBaseTexture {
        w: sw as usize,
        h: sh as usize,
        pbgra: src,
    })
}

#[allow(clippy::too_many_arguments)]
fn shade_water_band(
    tex: &WaterBaseTexture,
    band: &mut [u8],
    y_start: usize,
    phase_sec: f32,
    intensity: f32,
    caustic_rgb: [f32; 3],
    max_amp: f32,
) {
    let w = tex.w;
    let h = tex.h;
    let w_f = (w.max(2) - 1) as f32;
    let h_f = (h.max(2) - 1) as f32;
    let rows = band.len() / (w * 4);
    for local_y in 0..rows {
        let y = y_start + local_y;
        let v = y as f32 / h_f;
        let depth_atten = 1.0 - v * 0.28;
        let y_row_off = local_y * w * 4;
        for x in 0..w {
            let base_i = (y * w + x) * 4;
            let out_i = y_row_off + x * 4;
            let mask_a = tex.pbgra[base_i + 3];
            if mask_a < 2 {
                band[out_i] = 0;
                band[out_i + 1] = 0;
                band[out_i + 2] = 0;
                band[out_i + 3] = 0;
                continue;
            }
            let mask_f = mask_a as f32;
            let edge_damp = (mask_f / 238.0).clamp(0.0, 1.0);
            let u = x as f32 / w_f;

            let p1 = u * 11.5 - phase_sec * 1.45 + v * 3.8;
            let p2 = u * 19.2 + phase_sec * 1.05 - v * 6.4;
            let p3 = (u * 0.7 + v * 1.1) * 14.0 - phase_sec * 0.85;
            let disp_scale = max_amp * depth_atten * edge_damp;
            let dx = (0.55 * p1.cos() + 0.30 * p2.cos() + 0.15 * p3.cos()) * disp_scale;
            let dy = (0.35 * p1.sin() - 0.25 * p2.cos() + 0.20 * p3.sin()) * (disp_scale * 0.68);

            let sx = (x as f32 + dx).clamp(0.0, w_f);
            let sy = (y as f32 + dy).clamp(0.0, h_f);
            let x0 = (sx.floor() as usize).min(w - 1);
            let x1 = (x0 + 1).min(w - 1);
            let y0 = (sy.floor() as usize).min(h - 1);
            let y1 = (y0 + 1).min(h - 1);
            let wx = sx - x0 as f32;
            let wy = sy - y0 as f32;

            let i00 = (y0 * w + x0) * 4;
            let i10 = (y0 * w + x1) * 4;
            let i01 = (y1 * w + x0) * 4;
            let i11 = (y1 * w + x1) * 4;

            let a0 = tex.pbgra[i00 + 3] as f32 * (1.0 - wx) + tex.pbgra[i10 + 3] as f32 * wx;
            let a1 = tex.pbgra[i01 + 3] as f32 * (1.0 - wx) + tex.pbgra[i11 + 3] as f32 * wx;
            let src_a = (a0 * (1.0 - wy) + a1 * wy).max(1.0);
            let renorm = (mask_f / src_a).min(1.8);

            // Physical caustic interference crests intensified near sunlit upper water column
            let c1 = (u * 15.0 - phase_sec * 1.45 + (v * 5.2 + phase_sec * 0.4).sin() * 1.1).sin();
            let c2 = (u * 23.0 + phase_sec * 1.05 - v * 7.8).cos();
            let crest = (c1 * c2).max(0.0).powf(2.4) * intensity * (0.40 + 0.60 * (1.0 - v).max(0.15));
            let caustic_add = crest * mask_f;

            for c in 0..3 {
                let s0 = tex.pbgra[i00 + c] as f32 * (1.0 - wx) + tex.pbgra[i10 + c] as f32 * wx;
                let s1 = tex.pbgra[i01 + c] as f32 * (1.0 - wx) + tex.pbgra[i11 + c] as f32 * wx;
                let sampled = (s0 * (1.0 - wy) + s1 * wy) * renorm;
                let lit = (sampled + caustic_add * caustic_rgb[2 - c]).round().clamp(0.0, mask_f);
                band[out_i + c] = lit as u8;
            }
            band[out_i + 3] = mask_a;
        }
    }
}

fn shade_water_parallel(
    tex: &WaterBaseTexture,
    out_pbgra: &mut Vec<u8>,
    phase_sec: f32,
    intensity: f32,
    caustic_rgb: [f32; 3],
    max_amp: f32,
) {
    let needed = tex.w * tex.h * 4;
    if out_pbgra.len() != needed {
        out_pbgra.resize(needed, 0);
    }
    let mid_row = tex.h / 2;
    let split_byte = mid_row * tex.w * 4;
    if tex.h >= 24 && split_byte > 0 && split_byte < needed {
        let (top, bot) = out_pbgra.split_at_mut(split_byte);
        std::thread::scope(|s| {
            s.spawn(|| {
                shade_water_band(tex, top, 0, phase_sec, intensity, caustic_rgb, max_amp);
            });
            shade_water_band(tex, bot, mid_row, phase_sec, intensity, caustic_rgb, max_amp);
        });
    } else {
        shade_water_band(tex, out_pbgra, 0, phase_sec, intensity, caustic_rgb, max_amp);
    }
}

/// Sleep Sanctuary Zone 1: Multi-threaded BGRA Snell-refraction & caustic water shader, meniscus ripple,
/// optical micro-bubbles, and brushed-aluminum Hi-Fi amp warm amber LED bloom (`x: 80..394, y: 412..660` of `1376×768`).
pub fn draw_sleep_aquarium_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
) {
    // Clip volumetric water caustics & bubbles strictly inside glass water volume
    let wl = w * 0.0325;
    let wr = w * 0.9697;
    let wt = h * 0.0379;
    let wb = h * 0.703;
    let clip = D2D_RECT_F { left: wl, top: wt, right: wr, bottom: wb };
    unsafe {
        rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }

    // 0. Real-time 2-band parallelized BGRA Snell refraction & caustic wave shader on cropped aquarium water
    let tex_opt = AQUARIUM_WATER_TEX.get_or_init(|| build_aquarium_water_texture(ctx));
    if let Some(tex) = tex_opt.as_ref() {
        let scratch_mtx = AQUARIUM_SCRATCH.get_or_init(|| Mutex::new(Vec::new()));
        if let Ok(mut buf) = scratch_mtx.lock() {
            let energy = audio_energy.clamp(0.0, 1.0);
            shade_water_parallel(
                tex,
                &mut buf,
                phase_sec,
                0.24 + energy * 0.14,
                [0.42, 0.94, 0.96],
                1.55 + energy * 0.45,
            );
            if let Some(bmp) = ctx.upload_dynamic_pbgra_bitmap(
                rt,
                0xA9A2_1A01,
                tex.w as u32,
                tex.h as u32,
                &buf,
            ) {
                let water_dst = D2D_RECT_F { left: wl, top: wt, right: wr, bottom: wb };
                unsafe {
                    rt.DrawBitmap(
                        &bmp,
                        Some(&water_dst),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }
        }
    }

    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }

    // 1. Slanted volumetric aqua light shafts undulating across water depth
    for &(frac_x, phase_off, ray_w, base_a) in &[
        (0.28f32, 0.0f32, 0.095f32, 0.075f32),
        (0.54, 1.8, 0.115, 0.085),
        (0.76, 3.5, 0.085, 0.062),
    ] {
        let sway = (phase_sec * 0.42 + phase_off).sin() * w * 0.025;
        let pulse = 0.72 + 0.28 * (phase_sec * 0.65 + phase_off).sin();
        let rx_c = w * frac_x + sway;
        let ry_c = h * 0.31;
        let ray_m = mat_mul(
            mat_translate(-rx_c, -ry_c),
            mat_mul(mat_rotate_deg(14.0), mat_translate(rx_c, ry_c)),
        );
        unsafe {
            rt.SetTransform(&mat_mul(ray_m, prev));
        }
        fill_radial_ellipse(
            rt,
            rx_c,
            ry_c,
            w * ray_w,
            h * 0.30,
            color_rgba(164, 248, 245, base_a * pulse),
            color_rgba(118, 224, 228, base_a * 0.42 * pulse),
            color_rgba(88, 198, 210, 0.0),
        );
    }
    unsafe {
        rt.SetTransform(&prev);
    }

    // 2. Subtle top-water meniscus shimmer curve
    let mw = wr - wl;
    let segs = 18usize;
    let mut mx0 = wl + 6.0;
    let mut my0 = wt + 8.0;
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let x = wl + 6.0 + t * (mw - 12.0);
        let ripple = (t * TAU * 2.4 - phase_sec * 1.4).sin() * 1.1
            + (t * TAU * 4.2 + phase_sec * 0.9).cos() * 0.55;
        let y = wt + 8.5 + ripple;
        if i > 0 {
            let env = (t * PI).sin();
            draw_line(
                rt,
                mx0,
                my0,
                x,
                y,
                1.3,
                color_rgba(196, 252, 250, 0.19 * env),
                Some(&ctx.round_stroke),
            );
        }
        mx0 = x;
        my0 = y;
    }

    // 3. Refracted optical micro-bubbles (crisp meniscus rim + pinprick highlight, never opaque dots)
    const MICRO_BUBBLES: [(f32, f32, f32, f32); 11] = [
        (0.16, 0.11, 1.5, 0.04),
        (0.24, 0.15, 1.1, 0.37),
        (0.32, 0.09, 1.9, 0.68),
        (0.41, 0.14, 1.3, 0.21),
        (0.48, 0.10, 1.7, 0.53),
        (0.57, 0.16, 1.0, 0.85),
        (0.64, 0.12, 1.6, 0.14),
        (0.71, 0.08, 2.1, 0.44),
        (0.79, 0.13, 1.2, 0.76),
        (0.86, 0.10, 1.5, 0.29),
        (0.36, 0.17, 1.1, 0.91),
    ];
    for &(bx_frac, speed, rad, off) in &MICRO_BUBBLES {
        let prog = (phase_sec * speed + off).fract();
        let y = wt + (wb - wt) * (0.94 - prog * 0.88);
        let wobble = (phase_sec * 1.9 + off * TAU).sin() * 2.6;
        let x = (wl + (wr - wl) * bx_frac + wobble).clamp(wl + rad + 2.0, wr - rad - 2.0);
        let alpha = (prog * 5.0).min(1.0) * ((1.0 - prog) * 4.0).min(1.0);
        if alpha <= 0.03 {
            continue;
        }
        fill_circle(rt, x, y, rad, color_rgba(16, 46, 52, 0.24 * alpha));
        stroke_ellipse(rt, x, y, rad, rad, 0.65, color_rgba(196, 248, 255, 0.42 * alpha));
        fill_circle(rt, x - rad * 0.34, y - rad * 0.34, (rad * 0.32).max(0.55), color_rgba(244, 255, 255, 0.74 * alpha));
    }

    // 4. Out-of-focus suspended aquatic micro-plankton drifting slowly in current
    for &(px, py, off) in &[
        (0.22f32, 0.34f32, 0.0f32),
        (0.44, 0.26, 1.4),
        (0.61, 0.42, 2.7),
        (0.74, 0.30, 4.1),
        (0.35, 0.52, 5.2),
    ] {
        let x = wl + (wr - wl) * px + (phase_sec * 0.32 + off).sin() * 7.0;
        let y = wt + (wb - wt) * py + (phase_sec * 0.24 + off).cos() * 3.5;
        let tw = 0.45 + 0.55 * (phase_sec * 0.9 + off).sin();
        fill_radial_ellipse(
            rt,
            x,
            y,
            2.2,
            2.2,
            color_rgba(202, 252, 250, 0.17 * tw),
            color_rgba(148, 232, 236, 0.06 * tw),
            color_rgba(120, 220, 226, 0.0),
        );
    }

    unsafe {
        rt.PopAxisAlignedClip();
    }

    // 5. Hi-Fi amplifier warm amber indicator LED subtle bloom (`x=109, y=637` -> local 0.092, 0.907)
    let led_p = 0.74 + 0.18 * (phase_sec * 1.4).sin() + 0.08 * audio_energy.clamp(0.0, 1.0);
    let lx = w * 0.092;
    let ly = h * 0.907;
    fill_radial_ellipse(
        rt,
        lx,
        ly,
        w * 0.042,
        w * 0.042,
        color_rgba(255, 222, 146, 0.58 * led_p),
        color_rgba(255, 142, 36, 0.22 * led_p),
        color_rgba(255, 100, 16, 0.0),
    );
}

/// Sleep Sanctuary Zone 2: Warm tungsten brass-lamp subtle ambient breathe + shallow-DOF golden bokeh dust
/// (`x: 461..771, y: 353..706` of `1376×768`).
pub fn draw_sleep_lamp_dust_anim(rt: &ID2D1RenderTarget, w: f32, h: f32, phase_sec: f32) {
    // 1. Subtle 1/f tungsten filament warmth modulate under brass lamp cone & walnut tabletop pool
    let filament = 0.5 + 0.5 * (phase_sec * 0.85).sin() * 0.7 + 0.15 * (phase_sec * 2.1).cos();
    fill_radial_ellipse(
        rt,
        w * 0.45,
        h * 0.40,
        w * 0.34,
        h * 0.26,
        color_rgba(255, 212, 134, 0.062 * filament),
        color_rgba(255, 178, 86, 0.025 * filament),
        color_rgba(255, 150, 60, 0.0),
    );
    fill_radial_ellipse(
        rt,
        w * 0.48,
        h * 0.84,
        w * 0.44,
        h * 0.15,
        color_rgba(255, 198, 114, 0.045 * filament),
        color_rgba(244, 158, 74, 0.018 * filament),
        color_rgba(220, 128, 48, 0.0),
    );

    // 2. Out-of-focus bokeh golden dust motes drifting upward along convective air from lamp bulb
    const BOKEH_DUST: [(f32, f32, f32, f32); 9] = [
        (0.32, 0.48, 4.4, 0.00),
        (0.46, 0.36, 3.0, 0.18),
        (0.58, 0.56, 5.2, 0.33),
        (0.38, 0.68, 2.8, 0.49),
        (0.66, 0.42, 3.8, 0.61),
        (0.52, 0.74, 4.6, 0.74),
        (0.28, 0.62, 3.2, 0.26),
        (0.62, 0.66, 2.6, 0.85),
        (0.42, 0.52, 3.5, 0.42),
    ];
    for &(bx, by, rad, off) in &BOKEH_DUST {
        let prog = (phase_sec * 0.045 + off).fract();
        let x = w * bx + (phase_sec * 0.45 + off * TAU).sin() * 9.0;
        let y = h * (by - prog * 0.16) + (phase_sec * 0.38 + off * TAU).cos() * 4.5;
        let fade = (prog * 4.0).min(1.0) * ((1.0 - prog) * 3.0).min(1.0);
        let tw = (0.45 + 0.55 * (phase_sec * 1.15 + off * TAU).sin()) * fade;
        if tw <= 0.03 {
            continue;
        }
        fill_radial_ellipse(
            rt,
            x,
            y,
            rad,
            rad,
            color_rgba(255, 232, 178, 0.22 * tw),
            color_rgba(255, 198, 118, 0.09 * tw),
            color_rgba(255, 172, 82, 0.0),
        );
    }
}

/// Sleep Sanctuary Zone 3: Real recessed CRT Oscilloscope (`x: 696..816, y: 576..664` of `1376×768`).
/// Uses clean glass background patch extracted from #4 so warm bezel lamp sheen stays 100% authentic,
/// overlays crisp reticle ticks, multi-pass electron phosphor persistence beam + traveling sweep dot,
/// curved corner glass reflection, and pulsing panel status LEDs.
pub fn draw_sleep_oscilloscope_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
    fft_bands: &[f32; 12],
) {
    // 1. Place extracted clean glass patch (`698..787, 578..660` inside `696..816, 576..664`)
    if let Some(glass) = ctx.decode_bitmap(rt, SLEEP_SCOPE_BG_PNG) {
        let dst = D2D_RECT_F {
            left: w * (2.0 / 120.0),
            top: h * (2.0 / 88.0),
            right: w * (91.0 / 120.0),
            bottom: h * (84.0 / 88.0),
        };
        unsafe {
            rt.DrawBitmap(&glass, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    // 2. Clip active beam strictly inside recessed glass aperture (`x=710..782, y=595..655` -> `14..86 / 120`, `19..79 / 88`)
    let gl = w * (14.5 / 120.0);
    let gr = w * (85.0 / 120.0);
    let gt = h * (19.5 / 88.0);
    let gb = h * (78.0 / 88.0);
    let clip = D2D_RECT_F { left: gl, top: gt, right: gr, bottom: gb };
    unsafe {
        rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }

    let gw = (gr - gl).max(8.0);
    let gh = (gb - gt).max(8.0);
    let mid_y = (gt + gb) * 0.5;
    let mid_x = (gl + gr) * 0.5;

    // Subtle analog reticle crosshairs + division ticks
    draw_line(rt, gl + 2.0, mid_y, gr - 2.0, mid_y, 0.6, color_rgba(148, 232, 192, 0.13), None);
    draw_line(rt, mid_x, gt + 2.0, mid_x, gb - 2.0, 0.6, color_rgba(148, 232, 192, 0.13), None);
    for t_idx in 1..6 {
        let tx = gl + gw * (t_idx as f32 / 6.0);
        draw_line(rt, tx, mid_y - 2.2, tx, mid_y + 2.2, 0.6, color_rgba(164, 240, 202, 0.14), None);
    }
    for t_idx in 1..4 {
        let ty = gt + gh * (t_idx as f32 / 4.0);
        draw_line(rt, mid_x - 2.2, ty, mid_x + 2.2, ty, 0.6, color_rgba(164, 240, 202, 0.14), None);
    }

    let energy = audio_energy.clamp(0.0, 1.0);
    let base_amp = gh * (0.28 + energy * 0.12);
    let sample_wave = |t: f32, ph: f32| -> f32 {
        let band = ((t * 11.0).round() as usize).min(11);
        let fft = fft_bands[band].clamp(0.0, 1.0) * 0.48;
        let env = (t * PI).sin();
        let main = (t * TAU * 1.15 - ph * 2.5).sin();
        let harm = 0.24 * (t * TAU * 2.8 + ph * 1.7).sin() * (0.18 + energy + fft);
        mid_y + (main + harm) * base_amp * (0.55 + 0.45 * env)
    };

    const SEGS: usize = 36;
    // Phosphor afterglow ghost trace (slightly delayed phase)
    let mut px = gl + 2.0;
    let mut py = sample_wave(0.0, phase_sec - 0.18);
    for i in 1..=SEGS {
        let t = i as f32 / SEGS as f32;
        let x = gl + 2.0 + t * (gw - 4.0);
        let y = sample_wave(t, phase_sec - 0.18);
        draw_line(rt, px, py, x, y, 1.8, color_rgba(102, 232, 174, 0.16), Some(&ctx.round_stroke));
        px = x;
        py = y;
    }

    // Active optical CRT phosphor beam (wide bloom + mid glow + bright hot white-mint electron core)
    px = gl + 2.0;
    py = sample_wave(0.0, phase_sec);
    for i in 1..=SEGS {
        let t = i as f32 / SEGS as f32;
        let x = gl + 2.0 + t * (gw - 4.0);
        let y = sample_wave(t, phase_sec);
        draw_line(rt, px, py, x, y, 4.4, color_rgba(104, 245, 184, 0.18), Some(&ctx.round_stroke));
        draw_line(rt, px, py, x, y, 2.1, color_rgba(154, 255, 212, 0.46), Some(&ctx.round_stroke));
        draw_line(rt, px, py, x, y, 1.05, color_rgba(232, 255, 244, 0.94), Some(&ctx.round_stroke));
        px = x;
        py = y;
    }

    // Bright traveling phosphor electron spot sweeping across screen
    let sweep_t = (phase_sec * 0.45).fract();
    let spot_x = gl + 2.0 + sweep_t * (gw - 4.0);
    let spot_y = sample_wave(sweep_t, phase_sec);
    fill_radial_ellipse(
        rt,
        spot_x,
        spot_y,
        7.5,
        7.5,
        color_rgba(242, 255, 248, 0.92),
        color_rgba(132, 255, 198, 0.36),
        color_rgba(92, 236, 172, 0.0),
    );

    // Curved glass corner reflection
    fill_radial_ellipse(
        rt,
        gl + gw * 0.22,
        gt + gh * 0.22,
        gw * 0.26,
        gh * 0.16,
        color_rgba(244, 252, 236, 0.055),
        color_rgba(224, 244, 224, 0.02),
        color_rgba(200, 232, 210, 0.0),
    );

    unsafe {
        rt.PopAxisAlignedClip();
    }

    // 3. Dual green status LEDs on oscilloscope right panel (`x=803, y=634..648` -> `0.892, 0.650 & 0.770`)
    let led_a = 0.62 + 0.26 * (phase_sec * 1.9).sin() + 0.12 * energy;
    for &(ly_f, scale) in &[(0.652f32, 1.0f32), (0.768f32, 0.78f32)] {
        fill_radial_ellipse(
            rt,
            w * 0.892,
            h * ly_f,
            w * 0.048,
            w * 0.048,
            color_rgba(180, 255, 206, 0.62 * led_a * scale),
            color_rgba(92, 236, 152, 0.24 * led_a * scale),
            color_rgba(62, 200, 120, 0.0),
        );
    }
}

/// Sleep Sanctuary Zone 4: Photorealistic floating bioluminescent jellyfish in glass jar
/// (`x: 920..1006, y: 536..708` of `1376×768`).
pub fn draw_sleep_jellyfish_anim(rt: &ID2D1RenderTarget, ctx: &D2dContext, w: f32, h: f32, phase_sec: f32) {
    let jar_h = h * (146.0 / 172.0);
    let jar_dst = D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: jar_h };
    let jelly_tex_opt = JELLYFISH_WATER_TEX.get_or_init(|| build_jellyfish_water_texture(ctx));
    let mut drew_bg = false;
    if let Some(tex) = jelly_tex_opt.as_ref() {
        let scratch_mtx = JELLYFISH_SCRATCH.get_or_init(|| Mutex::new(Vec::new()));
        if let Ok(mut buf) = scratch_mtx.lock() {
            shade_water_parallel(
                tex,
                &mut buf,
                phase_sec * 0.85,
                0.28,
                [0.44, 0.96, 1.0],
                1.10,
            );
            if let Some(bmp) = ctx.upload_dynamic_pbgra_bitmap(
                rt,
                0xA9A2_1A02,
                tex.w as u32,
                tex.h as u32,
                &buf,
            ) {
                unsafe {
                    rt.DrawBitmap(&bmp, Some(&jar_dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                }
                drew_bg = true;
            }
        }
    }
    let has_bg = if drew_bg {
        true
    } else if let Some(bg) = ctx.decode_bitmap(rt, SLEEP_JELLYFISH_BG_PNG) {
        unsafe {
            rt.DrawBitmap(&bg, Some(&jar_dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        true
    } else {
        false
    };

    // Asymmetric medusa propulsion cycle (~3.8s: quick bell squeeze then graceful float glide)
    let cyc = (phase_sec / 3.8).fract();
    let bell_squeeze = if cyc < 0.34 {
        (cyc / 0.34 * PI).sin()
    } else {
        0.0
    };
    let glide_lift = ((cyc - 0.15) * TAU).cos() * -0.5 + 0.5;
    let dy = (-3.6 * glide_lift + 1.4 * (phase_sec * 0.85).sin()) * (jar_h / 146.0);
    let drift_x = (phase_sec * 0.65).sin() * 1.4 * (w / 86.0);
    let glow_pulse = 0.72 + 0.28 * bell_squeeze + 0.14 * (phase_sec * 1.2).sin();

    // Bioluminescent radial halo centered inside bell
    let cx = w * 0.50 + drift_x;
    let cy = jar_h * (44.0 / 146.0) + dy;
    fill_radial_ellipse(
        rt,
        cx,
        cy + jar_h * 0.04,
        w * 0.42,
        jar_h * 0.26,
        color_rgba(192, 252, 255, 0.22 * glow_pulse),
        color_rgba(116, 232, 238, 0.09 * glow_pulse),
        color_rgba(72, 200, 212, 0.0),
    );

    if has_bg {
        if let Some(jelly) = ctx.decode_bitmap(rt, SLEEP_JELLYFISH_PNG) {
            let mut prev = Matrix3x2::default();
            unsafe {
                rt.GetTransform(&mut prev);
            }
            let pivot_x = w * 0.50;
            let pivot_y = jar_h * (44.0 / 146.0);
            let sx = 1.0 - bell_squeeze * 0.055;
            let sy = 1.0 + bell_squeeze * 0.042;
            let tilt = (phase_sec * 0.72).sin() * 1.3;
            let m = mat_mul(
                mat_translate(-pivot_x, -pivot_y),
                mat_mul(
                    mat_scale(sx, sy),
                    mat_mul(mat_rotate_deg(tilt), mat_translate(pivot_x + drift_x, pivot_y + dy)),
                ),
            );
            unsafe {
                rt.SetTransform(&mat_mul(m, prev));
                rt.DrawBitmap(&jelly, Some(&jar_dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                rt.SetTransform(&prev);
            }
        }
    }

    // Microscopic cyan bioluminescent sparks drifting inside jar
    for &(sx_f, speed, off) in &[(0.34f32, 0.11f32, 0.0f32), (0.58, 0.14, 0.35), (0.46, 0.09, 0.68), (0.68, 0.12, 0.84)] {
        let p = (phase_sec * speed + off).fract();
        let x = w * sx_f + (phase_sec * 1.3 + off * TAU).sin() * 2.5;
        let y = jar_h * (0.86 - p * 0.72);
        let alpha = (p * 4.0).min(1.0) * ((1.0 - p) * 3.0).min(1.0);
        fill_radial_ellipse(
            rt,
            x,
            y,
            2.1,
            2.1,
            color_rgba(218, 255, 255, 0.32 * alpha),
            color_rgba(128, 240, 246, 0.12 * alpha),
            color_rgba(88, 212, 224, 0.0),
        );
    }

    // Cyan bounce glow on walnut wood table beneath jar
    fill_radial_ellipse(
        rt,
        w * 0.50,
        h * 0.905,
        w * 0.44,
        h * 0.065,
        color_rgba(122, 242, 236, 0.14 * glow_pulse),
        color_rgba(84, 214, 212, 0.05 * glow_pulse),
        color_rgba(52, 168, 172, 0.0),
    );
}

/// Sleep Sanctuary Zone 5: Photorealistic sleeping tabby cat ribcage breathing + living CRT moon-cat
/// phosphor glow & power LED (`x: 1016..1362, y: 296..668` of `1376×768`).
/// Zero cartoon `z z Z` glyphs — pure photographic fur motion & optical CRT luminescence!
pub fn draw_sleep_cat_crt_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
) {
    const CANVAS_W: f32 = 346.0;
    const CANVAS_H: f32 = 372.0;
    let k = (w / CANVAS_W).min(h / CANVAS_H);
    let ox = (w - CANVAS_W * k) * 0.5;
    let oy = (h - CANVAS_H * k) * 0.5;

    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }
    let place = mat_mul(mat_scale(k, k), mat_translate(ox, oy));

    // 1. Living breathing ribcage & back of the photorealistic sleeping tabby cat (anchored strictly >= 1.0
    //    along belly contact `by = 112.0` so chin/paws stay calm and zero seam or ghost appears underneath)
    if let Some(cat_torso) = ctx.decode_bitmap(rt, SLEEP_CAT_TORSO_PNG) {
        let u = (phase_sec / 4.6).fract();
        let breath = if u < 0.40 {
            0.5 - 0.5 * (u / 0.40 * PI).cos()
        } else {
            0.5 + 0.5 * ((u - 0.40) / 0.60 * PI).cos()
        };
        let (bx, by) = (228.0f32, 112.0f32);
        let sy = 1.0 + breath * 0.025;
        let sx = 1.0 + breath * 0.005;
        let m = mat_mul(mat_translate(-bx, -by), mat_mul(mat_scale(sx, sy), mat_translate(bx, by)));
        let torso_dst = D2D_RECT_F { left: 0.0, top: 0.0, right: 346.0, bottom: 140.0 };
        unsafe {
            rt.SetTransform(&mat_mul(mat_mul(m, place), prev));
            rt.DrawBitmap(&cat_torso, Some(&torso_dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    // Apply shared placement transform for CRT glass & LED overlays
    unsafe {
        rt.SetTransform(&mat_mul(place, prev));
    }

    // 2. CRT monitor moon-cat optical phosphor glow & faint raster refresh clipped inside glass bezel
    let crt_clip = D2D_RECT_F { left: 56.0, top: 164.0, right: 246.0, bottom: 314.0 };
    unsafe {
        rt.PushAxisAlignedClip(&crt_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    let energy = audio_energy.clamp(0.0, 1.0);
    let moon_pulse = 0.65 + 0.35 * (phase_sec * 1.15).sin();
    let moon_a = 0.11 * moon_pulse + 0.12 * energy;
    fill_radial_ellipse(
        rt,
        151.0,
        247.0,
        78.0,
        58.0,
        color_rgba(174, 255, 224, moon_a),
        color_rgba(104, 232, 182, moon_a * 0.42),
        color_rgba(64, 188, 144, 0.0),
    );
    // Soft optical CRT raster sweep band (no hard horizontal stripe)
    let scan_y = 174.0 + (phase_sec * 0.19).fract() * 130.0;
    fill_radial_ellipse(
        rt,
        151.0,
        scan_y,
        92.0,
        9.0,
        color_rgba(182, 255, 224, 0.028 + energy * 0.032),
        color_rgba(140, 240, 200, 0.010 + energy * 0.012),
        color_rgba(90, 200, 160, 0.0),
    );
    // Upper-left diagonal glass glare shimmer
    fill_radial_ellipse(
        rt,
        90.0,
        194.0,
        42.0,
        22.0,
        color_rgba(246, 255, 248, 0.036),
        color_rgba(220, 245, 234, 0.014),
        color_rgba(190, 224, 212, 0.0),
    );
    unsafe {
        rt.PopAxisAlignedClip();
    }

    // 3. CRT bezel green power LED soft optical bloom (`1262, 646.5` -> `(246.0, 350.5)`)
    let led_a = 0.42 + 0.48 * (0.5 + 0.5 * (phase_sec * 1.35).sin());
    fill_radial_ellipse(
        rt,
        246.0,
        350.5,
        12.0,
        6.0,
        color_rgba(196, 255, 224, 0.56 * led_a),
        color_rgba(116, 242, 184, 0.24 * led_a),
        color_rgba(72, 200, 146, 0.0),
    );

    unsafe {
        rt.SetTransform(&prev);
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
        ctx.draw_text(
            rt,
            glyph,
            RectF::new(r.left, r.top + 1.0, r.right, r.bottom + 1.0),
            sz,
            true,
            color_rgba(0, 0, 0, 0.35 * alpha),
            ALIGN_CENTER,
            false,
        );
        ctx.draw_text(
            rt,
            glyph,
            r,
            sz,
            true,
            color_rgba(166, 232, 255, 0.78 * alpha),
            ALIGN_CENTER,
            false,
        );
    }

    // Gentle breathing mint-green power LED pulse near lower-right CRT bezel
    let led_a = 0.35 + 0.55 * (0.5 + 0.5 * (phase_sec * 1.4).sin());
    let lx = w * 0.78;
    let ly = h * 0.90;
    fill_circle(rt, lx, ly, 5.5, color_rgba(124, 232, 181, 0.22 * led_a));
    fill_circle(rt, lx, ly, 2.2, color_rgba(148, 255, 208, 0.92 * led_a));
}

// =============================================================================
// Sunlit Vintage CRT Desk (1024×571) — 5 Photorealistic Object-Aligned Animations
// =============================================================================

/// Zone 1: Visible warm morning sunbeams streaming from upper-left window + drifting golden bokeh dust motes.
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

/// Zone 2: Center CRT bezel warm-red power LED, drive activity blink & illuminated power switch bloom.
pub fn draw_desk_crt_leds_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
) {
    let pulse = 0.42 + 0.48 * (0.5 + 0.5 * (phase_sec * 2.2).sin()) + 0.10 * audio_energy.clamp(0.0, 1.0);
    // Upper-right red CRT indicator slit (`screen 0.627, 0.483`)
    ctx.fill_radial_ellipse(
        rt,
        w * 0.730,
        h * 0.098,
        w * 0.20,
        h * 0.056,
        color_rgba(255, 138, 98, 0.92 * pulse),
        color_rgba(244, 62, 40, 0.42 * pulse),
        color_rgba(200, 32, 20, 0.0),
    );
    fill_rounded_rect(
        rt,
        RectF::new(w * 0.695, h * 0.091, w * 0.765, h * 0.105),
        1.5,
        color_rgba(255, 210, 180, 0.85 * pulse),
    );

    // Bottom-right illuminated red power switch (`screen 0.586, 0.710`)
    let btn_p = 0.52 + 0.44 * (0.5 + 0.5 * (phase_sec * 1.45 + 1.1).sin());
    ctx.fill_radial_ellipse(
        rt,
        w * 0.247,
        h * 0.895,
        w * 0.18,
        h * 0.060,
        color_rgba(255, 162, 118, 0.76 * btn_p),
        color_rgba(236, 76, 48, 0.30 * btn_p),
        color_rgba(180, 36, 22, 0.0),
    );

    // Subtle organic floppy/disk-activity amber blink on adjacent green/amber bezel LED
    let disk_blink = ((phase_sec * 3.7).sin() * (phase_sec * 7.3).cos()).max(0.0).powf(2.2);
    if disk_blink > 0.08 {
        ctx.fill_radial_ellipse(
            rt,
            w * 0.445,
            h * 0.895,
            w * 0.11,
            h * 0.042,
            color_rgba(156, 248, 168, 0.72 * disk_blink),
            color_rgba(88, 216, 112, 0.24 * disk_blink),
            color_rgba(40, 140, 68, 0.0),
        );
    }
}

/// Zone 3: Right retro audio/synth deck live green phosphor segmented VU equalizer & animated cassette readout.
pub fn draw_desk_audio_deck_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
    audio_energy: f32,
    fft_bands: &[f32; 12],
) {
    let energy = audio_energy.clamp(0.0, 1.0);
    // 1. Mask the static painted green meter window cleanly with a recessed dark LCD cavity
    let bar_l = w * 0.296;
    let bar_r = w * 0.742;
    let bar_t = h * 0.258;
    let bar_b = h * 0.330;
    fill_rounded_rect(
        rt,
        RectF::new(bar_l - 2.0, bar_t - 1.5, bar_r + 2.0, bar_b + 1.5),
        2.0,
        color_rgba(12, 20, 14, 0.90),
    );

    // 14 crisp vintage segmented LED/VFD equalizer bars reacting dynamically to WASAPI FFT + lively ambient wave
    let segs = 14usize;
    let seg_w = ((bar_r - bar_l) / segs as f32).max(2.0);
    let full_h = (bar_b - bar_t).max(4.0);
    for i in 0..segs {
        let fi = i as f32;
        let band = fft_bands[(i * 12 / segs).min(11)].clamp(0.0, 1.0);
        let wave1 = (phase_sec * 3.4 - fi * 0.52).sin() * 0.5 + 0.5;
        let wave2 = (phase_sec * 2.1 + fi * 0.87).cos() * 0.5 + 0.5;
        let ambient = 0.20 + 0.52 * wave1 * (0.45 + 0.55 * wave2);
        let level = (ambient * (1.0 - energy * 0.35) + band * 0.95 + energy * 0.28).clamp(0.14, 1.0);

        let sx = bar_l + fi * seg_w + 1.0;
        let sw = (seg_w - 2.0).max(1.8);
        let sh = full_h * level;
        // Draw dim unlit LED track + vibrant phosphor lime bar + warm amber peak tip
        fill_rounded_rect(rt, RectF::new(sx, bar_t, sx + sw, bar_b), 0.8, color_rgba(68, 128, 72, 0.20));
        let bar_col = if level > 0.82 {
            color_rgba(246, 202, 98, 0.94)
        } else {
            color_rgba(148, 250, 134, 0.92)
        };
        fill_rounded_rect(rt, RectF::new(sx, bar_b - sh, sx + sw, bar_b), 0.9, bar_col);
    }
    ctx.fill_radial_ellipse(
        rt,
        (bar_l + bar_r) * 0.5,
        (bar_t + bar_b) * 0.5,
        (bar_r - bar_l) * 0.56,
        (bar_b - bar_t) * 1.65,
        color_rgba(142, 248, 132, 0.22 + 0.14 * energy),
        color_rgba(84, 198, 88, 0.08),
        color_rgba(40, 120, 48, 0.0),
    );

    // 2. Clearly pulsing warm red/amber power LEDs on upper deck & wall box
    for &(lx_f, ly_f, off, spd) in &[
        (0.132f32, 0.290f32, 0.0f32, 2.3f32),
        (0.658, 0.522, 1.6, 1.8),
        (0.921, 0.058, 3.1, 2.7),
    ] {
        let p = 0.38 + 0.62 * (0.5 + 0.5 * (phase_sec * spd + off).sin());
        ctx.fill_radial_ellipse(
            rt,
            w * lx_f,
            h * ly_f,
            w * 0.058,
            w * 0.058,
            color_rgba(255, 178, 114, 0.88 * p),
            color_rgba(240, 82, 42, 0.36 * p),
            color_rgba(180, 34, 18, 0.0),
        );
    }

    // 3. Lower cassette/receiver cyan digital readout with live sweeping level meter
    let dl = w * 0.318;
    let dr = w * 0.726;
    let dt = h * 0.818;
    let db = h * 0.876;
    fill_rounded_rect(rt, RectF::new(dl, dt, dr, db), 1.5, color_rgba(12, 18, 26, 0.76));
    let sweep = 0.5 + 0.5 * (phase_sec * 1.9).sin();
    let active_w = (dr - dl - 6.0) * (0.35 + 0.55 * sweep + 0.10 * energy).clamp(0.15, 1.0);
    fill_rounded_rect(
        rt,
        RectF::new(dl + 3.0, dt + 3.0, dl + 3.0 + active_w, db - 3.0),
        1.2,
        color_rgba(118, 214, 255, 0.62),
    );
    ctx.fill_radial_ellipse(
        rt,
        (dl + dr) * 0.5,
        (dt + db) * 0.5,
        (dr - dl) * 0.55,
        (db - dt) * 1.5,
        color_rgba(116, 206, 255, 0.24),
        color_rgba(74, 162, 232, 0.09),
        color_rgba(32, 92, 168, 0.0),
    );
}

/// Zone 4: Clearly visible curling photographic hot-coffee steam wisps rising from the ceramic mug.
pub fn draw_desk_coffee_steam_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    // 20 overlapping soft volumetric puffs rising briskly from mug rim (`0.44, 0.94`) & curling upward
    const WISPS: [(f32, f32, f32, f32); 20] = [
        (0.00, 0.28, 1.05, 0.0),
        (0.05, 0.25, 0.90, 0.6),
        (0.10, 0.31, 1.15, 1.2),
        (0.15, 0.27, 0.95, 1.8),
        (0.20, 0.30, 1.10, 2.4),
        (0.25, 0.24, 0.88, 3.0),
        (0.30, 0.29, 1.18, 3.6),
        (0.35, 0.26, 0.96, 4.2),
        (0.40, 0.32, 1.12, 4.8),
        (0.45, 0.25, 0.92, 5.4),
        (0.50, 0.28, 1.08, 0.3),
        (0.55, 0.31, 0.98, 1.5),
        (0.60, 0.26, 1.14, 2.7),
        (0.65, 0.29, 0.90, 3.9),
        (0.70, 0.27, 1.06, 5.1),
        (0.75, 0.33, 1.16, 0.9),
        (0.80, 0.25, 0.94, 2.1),
        (0.85, 0.30, 1.04, 3.3),
        (0.90, 0.26, 0.96, 4.5),
        (0.95, 0.29, 1.10, 5.7),
    ];
    for &(off, speed, size_mul, sway_ph) in &WISPS {
        let p = (phase_sec * speed + off).fract();
        let y = h * (0.94 - p * 0.88);
        let curl = (p * TAU * 1.25 - phase_sec * 1.55 + sway_ph).sin() * (w * (0.08 + 0.22 * p));
        let x = w * 0.44 + curl;
        let alpha = (p * 5.0).min(1.0) * ((1.0 - p).powf(1.20)) * 0.38;
        if alpha <= 0.01 {
            continue;
        }
        let rx = w * (0.10 + p * 0.20) * size_mul;
        let ry = h * (0.055 + p * 0.10) * size_mul;
        ctx.fill_radial_ellipse(
            rt,
            x,
            y,
            rx,
            ry,
            color_rgba(252, 246, 236, alpha),
            color_rgba(232, 224, 214, alpha * 0.46),
            color_rgba(205, 198, 190, 0.0),
        );
    }
}

/// Zone 5: Photorealistic sleeping orange-and-white tabby cat breathing clearly & peacefully (`retro-desk-cat.png`).
pub fn draw_desk_cat_sleep_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    let Some(cat) = ctx.decode_bitmap(rt, RETRO_DESK_CAT_PNG) else {
        return;
    };
    // Natural 3.6-second deep sleep breath with noticeable chest/flank rise (`+4.6%` vertical expansion)
    let breath = 0.5 - 0.5 * (phase_sec * (TAU / 3.6)).cos();
    let sy = 1.0 + breath * 0.046;
    let sx = 1.0 + breath * 0.018;
    let dy = -breath * (h * 0.022);

    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }
    let pivot_x = w * 0.56;
    let pivot_y = h * 0.84;
    let m = mat_mul(
        mat_translate(-pivot_x, -pivot_y),
        mat_mul(mat_scale(sx, sy), mat_translate(pivot_x, pivot_y + dy)),
    );
    let dst = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: w,
        bottom: h,
    };
    unsafe {
        rt.SetTransform(&mat_mul(m, prev));
        rt.DrawBitmap(&cat, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        rt.SetTransform(&prev);
    }

    // Soft warm sunlight rim shimmer gently lifting along the sleeping cat's back on inhale
    ctx.fill_radial_ellipse(
        rt,
        w * 0.62,
        h * 0.34 + dy,
        w * 0.24,
        h * 0.14,
        color_rgba(255, 224, 168, 0.14 * breath),
        color_rgba(244, 184, 112, 0.05 * breath),
        color_rgba(220, 150, 80, 0.0),
    );
}

/// Subtle warm lamp glow under the green desk lamp + cute Soot Sprite (`Susuwatari`)
/// periodic blink & red-star twinkle (`x: 84..100%, y: 17..51%`).
pub fn draw_lofi_lamp_glow_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    let pulse = 0.72 + 0.28 * (phase_sec * 1.15).sin();
    // Warm amber-sage light cone radiating from under the green desk lamp shade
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

    // Cute red-star twinkle held by the Soot Sprite (`x ~ 97.6%, y ~ 37.2%`)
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

    // Soot Sprite gentle eye blink every 4.2s (`x ~ 97.6%, y ~ 43.2%`)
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

/// Draw Living Sleeping Black Cat #1 (under the center monitor, `x: 28.0..44.0%, y: 46.8..62.8%`):
/// feathered HD sprite with organic chest breathing, inhale rim shimmer, and floating sleepy `z z z`.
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
    let dst = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: w,
        bottom: h,
    };
    unsafe {
        rt.SetTransform(&mat_mul(m, prev));
        rt.DrawBitmap(&cat, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        rt.SetTransform(&prev);
    }

    // Subtle soft sage rim shimmer rising along the sleeping cat's back on inhale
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

    // Floating hand-inked sleepy "z" bubbles drifting gently upward from the cat's head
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

/// Draw Living Sleeping Black Cat #2 (on the right shelf under the green lamp, `x: 78.5..95.7%, y: 35.8..52.3%`):
/// independent out-of-phase organic breathing + warm green-lamp highlight shimmer.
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
    let dst = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: w,
        bottom: h,
    };
    unsafe {
        rt.SetTransform(&mat_mul(m, prev));
        rt.DrawBitmap(&cat, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        rt.SetTransform(&prev);
    }

    // Warm golden-amber lamp sheen breathing softly on Cat #2's back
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

    // Soft floating "z" near Cat #2's head (left side of this cat)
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

/// Draw Left Sunset Blinds Dust Motes + Live Ticking Analog Alarm Clock (`x: 0..22%, y: 0..52%`).
pub fn draw_lofi_blinds_and_clock_anim(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    phase_sec: f32,
) {
    draw_desk_sunbeam_dust_anim(rt, ctx, w, h, phase_sec);

    // Live ticking second hand on the pink alarm clock beside Psyduck & Mew (`x ~ 7.5%, y ~ 41.1%`)
    let cx = w * 0.341;
    let cy = h * 0.790;
    let rad = (h * 0.048).clamp(11.0, 28.0);
    let sec_step = phase_sec.floor();
    let frac = (phase_sec - sec_step).clamp(0.0, 1.0);
    // Crisp quartz tick impulse during first 0.12s of each second
    let tick_ease = (frac / 0.12).clamp(0.0, 1.0);
    let angle = ((sec_step + tick_ease * tick_ease * (3.0 - 2.0 * tick_ease)) / 60.0) * TAU - PI * 0.5;
    let tip_x = cx + angle.cos() * rad;
    let tip_y = cy + angle.sin() * rad;
    draw_line(
        rt,
        cx,
        cy,
        tip_x,
        tip_y,
        1.25,
        color_rgba(216, 78, 42, 0.88),
        Some(&ctx.round_stroke),
    );
    fill_circle(rt, cx, cy, 1.8, color_rgba(32, 24, 20, 0.92));
}

/// Draw Audio-Reactive Mechanical Keyboard Lo-Fi Glow Wave (`x: 16.2..40.7%, y: 68.8..80.0%`).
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

    // 10 subtle glowing keycap zones across the angled keyboard reacting to audio or calm idle wave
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
