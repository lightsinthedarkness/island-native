use crate::settings::{DockBehaviorMode, NotchPlacementStyle};
use crate::state_machine::IslandSurface;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub const EMPTY: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };

    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn mid_x(self) -> f32 {
        (self.left + self.right) * 0.5
    }

    pub fn mid_y(self) -> f32 {
        (self.top + self.bottom) * 0.5
    }

    pub fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub fn inflate(self, dx: f32, dy: f32) -> Self {
        Self {
            left: self.left - dx,
            top: self.top - dy,
            right: self.right + dx,
            bottom: self.bottom + dy,
        }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }

    pub fn union(self, other: RectF) -> RectF {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        RectF {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Smooth y offset for the Dynamic Island pill: flush at y=0 when tucked (h=3), glides smoothly to y=8 when open (floating) or stays 0 (attached).
pub fn compute_notch_top_y(height: f32, placement: NotchPlacementStyle) -> f32 {
    if placement == NotchPlacementStyle::Attached {
        return 0.0;
    }
    let open_progress = ((height - 3.0) / 28.0).clamp(0.0, 1.0);
    8.0 * open_progress
}

/// Click-through hit-test for the Notch window.
/// Returns `false` everywhere while tucked (`height <= 5.5`) so browser tabs are 100% unobstructed.
/// Extends upward to `y = 0` when Floating (`top <= 12`) so the top screen edge has zero dead zone.
pub fn is_point_inside_island(x: f32, y: f32, main_pill: RectF, split_pill: RectF) -> bool {
    if main_pill.height() <= 5.5 {
        return false;
    }
    let pad = if main_pill.height() <= 14.0 { 10.0 } else { 4.0 };
    let mut expanded = main_pill.inflate(pad, pad);
    if main_pill.top <= 12.0 {
        expanded.top = 0.0;
    }
    if expanded.contains(x, y) {
        return true;
    }
    if !split_pill.is_empty() {
        let mut sexp = split_pill.inflate(4.0, 4.0);
        if split_pill.top <= 12.0 {
            sexp.top = 0.0;
        }
        if sexp.contains(x, y) {
            return true;
        }
    }
    false
}

/// Effective pill rect for cursor-away auto-tuck checks: unions the currently rendered pill
/// with the target settled pill while opening so spring animations never bounce-shut mid-glide.
pub fn effective_auto_tuck_pill(
    rendered_pill: RectF,
    canvas_w_dip: f32,
    target_w: f32,
    target_h: f32,
    target_top_y: f32,
) -> RectF {
    let cx = canvas_w_dip * 0.5;
    let target = RectF::new(
        cx - target_w * 0.5,
        target_top_y,
        cx + target_w * 0.5,
        target_top_y + target_h,
    );
    rendered_pill.union(target)
}

/// Ultra-Top Edge cursor-only wake trigger:
/// Wakes ONLY when cursor hits the very top edge (`y <= 1.5`), within `centerX ± 120` DIP, and left mouse button is NOT held.
pub fn should_wake_from_top_edge(
    cursor_x_dip: f64,
    cursor_y_dip: f64,
    screen_left_dip: f64,
    screen_width_dip: f64,
    is_left_mouse_down: bool,
) -> bool {
    if is_left_mouse_down || cursor_y_dip > 1.5 {
        return false;
    }
    let center_x = screen_left_dip + screen_width_dip / 2.0;
    (cursor_x_dip - center_x).abs() <= 120.0
}

/// Instant auto-tuck when cursor moves outside the active Notch rect + 10 DIP padding.
/// Never auto-tucks while cursor remains inside the top-edge wake strip (`y <= 2.0`, `|x - center| <= 120`)
/// so off-center top-edge wakes never oscillate in a wake/tuck flicker loop.
pub fn should_auto_tuck_on_cursor_away(
    surface: IslandSurface,
    notch_auto_hide: bool,
    is_typing_or_command_bar: bool,
    cursor_x_dip: f64,
    cursor_y_dip: f64,
    window_left_dip: f64,
    main_pill: RectF,
    split_pill: RectF,
) -> bool {
    if !notch_auto_hide || is_typing_or_command_bar {
        return false;
    }
    match surface {
        IslandSurface::Tucked
        | IslandSurface::NotifExpanded
        | IslandSurface::NotifCompact
        | IslandSurface::AgentApproval
        | IslandSurface::DeviceAlert
        | IslandSurface::SystemHud
        | IslandSurface::CommandBar => return false,
        _ => {}
    }
    if main_pill.is_empty() {
        return false;
    }
    let pill_center_x = window_left_dip + main_pill.mid_x() as f64;
    if cursor_y_dip <= 2.0 && (cursor_x_dip - pill_center_x).abs() <= 120.0 {
        return false;
    }
    let right_edge = if split_pill.is_empty() {
        main_pill.right as f64
    } else {
        (main_pill.right.max(split_pill.right)) as f64
    };
    let left_bound = window_left_dip + main_pill.left as f64 - 10.0;
    let right_bound = window_left_dip + right_edge + 10.0;
    let bottom_bound = main_pill.bottom as f64 + 10.0;
    let inside_zone =
        cursor_x_dip >= left_bound && cursor_x_dip <= right_bound && cursor_y_dip <= bottom_bound;
    !inside_zone
}

/// Ultra-Bottom Edge wake trigger for the Dock:
/// Wakes ONLY when cursor hits the very bottom edge (`y >= screenBottom - 2`), within dock X ± 40 DIP, and left mouse button is NOT held.
pub fn should_wake_from_bottom_edge(
    cursor_x_dip: f64,
    cursor_y_dip: f64,
    screen_bottom_dip: f64,
    dock_left_dip: f64,
    dock_width_dip: f64,
    is_left_mouse_down: bool,
) -> bool {
    if is_left_mouse_down || cursor_y_dip < screen_bottom_dip - 2.0 {
        return false;
    }
    cursor_x_dip >= dock_left_dip - 40.0 && cursor_x_dip <= dock_left_dip + dock_width_dip + 40.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockAutoHideTarget {
    pub is_hidden: bool,
    pub target_opacity: f64,
    pub target_slide_dip: f64,
}

/// Zero-delay Dock auto-hide target matching v2's final zero-delay Ultra-Bottom Edge contract.
pub fn compute_dock_auto_hide_target(
    mode: DockBehaviorMode,
    cursor_active: bool,
    ms_since_hover: f64,
    dock_height_dip: f64,
    hide_delay_ms: i32,
) -> DockAutoHideTarget {
    if mode == DockBehaviorMode::Fixed {
        return DockAutoHideTarget {
            is_hidden: false,
            target_opacity: 1.0,
            target_slide_dip: 0.0,
        };
    }
    if cursor_active || ms_since_hover < hide_delay_ms as f64 {
        return DockAutoHideTarget {
            is_hidden: false,
            target_opacity: 1.0,
            target_slide_dip: 0.0,
        };
    }
    let h = if dock_height_dip > 1.0 {
        dock_height_dip
    } else {
        76.0
    };
    if mode != DockBehaviorMode::Peek {
        DockAutoHideTarget {
            is_hidden: true,
            target_opacity: 0.0,
            target_slide_dip: h + 16.0,
        }
    } else {
        DockAutoHideTarget {
            is_hidden: true,
            target_opacity: 0.32,
            target_slide_dip: (h - 4.0).max(48.0),
        }
    }
}

pub fn compute_dock_top(
    work_bottom_dip: f64,
    visible_taskbar_top_dip: Option<f64>,
    dock_height_dip: f64,
    gap_dip: f64,
) -> f64 {
    let mut bottom = work_bottom_dip;
    if let Some(tb_top) = visible_taskbar_top_dip {
        if tb_top > 100.0 && tb_top < bottom {
            bottom = tb_top;
        }
    }
    let h = if dock_height_dip > 1.0 {
        dock_height_dip
    } else {
        76.0
    };
    (bottom - h - gap_dip).max(0.0)
}

/// Choose the true bottom anchor for the Dock: when `replace_taskbar` is active and no Windows
/// taskbar is visible, anchor flush to `screen_bottom_dip` even if Windows hasn't updated `rcWork`.
pub fn resolve_dock_bottom_dip(
    screen_bottom_dip: f64,
    work_bottom_dip: f64,
    visible_taskbar_top_dip: Option<f64>,
    replace_taskbar: bool,
) -> f64 {
    if replace_taskbar && visible_taskbar_top_dip.is_none() {
        screen_bottom_dip
    } else {
        work_bottom_dip
    }
}

/// macOS Dock Gaussian magnification factor in `[1.0, 1.45]` with `sigma = 70` DIP.
pub fn compute_dock_magnification(icon_center_x: f32, cursor_x: Option<f32>) -> f32 {
    let Some(cx) = cursor_x else {
        return 1.0;
    };
    let dx = icon_center_x - cx;
    let sigma = 70.0_f32;
    let gauss = (-0.5 * (dx / sigma).powi(2)).exp();
    1.0 + 0.45 * gauss
}
