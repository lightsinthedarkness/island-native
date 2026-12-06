use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotchSpring {
    #[default]
    Appear,
    Expand,
    Collapse,
    Dismiss,
    Alert,
    Resize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    pub response: f32,
    pub damping_fraction: f32,
}

impl SpringConfig {
    pub const fn new(response: f32, damping_fraction: f32) -> Self {
        Self {
            response,
            damping_fraction,
        }
    }
}

pub struct SpringPhysics;

impl SpringPhysics {
    /// Tuned values ported directly from IslandNative v2 SpringPhysics.cs.
    pub const fn for_shape(kind: NotchSpring) -> SpringConfig {
        match kind {
            NotchSpring::Appear => SpringConfig::new(0.24, 0.88),
            NotchSpring::Expand => SpringConfig::new(0.36, 0.84),
            NotchSpring::Collapse => SpringConfig::new(0.28, 0.94),
            NotchSpring::Dismiss => SpringConfig::new(0.16, 0.98),
            NotchSpring::Alert => SpringConfig::new(0.30, 0.70),
            NotchSpring::Resize => SpringConfig::new(0.44, 0.88),
        }
    }

    pub const fn for_height(kind: NotchSpring) -> SpringConfig {
        match kind {
            NotchSpring::Appear => SpringConfig::new(0.22, 0.90),
            NotchSpring::Expand => SpringConfig::new(0.34, 0.86),
            NotchSpring::Collapse => SpringConfig::new(0.26, 0.95),
            NotchSpring::Dismiss => SpringConfig::new(0.15, 0.99),
            NotchSpring::Alert => SpringConfig::new(0.28, 0.72),
            NotchSpring::Resize => SpringConfig::new(0.42, 0.90),
        }
    }

    /// Returns `(displacement, velocity)` where displacement starts at `1.0` at `t=0` and decays toward `0.0`.
    pub fn displacement(config: SpringConfig, t: f32) -> (f32, f32) {
        let response = config.response.max(0.0001) as f64;
        let zeta = config.damping_fraction.max(0.0) as f64;
        let omega0 = 2.0 * PI / response;
        if t <= 0.0 {
            return (1.0, 0.0);
        }
        let td = t as f64;
        if zeta < 1.0 {
            let wd = omega0 * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * omega0 * td).exp();
            let cos_t = (wd * td).cos();
            let sin_t = (wd * td).sin();
            let k = zeta * omega0 / wd;
            let disp = decay * (cos_t + k * sin_t);
            let vel = decay
                * ((-zeta * omega0) * (cos_t + k * sin_t) + (-wd * sin_t + k * wd * cos_t));
            (disp as f32, vel as f32)
        } else if (zeta - 1.0).abs() < 1e-6 {
            let decay = (-omega0 * td).exp();
            let disp = decay * (1.0 + omega0 * td);
            let vel = decay * (omega0 - omega0 * (1.0 + omega0 * td));
            (disp as f32, vel as f32)
        } else {
            let root = (zeta * zeta - 1.0).sqrt();
            let r1 = -omega0 * (zeta - root);
            let r2 = -omega0 * (zeta + root);
            let c2 = -r1 / (r2 - r1);
            let c1 = 1.0 - c2;
            let e1 = (r1 * td).exp();
            let e2 = (r2 * td).exp();
            let disp = c1 * e1 + c2 * e2;
            let vel = c1 * r1 * e1 + c2 * r2 * e2;
            (disp as f32, vel as f32)
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnimatedNotchGeometry {
    start_w: f32,
    start_h: f32,
    start_r: f32,
    target_w: f32,
    target_h: f32,
    target_r: f32,
    elapsed: f32,
    spring_kind: NotchSpring,
    settled: bool,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

impl Default for AnimatedNotchGeometry {
    fn default() -> Self {
        Self {
            start_w: 196.0,
            start_h: 34.0,
            start_r: 17.0,
            target_w: 196.0,
            target_h: 34.0,
            target_r: 17.0,
            elapsed: 0.0,
            spring_kind: NotchSpring::Appear,
            settled: true,
            width: 196.0,
            height: 34.0,
            radius: 17.0,
        }
    }
}

impl AnimatedNotchGeometry {
    pub fn is_animating(&self) -> bool {
        !self.settled
    }

    /// Progress in `[0.0, 1.0]` toward target shape (used for content fade-in once > 0.70).
    pub fn progress(&self) -> f32 {
        if self.settled {
            return 1.0;
        }
        let (disp, _) = SpringPhysics::displacement(SpringPhysics::for_shape(self.spring_kind), self.elapsed);
        (1.0 - disp.abs()).clamp(0.0, 1.0)
    }

    pub fn set_target(&mut self, w: f32, h: f32, r: f32, kind: NotchSpring, immediate: bool) {
        if immediate {
            self.width = w;
            self.start_w = w;
            self.target_w = w;
            self.height = h;
            self.start_h = h;
            self.target_h = h;
            self.radius = r;
            self.start_r = r;
            self.target_r = r;
            self.settled = true;
            self.elapsed = 0.0;
            return;
        }
        if (self.target_w - w).abs() < 0.5
            && (self.target_h - h).abs() < 0.5
            && (self.target_r - r).abs() < 0.5
        {
            return;
        }
        self.start_w = self.width;
        self.start_h = self.height;
        self.start_r = self.radius;
        self.target_w = w;
        self.target_h = h;
        self.target_r = r;
        self.spring_kind = kind;
        self.elapsed = 0.0;
        self.settled = false;
    }

    pub fn step(&mut self, dt_seconds: f32, speed_multiplier: f32) -> bool {
        if self.settled {
            return false;
        }
        self.elapsed += dt_seconds.max(0.001) * speed_multiplier.max(0.25);
        let (dw, vw) = SpringPhysics::displacement(SpringPhysics::for_shape(self.spring_kind), self.elapsed);
        let (dh, vh) = SpringPhysics::displacement(SpringPhysics::for_height(self.spring_kind), self.elapsed);
        self.width = (self.target_w + (self.start_w - self.target_w) * dw).max(48.0);
        self.height = (self.target_h + (self.start_h - self.target_h) * dh).max(3.0);
        self.radius = (self.target_r + (self.start_r - self.target_r) * dw)
            .min(self.height / 2.0)
            .max(1.5);
        if self.elapsed > 1.35
            || ((self.width - self.target_w).abs() < 0.35
                && (self.height - self.target_h).abs() < 0.35
                && vw.abs() < 0.02
                && vh.abs() < 0.02)
        {
            self.width = self.target_w;
            self.height = self.target_h;
            self.radius = self.target_r;
            self.settled = true;
        }
        true
    }
}
