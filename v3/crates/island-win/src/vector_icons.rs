//! Zero-dependency 24×24 vector icon geometry & Direct2D renderer inspired by `cpui-icons`.
//! Eliminates system font dependency (`Segoe Fluent Icons` / missing glyph boxes) across all DPIs.

use crate::d2d::{draw_line, stroke_ellipse, D2dContext};
use island_core::geometry::RectF;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

/// 24×24 unit grid matching `cpui-icons`.
pub const ICON_GRID: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconShape {
    Line {
        from: (f32, f32),
        to: (f32, f32),
    },
    Circle {
        center: (f32, f32),
        radius: f32,
    },
    /// Circular arc from `start_deg` to `end_deg` clockwise from +X axis.
    Arc {
        center: (f32, f32),
        radius: f32,
        start_deg: f32,
        end_deg: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorIcon {
    Refresh,
    ChevronUp,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    AppGrid,
    FileText,
    Folder,
    Eye,
    EyeOff,
    Search,
    Pin,
    Play,
    Pause,
    Music,
    Sparkles,
}

impl VectorIcon {
    pub fn shapes(self) -> &'static [IconShape] {
        use IconShape::*;
        match self {
            Self::Refresh => &[
                Arc { center: (12.0, 12.0), radius: 7.5, start_deg: -140.0, end_deg: 140.0 },
                Line { from: (18.2, 5.2), to: (19.6, 9.2) },
                Line { from: (19.6, 9.2), to: (15.4, 9.6) },
            ],
            Self::ChevronUp => &[
                Line { from: (6.0, 15.0), to: (12.0, 9.0) },
                Line { from: (12.0, 9.0), to: (18.0, 15.0) },
            ],
            Self::ChevronDown => &[
                Line { from: (6.0, 9.0), to: (12.0, 15.0) },
                Line { from: (12.0, 15.0), to: (18.0, 9.0) },
            ],
            Self::ChevronLeft => &[
                Line { from: (15.0, 6.0), to: (9.0, 12.0) },
                Line { from: (9.0, 12.0), to: (15.0, 18.0) },
            ],
            Self::ChevronRight => &[
                Line { from: (9.0, 6.0), to: (15.0, 12.0) },
                Line { from: (15.0, 12.0), to: (9.0, 18.0) },
            ],
            Self::AppGrid => &[
                // 2x2 rounded-tile grid icon
                Line { from: (4.0, 4.0), to: (10.0, 4.0) },
                Line { from: (10.0, 4.0), to: (10.0, 10.0) },
                Line { from: (10.0, 10.0), to: (4.0, 10.0) },
                Line { from: (4.0, 10.0), to: (4.0, 4.0) },
                Line { from: (14.0, 4.0), to: (20.0, 4.0) },
                Line { from: (20.0, 4.0), to: (20.0, 10.0) },
                Line { from: (20.0, 10.0), to: (14.0, 10.0) },
                Line { from: (14.0, 10.0), to: (14.0, 4.0) },
                Line { from: (4.0, 14.0), to: (10.0, 14.0) },
                Line { from: (10.0, 14.0), to: (10.0, 20.0) },
                Line { from: (10.0, 20.0), to: (4.0, 20.0) },
                Line { from: (4.0, 20.0), to: (4.0, 14.0) },
                Line { from: (14.0, 14.0), to: (20.0, 14.0) },
                Line { from: (20.0, 14.0), to: (20.0, 20.0) },
                Line { from: (20.0, 20.0), to: (14.0, 20.0) },
                Line { from: (14.0, 20.0), to: (14.0, 14.0) },
            ],
            Self::FileText => &[
                Line { from: (6.0, 3.0), to: (14.5, 3.0) },
                Line { from: (14.5, 3.0), to: (19.0, 7.5) },
                Line { from: (19.0, 7.5), to: (19.0, 21.0) },
                Line { from: (19.0, 21.0), to: (6.0, 21.0) },
                Line { from: (6.0, 21.0), to: (6.0, 3.0) },
                Line { from: (14.5, 3.0), to: (14.5, 7.5) },
                Line { from: (14.5, 7.5), to: (19.0, 7.5) },
                Line { from: (9.0, 12.0), to: (16.0, 12.0) },
                Line { from: (9.0, 16.0), to: (14.0, 16.0) },
            ],
            Self::Folder => &[
                Line { from: (3.0, 6.0), to: (9.5, 6.0) },
                Line { from: (9.5, 6.0), to: (11.5, 8.5) },
                Line { from: (11.5, 8.5), to: (21.0, 8.5) },
                Line { from: (21.0, 8.5), to: (21.0, 19.5) },
                Line { from: (21.0, 19.5), to: (3.0, 19.5) },
                Line { from: (3.0, 19.5), to: (3.0, 6.0) },
            ],
            Self::Eye => &[
                Arc { center: (12.0, 16.5), radius: 10.2, start_deg: -148.0, end_deg: -32.0 },
                Arc { center: (12.0, 7.5), radius: 10.2, start_deg: 32.0, end_deg: 148.0 },
                Circle { center: (12.0, 12.0), radius: 3.0 },
            ],
            Self::EyeOff => &[
                Arc { center: (12.0, 16.5), radius: 10.2, start_deg: -148.0, end_deg: -32.0 },
                Arc { center: (12.0, 7.5), radius: 10.2, start_deg: 32.0, end_deg: 148.0 },
                Circle { center: (12.0, 12.0), radius: 2.8 },
                Line { from: (4.0, 4.0), to: (20.0, 20.0) },
            ],
            Self::Search => &[
                Circle { center: (10.5, 10.5), radius: 6.5 },
                Line { from: (15.4, 15.4), to: (20.5, 20.5) },
            ],
            Self::Pin => &[
                Line { from: (9.0, 4.0), to: (15.0, 4.0) },
                Line { from: (14.0, 4.0), to: (14.5, 10.5) },
                Line { from: (14.5, 10.5), to: (17.5, 13.5) },
                Line { from: (17.5, 13.5), to: (6.5, 13.5) },
                Line { from: (6.5, 13.5), to: (9.5, 10.5) },
                Line { from: (9.5, 10.5), to: (10.0, 4.0) },
                Line { from: (12.0, 13.5), to: (12.0, 21.0) },
            ],
            Self::Play => &[
                Line { from: (7.0, 4.5), to: (19.0, 12.0) },
                Line { from: (19.0, 12.0), to: (7.0, 19.5) },
                Line { from: (7.0, 19.5), to: (7.0, 4.5) },
            ],
            Self::Pause => &[
                Line { from: (8.0, 5.0), to: (8.0, 19.0) },
                Line { from: (16.0, 5.0), to: (16.0, 19.0) },
            ],
            Self::Music => &[
                Circle { center: (7.0, 18.0), radius: 2.5 },
                Circle { center: (17.0, 16.0), radius: 2.5 },
                Line { from: (9.5, 18.0), to: (9.5, 6.5) },
                Line { from: (9.5, 6.5), to: (19.5, 4.5) },
                Line { from: (19.5, 4.5), to: (19.5, 16.0) },
            ],
            Self::Sparkles => &[
                Line { from: (12.0, 3.0), to: (13.8, 9.8) },
                Line { from: (13.8, 9.8), to: (20.5, 11.5) },
                Line { from: (20.5, 11.5), to: (13.8, 13.2) },
                Line { from: (13.8, 13.2), to: (12.0, 20.0) },
                Line { from: (12.0, 20.0), to: (10.2, 13.2) },
                Line { from: (10.2, 13.2), to: (3.5, 11.5) },
                Line { from: (3.5, 11.5), to: (10.2, 9.8) },
                Line { from: (10.2, 9.8), to: (12.0, 3.0) },
            ],
        }
    }
}

/// Render a crisp, DPI-independent 24×24 vector icon centered inside `bounds`.
pub fn draw_vector_icon(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    icon: VectorIcon,
    bounds: RectF,
    color: D2D1_COLOR_F,
    stroke_scale: f32,
) {
    let side = bounds.width().min(bounds.height());
    if side <= 1.0 {
        return;
    }
    let scale = side / ICON_GRID;
    let ox = bounds.left + (bounds.width() - side) * 0.5;
    let oy = bounds.top + (bounds.height() - side) * 0.5;
    let stroke_w = (2.0 * scale * stroke_scale).clamp(1.1, 3.5);

    for &shape in icon.shapes() {
        match shape {
            IconShape::Line { from, to } => {
                draw_line(
                    rt,
                    ox + from.0 * scale,
                    oy + from.1 * scale,
                    ox + to.0 * scale,
                    oy + to.1 * scale,
                    stroke_w,
                    color,
                    Some(&ctx.round_stroke),
                );
            }
            IconShape::Circle { center, radius } => {
                stroke_ellipse(
                    rt,
                    ox + center.0 * scale,
                    oy + center.1 * scale,
                    radius * scale,
                    radius * scale,
                    stroke_w,
                    color,
                );
            }
            IconShape::Arc {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                let sweep = (end_deg - start_deg).abs();
                let segs = ((sweep / 22.0).ceil() as usize).clamp(4, 16);
                let cx = ox + center.0 * scale;
                let cy = oy + center.1 * scale;
                let r = radius * scale;
                let a0 = start_deg.to_radians();
                let a1 = end_deg.to_radians();
                let mut prev = (cx + a0.cos() * r, cy + a0.sin() * r);
                for s in 1..=segs {
                    let t = s as f32 / segs as f32;
                    let ang = a0 + (a1 - a0) * t;
                    let cur = (cx + ang.cos() * r, cy + ang.sin() * r);
                    draw_line(rt, prev.0, prev.1, cur.0, cur.1, stroke_w, color, Some(&ctx.round_stroke));
                    prev = cur;
                }
            }
        }
    }
}
