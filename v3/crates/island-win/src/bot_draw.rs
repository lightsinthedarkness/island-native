use crate::d2d::{
    color_rgba, draw_line, fill_circle, fill_ellipse, fill_rounded_rect, mat_mul, mat_rotate_deg,
    mat_scale, mat_translate, D2dContext,
};
use island_core::bot::{compute_expression, BotExpression, BotRenderState};
use island_core::geometry::RectF;
use island_core::settings::BotMascotStyle;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Foundation::Numerics::Matrix3x2;

#[derive(Clone, Copy)]
struct BotColors {
    light: D2D1_COLOR_F,
    base: D2D1_COLOR_F,
    shadow: D2D1_COLOR_F,
    blush: D2D1_COLOR_F,
}

fn palette_for(ch: BotMascotStyle) -> BotColors {
    match ch {
        BotMascotStyle::MintExplorer => BotColors {
            light: color_rgba(225, 253, 246, 1.0),
            base: color_rgba(172, 236, 224, 1.0),
            shadow: color_rgba(122, 206, 194, 1.0),
            blush: color_rgba(251, 168, 190, 0.52),
        },
        BotMascotStyle::PeachWizard => BotColors {
            light: color_rgba(255, 232, 236, 1.0),
            base: color_rgba(253, 198, 208, 1.0),
            shadow: color_rgba(235, 148, 168, 1.0),
            blush: color_rgba(244, 114, 152, 0.56),
        },
        BotMascotStyle::SkyStarGlasses => BotColors {
            light: color_rgba(219, 235, 255, 1.0),
            base: color_rgba(168, 202, 254, 1.0),
            shadow: color_rgba(118, 158, 242, 1.0),
            blush: color_rgba(244, 156, 198, 0.52),
        },
        BotMascotStyle::ButterGoggles => BotColors {
            light: color_rgba(255, 249, 214, 1.0),
            base: color_rgba(253, 231, 158, 1.0),
            shadow: color_rgba(235, 194, 102, 1.0),
            blush: color_rgba(251, 146, 136, 0.52),
        },
        BotMascotStyle::LilacBeanie => BotColors {
            light: color_rgba(226, 214, 255, 1.0),
            base: color_rgba(190, 170, 250, 1.0),
            shadow: color_rgba(145, 120, 228, 1.0),
            blush: color_rgba(249, 158, 198, 0.55),
        },
        _ => BotColors {
            light: color_rgba(234, 224, 255, 1.0),
            base: color_rgba(200, 182, 254, 1.0),
            shadow: color_rgba(156, 134, 238, 1.0),
            blush: color_rgba(248, 162, 206, 0.55),
        },
    }
}

