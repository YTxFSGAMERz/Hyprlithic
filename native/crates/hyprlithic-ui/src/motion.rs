//! Exact Material 3 Expressive easing splines, chained `BezierSpline`s, damped springs,
//! and zero-idle-tick settle detection (stops `wl_surface.frame` callbacks at rest).

use crate::ffi::Color;

/// Single cubic Bezier curve from `(0, 0)` to `(1, 1)` with control points `(x1, y1, x2, y2)`.
/// Supports overshoot (`y1`/`y2` outside `[0, 1]`), required by M3 Expressive spatial curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

impl CubicBezier {
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self { x1, y1, x2, y2 }
    }

    #[inline]
    fn sample_x(self, t: f64) -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * t * self.x1 + 3.0 * u * t * t * self.x2 + t * t * t
    }

    #[inline]
    fn sample_y(self, t: f64) -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * t * self.y1 + 3.0 * u * t * t * self.y2 + t * t * t
    }

    #[inline]
    fn sample_dx(self, t: f64) -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * self.x1 + 6.0 * u * t * (self.x2 - self.x1) + 3.0 * t * t * (1.0 - self.x2)
    }

    /// Evaluate eased progress `y(x)` for normalized time `x` in `[0.0, 1.0]`.
    pub fn eval(self, x: f64) -> f64 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }

        // Newton-Raphson with safe bisection bracket fallback for flat slopes.
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        let mut t = x;
        for _ in 0..10 {
            let err = self.sample_x(t) - x;
            if err.abs() < 1e-7 {
                return self.sample_y(t);
            }
            if err < 0.0 {
                lo = t;
            } else {
                hi = t;
            }
            let dx = self.sample_dx(t);
            if dx.abs() < 1e-7 {
                t = 0.5 * (lo + hi);
            } else {
                let next = t - err / dx;
                if next > lo && next < hi {
                    t = next;
                } else {
                    t = 0.5 * (lo + hi);
                }
            }
        }
        for _ in 0..24 {
            let err = self.sample_x(t) - x;
            if err.abs() < 1e-7 {
                break;
            }
            if err < 0.0 {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        self.sample_y(t)
    }

    #[inline]
    pub fn eval_f32(self, x: f32) -> f32 {
        self.eval(x as f64) as f32
    }
}

/// Chained cubic segment used for Qt `Easing.BezierSpline` curves like M3 `emphasized`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BezierSegment {
    pub p0: (f64, f64),
    pub c1: (f64, f64),
    pub c2: (f64, f64),
    pub p3: (f64, f64),
}

impl BezierSegment {
    fn eval_axis(p0: f64, c1: f64, c2: f64, p3: f64, t: f64) -> f64 {
        let u = 1.0 - t;
        u * u * u * p0 + 3.0 * u * u * t * c1 + 3.0 * u * t * t * c2 + t * t * t * p3
    }

