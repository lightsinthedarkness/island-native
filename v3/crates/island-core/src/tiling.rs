use crate::geometry::RectF;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TileLayout {
    #[default]
    Bsp,
    Tall,
    Grid,
    Monocle,
}

impl TileLayout {
    pub fn next(self) -> Self {
        match self {
            Self::Bsp => Self::Tall,
            Self::Tall => Self::Grid,
            Self::Grid => Self::Monocle,
            Self::Monocle => Self::Bsp,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bsp => "BSP",
            Self::Tall => "Tall",
            Self::Grid => "Grid",
            Self::Monocle => "Monocle",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bsp" | "dwindle" => Some(Self::Bsp),
            "tall" | "master" | "stack" => Some(Self::Tall),
            "grid" => Some(Self::Grid),
            "monocle" | "max" | "full" => Some(Self::Monocle),
            _ => None,
        }
    }
}

/// Default process stems that should automatically float (dialogs, small utilities, overlays).
pub const DEFAULT_AUTO_FLOAT_EXES: &[&str] = &[
    "islandnative",
    "islandnativev3",
    "islandnativetg",
    "taskmgr",
    "calculatorapp",
    "calc",
    "snippingtool",
    "screenclippinghost",
    "mspaint",
    "regedit",
    "mmc",
    "control",
    "rundll32",
    "msiexec",
    "credentialuibroker",
    "applicationframehost",
];

pub fn should_auto_float(exe_stem: &str, user_float_rules: &[String]) -> bool {
    let low = exe_stem.trim().to_ascii_lowercase();
    if low.is_empty() {
        return true;
    }
    if DEFAULT_AUTO_FLOAT_EXES.iter().any(|&f| f == low) {
        return true;
    }
    user_float_rules
        .iter()
        .any(|r| r.trim().eq_ignore_ascii_case(&low))
}

/// Compute gap-controlled tile rectangles for `count` windows inside `work_area` (in physical pixels or DIP).
/// Guarantees every returned rect has positive width/height and stays strictly inside `work_area` minus `outer_gap`.
pub fn compute_tile_rects(
    layout: TileLayout,
    work_area: RectF,
    count: usize,
    outer_gap: f32,
    inner_gap: f32,
    master_ratio: f32,
) -> Vec<RectF> {
    if count == 0 || work_area.is_empty() {
        return Vec::new();
    }
    let og = outer_gap.clamp(0.0, 64.0);
    let ig = inner_gap.clamp(0.0, 48.0);
    let inner = RectF::new(
        work_area.left + og,
        work_area.top + og,
        (work_area.right - og).max(work_area.left + og + 100.0),
        (work_area.bottom - og).max(work_area.top + og + 100.0),
    );
    if count == 1 || layout == TileLayout::Monocle {
        return vec![inner; count];
    }

    let ratio = master_ratio.clamp(0.30, 0.75);
    match layout {
        TileLayout::Monocle => vec![inner; count],
        TileLayout::Tall => compute_tall(inner, count, ig, ratio),
        TileLayout::Bsp => compute_bsp(inner, count, ig, ratio),
        TileLayout::Grid => compute_grid(inner, count, ig),
    }
}

fn compute_tall(area: RectF, count: usize, gap: f32, master_ratio: f32) -> Vec<RectF> {
    let mut out = Vec::with_capacity(count);
    let total_w = (area.width() - gap).max(120.0);
    let master_w = total_w * master_ratio;
    out.push(RectF::new(
        area.left,
        area.top,
        area.left + master_w,
        area.bottom,
    ));

    let stack_n = count - 1;
    let sx = area.left + master_w + gap;
    let stack_h = (area.height() - gap * (stack_n.saturating_sub(1) as f32)).max(80.0)
        / stack_n as f32;
    for i in 0..stack_n {
        let top = area.top + i as f32 * (stack_h + gap);
        let bottom = if i + 1 == stack_n {
            area.bottom
        } else {
            top + stack_h
        };
        out.push(RectF::new(sx, top, area.right, bottom));
    }
    out
}

fn compute_bsp(area: RectF, count: usize, gap: f32, ratio: f32) -> Vec<RectF> {
    let mut out = Vec::with_capacity(count);
    let mut rem = area;
    for i in 0..count {
        if i + 1 == count {
            out.push(rem);
            break;
        }
        let split_vertical = rem.width() >= rem.height();
        if split_vertical {
            let w = ((rem.width() - gap) * ratio).max(80.0);
            out.push(RectF::new(rem.left, rem.top, rem.left + w, rem.bottom));
            rem = RectF::new(rem.left + w + gap, rem.top, rem.right, rem.bottom);
        } else {
            let h = ((rem.height() - gap) * ratio).max(80.0);
            out.push(RectF::new(rem.left, rem.top, rem.right, rem.top + h));
            rem = RectF::new(rem.left, rem.top + h + gap, rem.right, rem.bottom);
        }
    }
    out
}

fn compute_grid(area: RectF, count: usize, gap: f32) -> Vec<RectF> {
    let cols = (count as f32).sqrt().ceil() as usize;
    let rows = (count + cols - 1) / cols;
    let cell_h =
        (area.height() - gap * (rows.saturating_sub(1) as f32)).max(80.0) / rows as f32;

    let mut out = Vec::with_capacity(count);
    let mut idx = 0;
    for r in 0..rows {
        let remaining = count - idx;
        let row_cols = if r + 1 == rows {
            remaining.min(cols)
        } else {
            cols
        };
        let cell_w = (area.width() - gap * (row_cols.saturating_sub(1) as f32)).max(80.0)
            / row_cols as f32;
        let top = area.top + r as f32 * (cell_h + gap);
        let bottom = if r + 1 == rows {
            area.bottom
        } else {
            top + cell_h
        };
        for c in 0..row_cols {
            let left = area.left + c as f32 * (cell_w + gap);
            let right = if c + 1 == row_cols {
                area.right
            } else {
                left + cell_w
            };
            out.push(RectF::new(left, top, right, bottom));
            idx += 1;
        }
    }
    out
}