/// Draw the 3D pastel chibi companion bot at `(cx, cy)` using pure Direct2D primitives.
pub fn draw_pastel_bot(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    cx: f32,
    cy: f32,
    scale: f32,
    state: BotRenderState,
) {
    let ch = if state.resolved_character == BotMascotStyle::AutoSquad {
        BotMascotStyle::LavenderMusic
    } else {
        state.resolved_character
    };
    let pal = palette_for(ch);
    let expr = compute_expression(state);

    let energy = if state.is_music_playing && !state.is_sleeping {
        state.audio_energy.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let breathe = if state.is_sleeping {
        (state.time_sec * 1.3).sin()
    } else {
        (state.time_sec * 3.0).sin()
    };
    let hop = if state.is_celebrating {
        (state.time_sec * 12.0).sin().abs() * 3.2
    } else if state.is_happy {
        (state.time_sec * 9.5).sin().abs() * 2.2
    } else {
        0.0
    };
    let dy = if state.is_sleeping {
        0.8 - breathe * 0.45
    } else {
        -breathe * 0.85 - energy * 2.0 - hop
    };
    let sy = if state.is_sleeping {
        0.94 + breathe * 0.025
    } else {
        1.0 + breathe * 0.032 + energy * 0.08 + if state.is_happy || state.is_celebrating { 0.06 } else { 0.0 }
    };
    let sx = 1.0 / sy.sqrt();
    let deg = if state.is_sleeping {
        6.5 + (state.time_sec * 1.2).sin() * 2.0
    } else {
        state.look_x * 4.5 + (state.time_sec * 2.1).sin() * 2.2
    };

    let mut prev = Matrix3x2::default();
    unsafe {
        rt.GetTransform(&mut prev);
    }
    let local = mat_mul(
        mat_rotate_deg(deg),
        mat_mul(mat_scale(scale * sx, scale * sy), mat_translate(cx, cy + dy * scale)),
    );
    let combined = mat_mul(local, prev);
    unsafe {
        rt.SetTransform(&combined);
    }

    // Contact shadow
    fill_ellipse(rt, 0.0, 10.4, 8.2, 2.0, color_rgba(0, 0, 0, 0.25));

    // Pearl antenna
    let ant_deg = if state.is_sleeping {
        18.0 + (state.time_sec * 1.3).sin() * 4.0
    } else {
        -state.look_x * 8.0 + (state.time_sec * 3.6).sin() * 6.5
    };
    draw_antenna(rt, ctx, ch, ant_deg, combined);

    // Headphones band behind body for LavenderMusic
    if ch == BotMascotStyle::LavenderMusic {
        draw_arc_stroke(
            rt,
            ctx,
            -10.2,
            -1.2,
            10.2,
            -1.2,
            10.3,
            9.2,
            2.3,
            color_rgba(248, 245, 240, 1.0),
        );
    }

    // Hands
    let wave = if state.is_waving || state.is_happy {
        (state.time_sec * 14.0).sin() * 2.4
    } else {
        (state.time_sec * 3.0).sin() * 0.5
    };
    fill_ellipse(rt, -9.6, 2.5 + wave * 0.35, 2.5, 2.1, pal.base);
    fill_ellipse(
        rt,
        9.6,
        (if state.is_happy || state.is_waving { -0.6 } else { 2.5 }) - wave,
        2.5,
        2.1,
        pal.base,
    );

    // 3D Clay body with radial gradient
    draw_clay_body(rt, ch, pal);

    // Character accessories
    match ch {
        BotMascotStyle::LavenderMusic => {
            fill_rounded_rect(rt, RectF::new(-11.4, -4.2, -7.8, 2.2), 1.8, color_rgba(250, 247, 242, 1.0));
            fill_rounded_rect(rt, RectF::new(-10.7, -3.2, -8.5, 1.2), 1.1, color_rgba(214, 206, 224, 1.0));
            fill_rounded_rect(rt, RectF::new(7.8, -4.2, 11.4, 2.2), 1.8, color_rgba(250, 247, 242, 1.0));
            fill_rounded_rect(rt, RectF::new(8.5, -3.2, 10.7, 1.2), 1.1, color_rgba(214, 206, 224, 1.0));
        }
        BotMascotStyle::MintExplorer => {
            fill_rounded_rect(rt, RectF::new(-8.2, -10.8, 8.2, -4.2), 3.6, color_rgba(238, 228, 210, 1.0));
            fill_ellipse(rt, 0.0, -4.8, 10.6, 2.7, color_rgba(246, 238, 224, 1.0));
        }
        BotMascotStyle::PeachWizard => {
            draw_wizard_hat(rt, ctx);
        }
        BotMascotStyle::ButterGoggles => {
            draw_line(rt, -8.8, -5.0, 8.8, -5.0, 2.0, color_rgba(235, 224, 206, 1.0), Some(&ctx.round_stroke));
            fill_rounded_rect(rt, RectF::new(-7.6, -7.8, -0.8, -3.0), 2.2, color_rgba(252, 248, 242, 1.0));
            fill_rounded_rect(rt, RectF::new(0.8, -7.8, 7.6, -3.0), 2.2, color_rgba(252, 248, 242, 1.0));
            fill_rounded_rect(rt, RectF::new(-6.5, -6.9, -1.9, -3.9), 1.5, color_rgba(156, 198, 245, 1.0));
            fill_rounded_rect(rt, RectF::new(1.9, -6.9, 6.5, -3.9), 1.5, color_rgba(156, 198, 245, 1.0));
        }
        BotMascotStyle::LilacBeanie => {
            fill_ellipse(rt, 0.0, -5.6, 9.4, 5.4, color_rgba(196, 178, 252, 1.0));
            fill_rounded_rect(rt, RectF::new(-10.0, -5.6, 10.0, -1.6), 2.0, color_rgba(212, 196, 255, 1.0));
            fill_rounded_rect(rt, RectF::new(2.4, -5.1, 6.4, -2.1), 0.8, color_rgba(255, 255, 255, 1.0));
            fill_circle(rt, 4.4, -3.6, 0.9, color_rgba(138, 114, 224, 1.0));
        }
        _ => {}
    }

    // Face
    let lx = if state.is_sleeping { 0.0 } else { state.look_x };
    let ly = if state.is_sleeping { 0.25 } else { state.look_y };
    draw_face(rt, ctx, pal, expr, lx, ly);

    if ch == BotMascotStyle::SkyStarGlasses {
        let gx = lx.clamp(-1.0, 1.0) * 1.4;
        let gy = ly.clamp(-1.0, 1.0) * 0.9;
        draw_star(rt, ctx, -3.5 + gx, 0.7 + gy, 3.6, color_rgba(255, 255, 255, 0.95), false);
        draw_star(rt, ctx, 3.5 + gx, 0.7 + gy, 3.6, color_rgba(255, 255, 255, 0.95), false);
        draw_line(rt, -0.7 + gx, 0.5 + gy, 0.7 + gx, 0.5 + gy, 1.2, color_rgba(255, 255, 255, 0.95), Some(&ctx.round_stroke));
    }

    match expr {
        BotExpression::Sleepy => draw_sleepy_zzz(rt, ctx, state.time_sec),
        BotExpression::Celebrating => draw_confetti(rt, ctx, state.time_sec),
        _ => {}
    }

    unsafe {
        rt.SetTransform(&prev);
    }
}

fn draw_clay_body(rt: &ID2D1RenderTarget, ch: BotMascotStyle, c: BotColors) {
    let rx = if ch == BotMascotStyle::SkyStarGlasses { 8.8 } else { 9.0 };
    let ry = if ch == BotMascotStyle::LavenderMusic { 9.4 } else { 8.6 };
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: -9.2,
            top: -8.8,
            right: 9.2,
            bottom: 9.8,
        },
        radiusX: rx,
        radiusY: ry,
    };
    unsafe {
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: c.light },
            D2D1_GRADIENT_STOP { position: 0.56, color: c.base },
            D2D1_GRADIENT_STOP { position: 1.0, color: c.shadow },
        ];
        if let Ok(coll) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: -3.4, y: -4.6 },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: 17.5,
                radiusY: 17.5,
            };
            if let Ok(brush) = rt.CreateRadialGradientBrush(&props, None, &coll) {
                rt.FillRoundedRectangle(&rr, &brush);
            }
        }
    }
    // Soft glossy specular highlight
    fill_ellipse(rt, -3.4, -4.8, 2.5, 1.25, color_rgba(255, 255, 255, 0.45));
    crate::d2d::stroke_rounded_rect(
        rt,
        RectF::new(-9.2, -8.8, 9.2, 9.8),
        rx,
        0.7,
        color_rgba(255, 255, 255, 0.28),
    );
}