    fn eval_y_at_x(self, x: f64) -> f64 {
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        let mut t = ((x - self.p0.0) / (self.p3.0 - self.p0.0).max(1e-9)).clamp(0.0, 1.0);
        for _ in 0..32 {
            let cur_x = Self::eval_axis(self.p0.0, self.c1.0, self.c2.0, self.p3.0, t);
            let err = cur_x - x;
            if err.abs() < 1e-7 {
                break;
            }
            if err < 0.0 {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        Self::eval_axis(self.p0.1, self.c1.1, self.c2.1, self.p3.1, t)
    }
}

/// Named easing curves matching `Appearance.qml` `animationCurves.*` and `animation.*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EasingCurve {
    Linear,
    Cubic(CubicBezier),
    Emphasized,
    EmphasizedFirstHalf,
    EmphasizedLastHalf,
    OutExpo,
    InSine,
    OutSine,
    OutQuad,
    OutBack,
}

impl EasingCurve {
    /// M3 Expressive fast spatial (`[0.42, 1.67, 0.21, 0.90]`, default 350 ms).
    pub const EXPRESSIVE_FAST_SPATIAL: Self = Self::Cubic(CubicBezier::new(0.42, 1.67, 0.21, 0.90));
    /// M3 Expressive default spatial (`[0.38, 1.21, 0.22, 1.00]`, default 500 ms).
    pub const EXPRESSIVE_DEFAULT_SPATIAL: Self =
        Self::Cubic(CubicBezier::new(0.38, 1.21, 0.22, 1.00));
    /// M3 Expressive slow spatial (`[0.39, 1.29, 0.35, 0.98]`, default 650 ms).
    pub const EXPRESSIVE_SLOW_SPATIAL: Self = Self::Cubic(CubicBezier::new(0.39, 1.29, 0.35, 0.98));
    /// M3 Expressive effects (`[0.34, 0.80, 0.34, 1.00]`, default 200 ms).
    pub const EXPRESSIVE_EFFECTS: Self = Self::Cubic(CubicBezier::new(0.34, 0.80, 0.34, 1.00));
    /// M3 emphasized accelerate (`[0.3, 0, 0.8, 0.15]`, default 200 ms).
    pub const EMPHASIZED_ACCEL: Self = Self::Cubic(CubicBezier::new(0.3, 0.0, 0.8, 0.15));
    /// M3 emphasized decelerate (`[0.05, 0.7, 0.1, 1.0]`, default 400 ms).
    pub const EMPHASIZED_DECEL: Self = Self::Cubic(CubicBezier::new(0.05, 0.7, 0.1, 1.0));
    /// M3 standard (`[0.2, 0, 0, 1]`).
    pub const STANDARD: Self = Self::Cubic(CubicBezier::new(0.2, 0.0, 0.0, 1.0));
    /// M3 standard accelerate (`[0.3, 0, 1, 1]`).
    pub const STANDARD_ACCEL: Self = Self::Cubic(CubicBezier::new(0.3, 0.0, 1.0, 1.0));
    /// M3 standard decelerate (`[0, 0, 0, 1]`).
    pub const STANDARD_DECEL: Self = Self::Cubic(CubicBezier::new(0.0, 0.0, 0.0, 1.0));

    const EMPHASIZED_SEG_0: BezierSegment = BezierSegment {
        p0: (0.0, 0.0),
        c1: (0.05, 0.0),
        c2: (2.0 / 15.0, 0.06),
        p3: (1.0 / 6.0, 0.4),
    };
    const EMPHASIZED_SEG_1: BezierSegment = BezierSegment {
        p0: (1.0 / 6.0, 0.4),
        c1: (5.0 / 24.0, 0.82),
        c2: (0.25, 1.0),
        p3: (1.0, 1.0),
    };

    /// Evaluate curve at normalized progress `t` in `[0.0, 1.0]`.
    pub fn eval(self, t: f32) -> f32 {
        let x = (t as f64).clamp(0.0, 1.0);
        if x == 0.0 {
            return 0.0;
        }
        if x == 1.0 {
            return 1.0;
        }
        let y = match self {
            Self::Linear => x,
            Self::Cubic(c) => c.eval(x),
            Self::Emphasized => {
                if x <= Self::EMPHASIZED_SEG_0.p3.0 {
                    Self::EMPHASIZED_SEG_0.eval_y_at_x(x)
                } else {
                    Self::EMPHASIZED_SEG_1.eval_y_at_x(x)
                }
            }
            Self::EmphasizedFirstHalf => {
                Self::EMPHASIZED_SEG_0.eval_y_at_x(x * Self::EMPHASIZED_SEG_0.p3.0)
                    / Self::EMPHASIZED_SEG_0.p3.1
            }
            Self::EmphasizedLastHalf => {
                let mapped_x =
                    Self::EMPHASIZED_SEG_1.p0.0 + x * (1.0 - Self::EMPHASIZED_SEG_1.p0.0);
                (Self::EMPHASIZED_SEG_1.eval_y_at_x(mapped_x) - Self::EMPHASIZED_SEG_1.p0.1)
                    / (1.0 - Self::EMPHASIZED_SEG_1.p0.1)
            }
            Self::OutExpo => 1.0 - 2.0_f64.powf(-10.0 * x),
            Self::InSine => 1.0 - (x * std::f64::consts::FRAC_PI_2).cos(),
            Self::OutSine => (x * std::f64::consts::FRAC_PI_2).sin(),
            Self::OutQuad => 1.0 - (1.0 - x) * (1.0 - x),
            Self::OutBack => {
                let c1 = 1.70158_f64;
                let c3 = c1 + 1.0;
                let xm1 = x - 1.0;
                1.0 + c3 * xm1 * xm1 * xm1 + c1 * xm1 * xm1
            }
        };
        y as f32
    }
}

/// Duration + curve preset mirroring `Appearance.animation.*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionPreset {
    pub duration_ms: u32,
    pub curve: EasingCurve,
}

