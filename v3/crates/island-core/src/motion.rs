//! CPUI-inspired motion curves, smooth wheel-glide scroll inertia, and zero-alloc dirty regions.
//! Pure Rust, zero external dependencies.

/// Curve describing how a transition progresses from `0.0` to `1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    /// Standard CSS/CPUI cubic Bézier curve from `(0, 0)` to `(1, 1)` via `(x1, y1)` and `(x2, y2)`.
    CubicBezier(f32, f32, f32, f32),
}

impl Easing {
    /// Evaluate the curve at normalized time `t` in `[0.0, 1.0]`.
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => {
                let u = 1.0 - t;
                1.0 - u * u
            }
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    let u = -2.0 * t + 2.0;
                    1.0 - (u * u) * 0.5
                }
            }
            Self::CubicBezier(x1, y1, x2, y2) => solve_cubic_bezier(t, x1, y1, x2, y2),
        }
    }
}

fn cubic_sample(a: f32, b: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
}

fn cubic_slope(a: f32, b: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * a + 6.0 * u * t * (b - a) + 3.0 * t * t * (1.0 - b)
}

fn solve_cubic_bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let mut t = x;
    for _ in 0..5 {
        let err = cubic_sample(x1, x2, t) - x;
        if err.abs() < 1e-4 {
            return cubic_sample(y1, y2, t);
        }
        let d = cubic_slope(x1, x2, t);
        if d.abs() < 1e-5 {
            break;
        }
        t = (t - err / d).clamp(0.0, 1.0);
    }
    // Fallback bisection if Newton step stalled near inflection
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..8 {
        let mid = (lo + hi) * 0.5;
        if cubic_sample(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic_sample(y1, y2, (lo + hi) * 0.5)
}

/// Duration and easing curve for UI transitions (inspired by `cpui::Motion`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub seconds: f32,
    pub easing: Easing,
}

impl Motion {
    pub const fn new(seconds: f32, easing: Easing) -> Self {
        Self { seconds, easing }
    }

    /// Snappy Material/CPUI ease-out curve for micro-interactions (140ms).
    pub const fn fast() -> Self {
        Self::new(0.14, Easing::CubicBezier(0.2, 0.0, 0.0, 1.0))
    }

    /// Smooth organic curve for card expand/collapse (200ms).
    pub const fn standard() -> Self {
        Self::new(0.20, Easing::CubicBezier(0.22, 1.0, 0.36, 1.0))
    }

    /// Confident exponential ease-out for Lock Screen exit and crisp reveals (240ms).
    pub const fn snappy() -> Self {
        Self::new(0.24, Easing::CubicBezier(0.16, 1.0, 0.3, 1.0))
    }

    /// Authored focal entrance for Lock Screen reveal and Login/Unlock welcome cascade (420ms).
    pub const fn emphasized() -> Self {
        Self::new(0.42, Easing::CubicBezier(0.16, 1.0, 0.3, 1.0))
    }
}

/// Smoothly animated scalar that automatically settles to idle (0 CPU when settled).
#[derive(Debug, Clone, Copy)]
pub struct SmoothValue {
    from: f32,
    target: f32,
    value: f32,
    elapsed: f32,
    motion: Motion,
}