fn draw_antenna(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    ch: BotMascotStyle,
    angle_deg: f32,
    parent: Matrix3x2,
) {
    let dy = if matches!(ch, BotMascotStyle::PeachWizard | BotMascotStyle::LilacBeanie) {
        -8.5
    } else {
        -7.5
    };
    let len = if ch == BotMascotStyle::PeachWizard { 7.2 } else { 6.0 };
    let dx = if ch == BotMascotStyle::PeachWizard { 2.5 } else { 0.0 };
    let local = mat_mul(mat_rotate_deg(angle_deg), mat_translate(dx, dy));
    let m = mat_mul(local, parent);
    unsafe {
        rt.SetTransform(&m);
    }
    draw_line(
        rt,
        0.0,
        1.5,
        0.0,
        -len,
        2.0,
        color_rgba(186, 168, 244, 1.0),
        Some(&ctx.round_stroke),
    );
    let tip_y = -len - 1.5;
    fill_circle(rt, 0.0, tip_y, 3.1, color_rgba(216, 186, 255, 1.0));
    fill_circle(rt, -0.8, tip_y - 0.8, 1.4, color_rgba(255, 255, 255, 0.85));
    unsafe {
        rt.SetTransform(&parent);
    }
}

fn draw_face(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    c: BotColors,
    expr: BotExpression,
    look_x: f32,
    look_y: f32,
) {
    let ox = look_x.clamp(-1.0, 1.0) * 1.6;
    let oy = look_y.clamp(-1.0, 1.0) * 1.1;
    fill_ellipse(rt, -5.4 + ox * 0.6, 3.0 + oy * 0.5, 1.8, 1.05, c.blush);
    fill_ellipse(rt, 5.4 + ox * 0.6, 3.0 + oy * 0.5, 1.8, 1.05, c.blush);

    let ink = color_rgba(22, 20, 36, 1.0);
    let white = color_rgba(255, 255, 255, 1.0);
    let lx = -3.1 + ox;
    let rx = 3.1 + ox;
    let ey = 0.6 + oy;

    match expr {
        BotExpression::Happy | BotExpression::Celebrating => {
            draw_arc_stroke(rt, ctx, lx - 1.8, ey + 0.5, lx + 1.8, ey + 0.5, 1.9, 1.8, 1.5, ink);
            draw_arc_stroke(rt, ctx, rx - 1.8, ey + 0.5, rx + 1.8, ey + 0.5, 1.9, 1.8, 1.5, ink);
        }
        BotExpression::Sleepy => {
            draw_line(rt, lx - 1.7, ey + 0.6, lx + 1.7, ey + 0.6, 1.4, ink, Some(&ctx.round_stroke));
            draw_line(rt, rx - 1.7, ey + 0.6, rx + 1.7, ey + 0.6, 1.4, ink, Some(&ctx.round_stroke));
        }
        BotExpression::Blink => {
            draw_line(rt, lx - 1.7, ey + 0.4, lx + 1.7, ey + 0.4, 1.5, ink, Some(&ctx.round_stroke));
            draw_line(rt, rx - 1.7, ey + 0.4, rx + 1.7, ey + 0.4, 1.5, ink, Some(&ctx.round_stroke));
        }
        BotExpression::Wink => {
            fill_ellipse(rt, lx, ey, 1.55, 2.35, ink);
            fill_circle(rt, lx - 0.5, ey - 0.85, 0.58, white);
            draw_arc_stroke(rt, ctx, rx - 1.8, ey + 0.5, rx + 1.8, ey + 0.5, 1.9, 1.7, 1.5, ink);
        }
        BotExpression::Normal => {
            fill_ellipse(rt, lx, ey, 1.55, 2.35, ink);
            fill_circle(rt, lx - 0.5, ey - 0.85, 0.58, white);
            fill_ellipse(rt, rx, ey, 1.55, 2.35, ink);
            fill_circle(rt, rx - 0.5, ey - 0.85, 0.58, white);
        }
    }

    // Mouth
    if expr == BotExpression::Sleepy {
        fill_circle(rt, ox, 3.6 + oy, 0.85, ink);
    } else {
        let mw = if matches!(expr, BotExpression::Happy | BotExpression::Celebrating) {
            2.1
        } else {
            1.4
        };
        draw_smile_arc(rt, ctx, ox - mw, 3.2 + oy, ox + mw, 3.2 + oy, mw, 1.25, ink);
    }
}