impl MotionPreset {
    pub const EXPRESSIVE_FAST_SPATIAL: Self = Self {
        duration_ms: 350,
        curve: EasingCurve::EXPRESSIVE_FAST_SPATIAL,
    };
    pub const EXPRESSIVE_DEFAULT_SPATIAL: Self = Self {
        duration_ms: 500,
        curve: EasingCurve::EXPRESSIVE_DEFAULT_SPATIAL,
    };
    pub const EXPRESSIVE_SLOW_SPATIAL: Self = Self {
        duration_ms: 650,
        curve: EasingCurve::EXPRESSIVE_SLOW_SPATIAL,
    };
    pub const EXPRESSIVE_EFFECTS: Self = Self {
        duration_ms: 200,
        curve: EasingCurve::EXPRESSIVE_EFFECTS,
    };
    pub const ELEMENT_MOVE: Self = Self::EXPRESSIVE_DEFAULT_SPATIAL;
    pub const ELEMENT_MOVE_SMALL: Self = Self::EXPRESSIVE_FAST_SPATIAL;
    pub const ELEMENT_MOVE_ENTER: Self = Self {
        duration_ms: 400,
        curve: EasingCurve::EMPHASIZED_DECEL,
    };
    pub const ELEMENT_MOVE_EXIT: Self = Self {
        duration_ms: 200,
        curve: EasingCurve::EMPHASIZED_ACCEL,
    };
    pub const ELEMENT_MOVE_FAST: Self = Self::EXPRESSIVE_EFFECTS;
    pub const ELEMENT_RESIZE: Self = Self {
        duration_ms: 300,
        curve: EasingCurve::Emphasized,
    };
    pub const CLICK_BOUNCE: Self = Self {
        duration_ms: 400,
        curve: EasingCurve::EXPRESSIVE_DEFAULT_SPATIAL,
    };
    pub const SCROLL: Self = Self {
        duration_ms: 200,
        curve: EasingCurve::STANDARD_DECEL,
    };
    pub const MENU_DECEL: Self = Self {
        duration_ms: 350,
        curve: EasingCurve::OutExpo,
    };
    pub const SIDEBAR_SLIDE_ENTER: Self = Self {
        duration_ms: 300,
        curve: EasingCurve::STANDARD_DECEL,
    };
    pub const SIDEBAR_SLIDE_EXIT: Self = Self {
        duration_ms: 250,
        curve: EasingCurve::STANDARD_ACCEL,
    };
    pub const POPUP_CLOSE: Self = Self {
        duration_ms: 220,
        curve: EasingCurve::EMPHASIZED_ACCEL,
    };
    pub const POPUP_OPEN_CROSS: Self = Self {
        duration_ms: 500,
        curve: EasingCurve::EXPRESSIVE_FAST_SPATIAL,
    };
    pub const POPUP_OPEN_ALONG: Self = Self {
        duration_ms: 500,
        curve: EasingCurve::EXPRESSIVE_DEFAULT_SPATIAL,
    };
    pub const TEXT_SWAP_OUT: Self = Self {
        duration_ms: 150,
        curve: EasingCurve::InSine,
    };
    pub const TEXT_SWAP_IN: Self = Self {
        duration_ms: 150,
        curve: EasingCurve::OutSine,
    };
    pub const VISUALIZER_BAR: Self = Self {
        duration_ms: 80,
        curve: EasingCurve::OutQuad,
    };

