//! Single source of truth for diegetic room scene anchor coordinates (screen fractions `0.0..=1.0`).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl SceneRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn tuple(self) -> (f32, f32, f32, f32) {
        (self.x, self.y, self.w, self.h)
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
}

/// Exact calibrated screen-fraction anchors for the `retro-vintage` (`lofi4`) 16:9 studio artwork.
#[derive(Debug, Clone, Copy)]
pub struct LofiSceneAnchors {
    pub wall_calendar: SceneRect,
    pub center_monitor: SceneRect,
    pub laptop_screen: SceneRect,
    pub left_blinds_card: SceneRect,
    pub anim_blinds_clock: SceneRect,
    pub anim_cat_center: SceneRect,
    pub anim_cat_right: SceneRect,
    pub anim_lamp_soot: SceneRect,
    pub anim_keyboard: SceneRect,
}

pub const LOFI4_SCENE: LofiSceneAnchors = LofiSceneAnchors {
    wall_calendar: SceneRect::new(0.608, 0.090, 0.106, 0.158),
    center_monitor: SceneRect::new(0.2521, 0.2407, 0.2286, 0.2148),
    laptop_screen: SceneRect::new(0.566, 0.544, 0.137, 0.144),
    left_blinds_card: SceneRect::new(0.008, 0.024, 0.120, 0.228),
    anim_blinds_clock: SceneRect::new(0.000, 0.000, 0.220, 0.520),
    anim_cat_center: SceneRect::new(0.280, 0.468, 0.160, 0.160),
    anim_cat_right: SceneRect::new(0.785, 0.358, 0.172, 0.165),
    anim_lamp_soot: SceneRect::new(0.840, 0.170, 0.160, 0.340),
    anim_keyboard: SceneRect::new(0.162, 0.688, 0.245, 0.112),
};