fn draw_arc_stroke(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    rx: f32,
    ry: f32,
    width: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let Ok(geo) = ctx.d2d_factory.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = geo.Open() else {
            return;
        };
        sink.BeginFigure(D2D_POINT_2F { x: x1, y: y1 }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: D2D_POINT_2F { x: x2, y: y2 },
            size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
                width: rx,
                height: ry,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        let _ = sink.Close();
        if let Some(brush) = crate::d2d::solid_brush(rt, color) {
            rt.DrawGeometry(&geo, &brush, width, &ctx.round_stroke);
        }
    }
}

fn draw_smile_arc(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    r: f32,
    width: f32,
    color: D2D1_COLOR_F,
) {
    // Draw downward-curving smile using counter-clockwise arc
    unsafe {
        let Ok(geo) = ctx.d2d_factory.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = geo.Open() else {
            return;
        };
        sink.BeginFigure(D2D_POINT_2F { x: x1, y: y1 }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: D2D_POINT_2F { x: x2, y: y2 },
            size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
                width: r * 1.2,
                height: r * 1.1,
            },
            rotationAngle: 0.0,
            sweepDirection: windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        let _ = sink.Close();
        if let Some(brush) = crate::d2d::solid_brush(rt, color) {
            rt.DrawGeometry(&geo, &brush, width, &ctx.round_stroke);
        }
    }
}