    #[inline]
    pub fn duration_s(self) -> f32 {
        self.duration_ms as f32 / 1000.0
    }
}

/// Scalar tween interpolating with an M3 `MotionPreset`, settling cleanly at rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScalarTween {
    pub value: f32,
    pub start: f32,
    pub target: f32,
    pub elapsed_s: f32,
    pub preset: MotionPreset,
    pub active: bool,
}

impl ScalarTween {
    pub const fn new(initial: f32, preset: MotionPreset) -> Self {
        Self {
            value: initial,
            start: initial,
            target: initial,
            elapsed_s: 0.0,
            preset,
            active: false,
        }
    }

    pub fn set_target(&mut self, target: f32, preset: MotionPreset, reduce_motion: bool) {
        if (target - self.target).abs() <= 1e-5 && (self.active || (self.value - target).abs() <= 1e-5) {
            return;
        }
        if reduce_motion || preset.duration_ms == 0 {
            self.snap(target);
            return;
        }
        self.start = self.value;
        self.target = target;
        self.elapsed_s = 0.0;
        self.preset = preset;
        self.active = true;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.start = value;
        self.target = value;
        self.elapsed_s = 0.0;
        self.active = false;
    }

    /// Advance by `dt_s` seconds; returns `true` iff still animating after the step.
    pub fn advance(&mut self, dt_s: f32) -> bool {
        if !self.active {
            return false;
        }
        self.elapsed_s += dt_s.max(0.0);
        let dur = self.preset.duration_s().max(1e-5);
        if self.elapsed_s >= dur {
            self.value = self.target;
            self.start = self.target;
            self.elapsed_s = dur;
            self.active = false;
            return false;
        }
        let p = self.preset.curve.eval(self.elapsed_s / dur);
        self.value = self.start + (self.target - self.start) * p;
        true
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        self.active
    }
}

/// Color tween driven by a scalar progress tween.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorTween {
    pub value: Color,
    start: Color,
    target: Color,
    progress: ScalarTween,
}

impl ColorTween {
    pub const fn new(initial: Color, preset: MotionPreset) -> Self {
        Self {
            value: initial,
            start: initial,
            target: initial,
            progress: ScalarTween::new(1.0, preset),
        }
    }

    pub fn set_target(&mut self, target: Color, preset: MotionPreset, reduce_motion: bool) {
        if target.approx_eq(self.target, 1e-4) {
            return;
        }
        if reduce_motion || preset.duration_ms == 0 {
            self.value = target;
            self.start = target;
            self.target = target;
            self.progress.snap(1.0);
            return;
        }
        self.start = self.value;
        self.target = target;
        self.progress.snap(0.0);
        self.progress.set_target(1.0, preset, false);
    }

    pub fn advance(&mut self, dt_s: f32) -> bool {
        if !self.progress.is_active() {
            return false;
        }
        let still = self.progress.advance(dt_s);
        let p = self.progress.value.clamp(0.0, 1.0);
        self.value = Color::mix(self.target, self.start, p);
        if !still {
            self.value = self.target;
        }
        still
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        self.progress.is_active()
    }
}

/// Spring stiffness/damping parameters with settle epsilons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub stiffness: f32,
    pub damping: f32,
    pub pos_epsilon: f32,
    pub vel_epsilon: f32,
}