impl SmoothValue {
    pub fn new(initial: f32, motion: Motion) -> Self {
        Self {
            from: initial,
            target: initial,
            value: initial,
            elapsed: motion.seconds,
            motion,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn is_active(&self) -> bool {
        (self.value - self.target).abs() > 1e-4 && self.elapsed < self.motion.seconds
    }

    pub fn set_target(&mut self, next: f32) {
        if (next - self.target).abs() <= 1e-4 {
            return;
        }
        self.from = self.value;
        self.target = next;
        self.elapsed = 0.0;
        if self.motion.seconds <= 0.0 {
            self.value = next;
        }
    }

    /// Advance animation by `dt_sec`. Returns `true` if the value changed.
    pub fn tick(&mut self, dt_sec: f32) -> bool {
        if !self.is_active() {
            return false;
        }
        let prev = self.value;
        self.elapsed = (self.elapsed + dt_sec.max(0.0)).min(self.motion.seconds);
        let p = if self.motion.seconds > 0.0 {
            (self.elapsed / self.motion.seconds).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eased = self.motion.easing.at(p);
        self.value = self.from + (self.target - self.from) * eased;
        if p >= 1.0 {
            self.value = self.target;
        }
        (self.value - prev).abs() > 1e-5
    }
}

/// Smooth mouse-wheel notch glide & inertial deceleration (ported from `cpui::inertia`).
#[derive(Debug, Clone, Copy, Default)]
pub struct WheelGlide {
    distance: f32,
    elapsed: f32,
    velocity: f32,
}

impl WheelGlide {
    /// Duration of a single mouse-wheel notch glide (125 ms, matching CPUI).
    pub const GLIDE_SEC: f32 = 0.125;
    /// Fraction of fling velocity retained per millisecond.
    pub const DECELERATION_PER_MS: f32 = 0.996;
    const MIN_VELOCITY: f32 = 12.0;

    fn remaining(&self) -> f32 {
        if self.distance.abs() <= 1e-3 || self.elapsed >= Self::GLIDE_SEC {
            return 0.0;
        }
        let t = (self.elapsed / Self::GLIDE_SEC).clamp(0.0, 1.0);
        self.distance * (1.0 - Easing::EaseOut.at(t))
    }

    /// Accumulate a mouse-wheel notch scroll delta (logical pixels or fractional items).
    pub fn notch(&mut self, delta: f32) {
        let left = if self.distance * delta > 0.0 {
            self.remaining()
        } else {
            0.0
        };
        self.distance = left + delta;
        self.elapsed = 0.0;
        self.velocity = 0.0;
    }

    /// Start an inertial fling at `vel_per_sec`.
    pub fn fling(&mut self, vel_per_sec: f32) {
        self.distance = 0.0;
        self.elapsed = Self::GLIDE_SEC;
        self.velocity = if vel_per_sec.abs() >= Self::MIN_VELOCITY {
            vel_per_sec.clamp(-6000.0, 6000.0)
        } else {
            0.0
        };
    }

    pub fn stop(&mut self) {
        self.distance = 0.0;
        self.elapsed = Self::GLIDE_SEC;
        self.velocity = 0.0;
    }

    pub fn is_active(&self) -> bool {
        self.remaining().abs() > 1e-3 || self.velocity.abs() >= Self::MIN_VELOCITY
    }

    /// Advance by `dt_sec` and return the incremental scroll offset for this frame.
    pub fn tick(&mut self, dt_sec: f32) -> f32 {
        let dt = dt_sec.clamp(0.0, 0.05);
        let mut step = 0.0;
        if self.distance.abs() > 1e-3 && self.elapsed < Self::GLIDE_SEC {
            let before = self.remaining();
            self.elapsed = (self.elapsed + dt).min(Self::GLIDE_SEC);
            let after = self.remaining();
            step += before - after;
            if self.elapsed >= Self::GLIDE_SEC {
                self.distance = 0.0;
            }
        }
        if self.velocity.abs() >= Self::MIN_VELOCITY {
            step += self.velocity * dt;
            self.velocity *= Self::DECELERATION_PER_MS.powf(dt * 1000.0);
            if self.velocity.abs() < Self::MIN_VELOCITY {
                self.velocity = 0.0;
            }
        }
        step
    }
}

/// Integer pixel rectangle for zero-alloc dirty-region tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub const fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub const fn pixels(self) -> i64 {
        if self.is_empty() {
            0
        } else {
            (self.x1 - self.x0) as i64 * (self.y1 - self.y0) as i64
        }
    }

    pub fn intersect(self, o: Self) -> Self {
        Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    pub fn union(self, o: Self) -> Self {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
}

/// Zero-allocation damaged region holding up to 3 disjoint rectangles (ported from `cpui-render::region`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirtyRegion {
    rects: [IRect; 3],
    count: usize,
}

impl DirtyRegion {
    pub const EMPTY: Self = Self {
        rects: [IRect::new(0, 0, 0, 0); 3],
        count: 0,
    };

    pub fn clear(&mut self) {
        self.count = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn add(&mut self, rect: IRect) {
        if rect.is_empty() {
            return;
        }
        let mut merged = rect;
        while let Some(i) = (0..self.count).find(|&i| !self.rects[i].intersect(merged).is_empty()) {
            merged = self.rects[i].union(merged);
            self.remove(i);
        }
        if self.count < 3 {
            self.rects[self.count] = merged;
            self.count += 1;
            return;
        }
        let best = (0..self.count)
            .min_by_key(|&i| self.rects[i].union(merged).pixels() - self.rects[i].pixels())
            .unwrap_or(0);
        let combined = self.rects[best].union(merged);
        self.remove(best);
        self.add(combined);
    }

    pub fn rects(&self) -> &[IRect] {
        &self.rects[..self.count]
    }

    pub fn total_pixels(&self) -> i64 {
        self.rects().iter().map(|r| r.pixels()).sum()
    }

    /// Bounding rectangle enclosing all tracked dirty rects, if non-empty.
    pub fn bounds(&self) -> Option<IRect> {
        let rects = self.rects();
        let mut acc = *rects.first()?;
        for &r in &rects[1..] {
            acc = acc.union(r);
        }
        Some(acc)
    }

    fn remove(&mut self, i: usize) {
        self.rects.copy_within(i + 1..self.count, i);
        self.count -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_endpoints_and_monotonicity() {
        let curve = Easing::CubicBezier(0.2, 0.0, 0.0, 1.0);
        assert_eq!(curve.at(0.0), 0.0);
        assert_eq!(curve.at(1.0), 1.0);
        let mid = curve.at(0.5);
        assert!(mid > 0.5 && mid < 1.0, "ease-out cubic should be > 0.5 at t=0.5, got {mid}");
    }

    #[test]
    fn wheel_glide_delivers_exact_notch_sum_and_settles() {
        let mut g = WheelGlide::default();
        g.notch(120.0);
        let mut sum = 0.0;
        for _ in 0..30 {
            sum += g.tick(0.016);
        }
        assert!((sum - 120.0).abs() < 0.25, "sum was {sum}");
        assert!(!g.is_active());
    }

    #[test]
    fn dirty_region_merges_overlapping_and_caps_at_three() {
        let mut reg = DirtyRegion::EMPTY;
        reg.add(IRect::new(0, 0, 10, 10));
        reg.add(IRect::new(5, 5, 15, 15));
        assert_eq!(reg.rects().len(), 1);
        assert_eq!(reg.rects()[0], IRect::new(0, 0, 15, 15));

        reg.add(IRect::new(100, 0, 110, 10));
        reg.add(IRect::new(200, 0, 210, 10));
        reg.add(IRect::new(112, 0, 120, 10));
        assert_eq!(reg.rects().len(), 3);
        assert_eq!(reg.bounds(), Some(IRect::new(0, 0, 210, 15)));
    }
}