fn draw_wizard_hat(rt: &ID2D1RenderTarget, ctx: &D2dContext) {
    unsafe {
        if let Ok(geo) = ctx.d2d_factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(D2D_POINT_2F { x: -9.2, y: -5.2 }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(D2D_POINT_2F { x: -8.0, y: -13.4 });
                sink.AddLine(D2D_POINT_2F { x: 4.2, y: -6.4 });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                if let Some(brush) = crate::d2d::solid_brush(rt, color_rgba(252, 244, 232, 1.0)) {
                    rt.FillGeometry(&geo, &brush, None);
                }
            }
        }
    }
    fill_rounded_rect(rt, RectF::new(-9.6, -7.2, 5.6, -4.4), 1.4, color_rgba(240, 228, 212, 1.0));
    draw_star(rt, ctx, -3.2, -8.8, 2.1, color_rgba(245, 186, 65, 1.0), true);
}

fn draw_star(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    cx: f32,
    cy: f32,
    r: f32,
    color: D2D1_COLOR_F,
    filled: bool,
) {
    let inner = r * if filled { 0.48 } else { 0.62 };
    unsafe {
        let Ok(geo) = ctx.d2d_factory.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = geo.Open() else {
            return;
        };
        for i in 0..10 {
            let rad = if i % 2 == 0 { r } else { inner };
            let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
            let pt = D2D_POINT_2F {
                x: cx + ang.cos() * rad,
                y: cy + ang.sin() * rad,
            };
            if i == 0 {
                sink.BeginFigure(
                    pt,
                    if filled {
                        D2D1_FIGURE_BEGIN_FILLED
                    } else {
                        D2D1_FIGURE_BEGIN_HOLLOW
                    },
                );
            } else {
                sink.AddLine(pt);
            }
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        if let Some(brush) = crate::d2d::solid_brush(rt, color) {
            if filled {
                rt.FillGeometry(&geo, &brush, None);
            } else {
                rt.DrawGeometry(&geo, &brush, 1.25, &ctx.round_stroke);
            }
        }
    }
}

fn draw_sleepy_zzz(rt: &ID2D1RenderTarget, ctx: &D2dContext, time_sec: f32) {
    let p1 = (time_sec * 0.55) % 1.0;
    let p2 = (time_sec * 0.55 + 0.5) % 1.0;
    for &(x, y, sz, p) in &[
        (8.2 + p1 * 3.2, -5.5 - p1 * 7.0, 3.2 + p1 * 1.4, p1),
        (9.8 + p2 * 3.5, -7.2 - p2 * 7.5, 3.8 + p2 * 1.8, p2),
    ] {
        let alpha = (0.86 * (1.0 - p)).clamp(0.0, 1.0);
        if alpha < 0.06 {
            continue;
        }
        let h = sz * 0.55;
        let col = color_rgba(196, 181, 253, alpha);
        draw_line(rt, x - h, y - h, x + h, y - h, 1.05, col, Some(&ctx.round_stroke));
        draw_line(rt, x + h, y - h, x - h, y + h, 1.05, col, Some(&ctx.round_stroke));
        draw_line(rt, x - h, y + h, x + h, y + h, 1.05, col, Some(&ctx.round_stroke));
    }
}

fn draw_confetti(rt: &ID2D1RenderTarget, ctx: &D2dContext, time_sec: f32) {
    let colors = [
        (250, 204, 21),
        (52, 211, 153),
        (244, 114, 182),
        (96, 165, 250),
    ];
    for i in 0..6 {
        let p = (time_sec * 1.6 + i as f32 * 0.17) % 1.0;
        let ang = -std::f32::consts::PI * 0.85 + i as f32 * 0.44;
        let dist = 9.5 + p * 6.5;
        let x = ang.cos() * dist;
        let y = -3.0 + ang.sin() * dist;
        let (r, g, b) = colors[i % colors.len()];
        let col = color_rgba(r, g, b, (0.94 * (1.0 - p * 0.75)).clamp(0.0, 1.0));
        if i % 2 == 0 {
            draw_star(rt, ctx, x, y, 1.9, col, true);
        } else {
            fill_circle(rt, x, y, 1.15, col);
        }
    }
}