impl SpringParams {
    /// Snappy underdamped M3-feel spring (good for trailing pills & dots).
    pub const EXPRESSIVE_FAST: Self = Self::from_ratio(1400.0, 0.72);
    pub const EXPRESSIVE_DEFAULT: Self = Self::from_ratio(700.0, 0.80);
    pub const EXPRESSIVE_SLOW: Self = Self::from_ratio(300.0, 0.88);
    pub const CRITICALLY_DAMPED: Self = Self::from_ratio(500.0, 1.0);

    pub const fn from_ratio(stiffness: f32, damping_ratio: f32) -> Self {
        Self {
            stiffness,
            damping: damping_ratio,
            pos_epsilon: 0.001,
            vel_epsilon: 0.001,
        }
    }

    pub fn damped_ratio(stiffness: f32, damping_ratio: f32) -> Self {
        let damping = 2.0 * damping_ratio * stiffness.sqrt();
        Self {
            stiffness,
            damping,
            pos_epsilon: 0.001,
            vel_epsilon: 0.001,
        }
    }

    fn effective_damping(self) -> f32 {
        if self.damping <= 2.0 && self.stiffness > 10.0 {
            2.0 * self.damping * self.stiffness.sqrt()
        } else {
            self.damping
        }
    }
}

/// 1D damped harmonic oscillator with exact settle detection (0 idle ticks at rest).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub params: SpringParams,
    settled: bool,
}

impl Spring {
    pub const fn new(initial: f32, params: SpringParams) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            params,
            settled: true,
        }
    }

    pub fn set_target(&mut self, target: f32, reduce_motion: bool) {
        if reduce_motion {
            self.snap(target);
            return;
        }
        self.target = target;
        if (self.target - self.value).abs() > self.params.pos_epsilon
            || self.velocity.abs() > self.params.vel_epsilon
        {
            self.settled = false;
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
        self.settled = true;
    }

    /// Semi-implicit Euler substepped for stability at arbitrary frame deltas.
    /// Returns `true` iff still in motion.
    pub fn advance(&mut self, dt_s: f32) -> bool {
        if self.settled {
            return false;
        }
        let dt_total = dt_s.clamp(0.0, 0.25);
        if dt_total == 0.0 {
            return true;
        }
        let k = self.params.stiffness;
        let c = self.params.effective_damping();
        let steps = ((dt_total / 0.002).ceil() as u32).clamp(1, 128);
        let h = dt_total / steps as f32;

        for _ in 0..steps {
            let disp = self.value - self.target;
            let accel = -k * disp - c * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if (self.value - self.target).abs() <= self.params.pos_epsilon
            && self.velocity.abs() <= self.params.vel_epsilon
        {
            self.snap(self.target);
            return false;
        }
        true
    }

    #[inline]
    pub const fn is_settled(&self) -> bool {
        self.settled
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        !self.settled
    }
}

/// Frame-callback gate ensuring `wl_surface.frame` stops immediately once all
/// active animations, springs, ripples, and tooltip transitions settle.
#[derive(Debug, Clone, Default)]
pub struct SettleTracker {
    active_count: usize,
    pub frame_requests_emitted: u64,
}

impl SettleTracker {
    pub const fn new() -> Self {
        Self {
            active_count: 0,
            frame_requests_emitted: 0,
        }
    }

    #[inline]
    pub fn begin_frame(&mut self) {
        self.active_count = 0;
    }

    #[inline]
    pub fn record(&mut self, still_active: bool) {
        if still_active {
            self.active_count += 1;
        }
    }

    #[inline]
    pub const fn needs_frame(&self) -> bool {
        self.active_count > 0
    }

    #[inline]
    pub const fn active_animations(&self) -> usize {
        self.active_count
    }

    /// Call only when scheduling a Wayland frame callback; returns whether one was requested.
    pub fn maybe_schedule_frame(&mut self) -> bool {
        if self.needs_frame() {
            self.frame_requests_emitted += 1;
            true
        } else {
            false
        }
    }
}
