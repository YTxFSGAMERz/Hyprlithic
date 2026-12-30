use std::f64::consts::PI;

/// Maximum allowed simulation step (1/30 s) so momentary frame hitches slow
/// motion cleanly instead of teleporting icons.
pub const MAX_DT_SECS: f64 = 1.0 / 30.0;

/// Compactly supported magnification weighting kernel with closed-form antiderivative.
/// Both kernels satisfy `W(0) = 0`, `W(1) = 0.5`, and `w(u) = 0` for `u >= 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagnificationKernel {
    /// C1 continuous at the influence boundary.
    RaisedCosine,
    /// C2 continuous with zero curvature jump at the boundary.
    QuinticSmootherstep,
}

impl MagnificationKernel {
    /// Kernel weight `w(u)` for normalized distance `u >= 0`.
    pub fn weight(self, u: f64) -> f64 {
        if u >= 1.0 {
            return 0.0;
        }
        let t = u.max(0.0);
        match self {
            Self::RaisedCosine => 0.5 * (1.0 + (PI * t).cos()),
            Self::QuinticSmootherstep => {
                let t3 = t * t * t;
                1.0 - t3 * (10.0 - 15.0 * t + 6.0 * t * t)
            }
        }
    }

    /// Exact closed-form antiderivative `W(u) = integral_0^u w(t) dt`.
    pub fn antiderivative(self, u: f64) -> f64 {
        if u <= 0.0 {
            return 0.0;
        }
        if u >= 1.0 {
            return 0.5;
        }
        match self {
            Self::RaisedCosine => 0.5 * (u + (PI * u).sin() / PI),
            Self::QuinticSmootherstep => {
                let u4 = u * u * u * u;
                let u5 = u4 * u;
                let u6 = u5 * u;
                u - 2.5 * u4 + 3.0 * u5 - u6
            }
        }
    }
}

/// Analytical 3-regime damped harmonic oscillator.
///
/// Regimes:
/// - Critical:   `|zeta - 1| < 1e-4` (avoids numerical cancellation near 1)
/// - Overdamped: `zeta > 1` (zero overshoot; used for hover & ghost-slot weights)
/// - Underdamped: `zeta < 1` (elastic feedback)
#[derive(Debug, Clone, Copy)]
pub struct DampedSpring {
    value: f64,
    velocity: f64,
    target: f64,
    omega: f64,
    zeta: f64,
}

impl DampedSpring {
    pub fn new(initial: f64, omega: f64, zeta: f64) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            omega: omega.max(0.1),
            zeta: zeta.max(0.05),
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn velocity(&self) -> f64 {
        self.velocity
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f64) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn is_settled(&self, epsilon: f64) -> bool {
        (self.value - self.target).abs() <= epsilon
            && self.velocity.abs() <= epsilon * self.omega
    }

    /// Advance analytically with `dt` clamped to `MAX_DT_SECS`.
    /// Returns `true` if still moving after this step.
    pub fn step(&mut self, dt_secs: f64, epsilon: f64) -> bool {
        let dt = dt_secs.clamp(0.0, MAX_DT_SECS);
        if dt <= 0.0 {
            return !self.is_settled(epsilon);
        }

        let x0 = self.value - self.target;
        let v0 = self.velocity;
        let w = self.omega;
        let z = self.zeta;

        if (z - 1.0).abs() < 1e-4 {
            // Critically damped regime.
            let exp_term = (-w * dt).exp();
            let c2 = v0 + w * x0;
            self.value = self.target + (x0 + c2 * dt) * exp_term;
            self.velocity = (v0 - w * c2 * dt) * exp_term;
        } else if z > 1.0 {
            // Overdamped regime (distinct real negative roots).
            let s = (z * z - 1.0).sqrt();
            let r1 = -w * (z - s);
            let r2 = -w * (z + s);
            let denom = r1 - r2;
            let c1 = (v0 - r2 * x0) / denom;
            let c2 = (r1 * x0 - v0) / denom;
            let e1 = (r1 * dt).exp();
            let e2 = (r2 * dt).exp();
            self.value = self.target + c1 * e1 + c2 * e2;
            self.velocity = c1 * r1 * e1 + c2 * r2 * e2;
        } else {
            // Underdamped regime (oscillatory envelope).
            let wd = w * (1.0 - z * z).sqrt();
            let exp_term = (-z * w * dt).exp();
            let sin_t = (wd * dt).sin();
            let cos_t = (wd * dt).cos();
            let c1 = x0;
            let c2 = (v0 + z * w * x0) / wd;
            self.value = self.target + exp_term * (c1 * cos_t + c2 * sin_t);
            let d_inside = -c1 * wd * sin_t + c2 * wd * cos_t;
            self.velocity = exp_term * (d_inside - z * w * (c1 * cos_t + c2 * sin_t));
        }

        if self.is_settled(epsilon) {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// Parabolic launch / attention bounce arc: `h(u) = 4 * H * u * (1 - u)`.
/// Latches amplitude `H` at takeoff and clamps to available panel headroom so
/// hovering mid-bounce neither alters the arc nor clips the surface edge.
#[derive(Debug, Clone, Copy)]
pub struct BounceState {
    active: bool,
    stop_after_hop: bool,
    elapsed: f64,
    hop_duration: f64,
    pause_duration: f64,
    latched_amplitude: f64,
    in_pause: bool,
}

impl Default for BounceState {
    fn default() -> Self {
        Self::new()
    }
}

impl BounceState {
    pub const fn new() -> Self {
        Self {
            active: false,
            stop_after_hop: false,
            elapsed: 0.0,
            hop_duration: 0.44,
            pause_duration: 0.14,
            latched_amplitude: 0.0,
            in_pause: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn start(&mut self, desired_amplitude: f64, max_headroom: f64) {
        let clamped = desired_amplitude.max(0.0).min(max_headroom.max(0.0));
        if clamped <= 0.5 {
            return;
        }
        if !self.active {
            self.active = true;
            self.stop_after_hop = false;
            self.elapsed = 0.0;
            self.in_pause = false;
            self.latched_amplitude = clamped;
        } else {
            self.stop_after_hop = false;
        }
    }

    /// Request graceful stop: finishes the active hop cleanly instead of snapping down.
    pub fn stop_after_current_hop(&mut self) {
        if self.active {
            self.stop_after_hop = true;
        }
    }

    /// Current upward bounce displacement in logical pixels (`>= 0`).
    pub fn offset(&self) -> f64 {
        if !self.active || self.in_pause {
            return 0.0;
        }
        let u = (self.elapsed / self.hop_duration).clamp(0.0, 1.0);
        4.0 * self.latched_amplitude * u * (1.0 - u)
    }

    /// Advance bounce clock by clamped `dt`. Returns `true` if still bouncing.
    pub fn step(&mut self, dt_secs: f64, next_amplitude: f64, max_headroom: f64) -> bool {
        if !self.active {
            return false;
        }
        let dt = dt_secs.clamp(0.0, MAX_DT_SECS);
        self.elapsed += dt;

        if !self.in_pause {
            if self.elapsed >= self.hop_duration {
                if self.stop_after_hop {
                    self.active = false;
                    self.elapsed = 0.0;
                    self.in_pause = false;
                    self.latched_amplitude = 0.0;
                } else {
                    self.elapsed -= self.hop_duration;
                    self.in_pause = true;
                }
            }
        } else if self.elapsed >= self.pause_duration {
            self.elapsed -= self.pause_duration;
            self.in_pause = false;
            self.latched_amplitude = next_amplitude.max(0.0).min(max_headroom.max(0.0));
            if self.latched_amplitude <= 0.5 {
                self.active = false;
                self.elapsed = 0.0;
            }
        }
        self.active
    }
}

/// Configuration parameters for the closed-form physics engine.
#[derive(Debug, Clone, Copy)]
pub struct PhysicsConfig {
    pub tile_size: f64,
    pub large_size: f64,
    pub gap: f64,
    pub pad_main: f64,
    pub pad_cross: f64,
    pub dot_band: f64,
    pub influence_radius_tiles: f64,
    pub magnification_enabled: bool,
    pub kernel: MagnificationKernel,
    pub bounce_amplitude: f64,
    pub max_headroom: f64,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            tile_size: 48.0,
            large_size: 78.0,
            gap: 6.0,
            pad_main: 8.0,
            pad_cross: 6.0,
            dot_band: 6.0,
            influence_radius_tiles: 3.0,
            magnification_enabled: true,
            kernel: MagnificationKernel::QuinticSmootherstep,
            bounce_amplitude: 28.0,
            max_headroom: 62.0,
        }
    }
}

impl PhysicsConfig {
    pub fn max_scale(&self) -> f64 {
        if !self.magnification_enabled || self.tile_size <= 0.0 {
            1.0
        } else {
            (self.large_size / self.tile_size).max(1.0)
        }
    }

    pub fn influence_radius(&self) -> f64 {
        (self.influence_radius_tiles.max(0.5)) * self.tile_size.max(1.0)
    }

    /// Maximum two-sided horizontal growth `(M - 1) * R` guaranteed by `W(1) = 0.5`.
    pub fn max_total_growth(&self) -> f64 {
        (self.max_scale() - 1.0) * self.influence_radius()
    }

    pub fn resting_capsule_thick(&self) -> f64 {
        self.tile_size + self.pad_cross * 2.0 + self.dot_band
    }

    pub fn concentric_radius(&self) -> f64 {
        self.tile_size * 0.225 + self.pad_cross
    }
}

/// Output geometry for a single dock tile along the main axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileLayout {
    /// Start coordinate along the main axis relative to dock center `0`.
    pub main_start: f64,
    /// Rendered tile size (width = height) in logical pixels.
    pub size: f64,
    /// Upward parabolic bounce displacement in logical pixels (`>= 0`).
    pub bounce_offset: f64,
    /// Ghost-slot opacity weight in `[0, 1]`.
    pub opacity: f64,
}

/// Complete per-frame layout snapshot produced by `DockPhysicsEngine`.
#[derive(Debug, Clone)]
pub struct DockLayoutSnapshot {
    /// Capsule start coordinate relative to dock center `0`.
    pub capsule_start: f64,
    /// Capsule span along the main axis in logical pixels.
    pub capsule_len: f64,
    /// Individual tile geometries matching input slot order.
    pub tiles: Vec<TileLayout>,
}

#[derive(Debug, Clone)]
struct SlotState {
    weight: DampedSpring,
    bounce: BounceState,
}

/// Headless, zero-jitter closed-form physics engine for Hyprlithic Dock.
///
/// Guarantees:
/// 1. `X(p) == p` identically — zero cursor drift under magnification.
/// 2. `X'(r) >= 1` everywhere — icon collisions impossible; gaps never shrink below `g`.
/// 3. Freezing `p` on pointer leave collapses smoothly in place without sliding.
/// 4. Pre-allocated `(M - 1) * R` slack never overflows.
#[derive(Debug, Clone)]
pub struct DockPhysicsEngine {
    config: PhysicsConfig,
    hover_alpha: DampedSpring,
    pointer_resting: f64,
    pointer_active: bool,
    slots: Vec<SlotState>,
}

impl DockPhysicsEngine {
    pub fn new(config: PhysicsConfig, initial_count: usize) -> Self {
        let slots = (0..initial_count)
            .map(|_| SlotState {
                weight: DampedSpring::new(1.0, 20.0, 1.05),
                bounce: BounceState::new(),
            })
            .collect();
        Self {
            config,
            hover_alpha: DampedSpring::new(0.0, 22.0, 1.0),
            pointer_resting: 0.0,
            pointer_active: false,
            slots,
        }
    }

    pub fn config(&self) -> &PhysicsConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: PhysicsConfig) {
        self.config = config;
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub fn hover_alpha(&self) -> f64 {
        self.hover_alpha.value()
    }

    pub fn pointer_resting(&self) -> f64 {
        self.pointer_resting
    }

    /// Update pointer coordinate expressed in resting space centered at `0`.
    pub fn set_pointer_resting(&mut self, resting_pos: f64) {
        self.pointer_resting = resting_pos;
        if !self.pointer_active {
            self.pointer_active = true;
            self.hover_alpha.set_target(1.0);
        }
    }

    /// Freeze `p` on pointer leave and spring `alpha -> 0` so collapse happens in place.
    pub fn pointer_leave(&mut self) {
        self.pointer_active = false;
        self.hover_alpha.set_target(0.0);
    }

    /// Trigger a parabolic launch/attention bounce on `slot_idx`.
    pub fn start_bounce(&mut self, slot_idx: usize) {
        let amp = self.config.bounce_amplitude;
        let head = self.config.max_headroom;
        if let Some(slot) = self.slots.get_mut(slot_idx) {
            slot.bounce.start(amp, head);
        }
    }

    /// Request graceful stop after the active hop lands.
    pub fn stop_bounce(&mut self, slot_idx: usize) {
        if let Some(slot) = self.slots.get_mut(slot_idx) {
            slot.bounce.stop_after_current_hop();
        }
    }

    /// Insert a new animated ghost slot growing smoothly from weight `0 -> 1`.
    pub fn insert_slot(&mut self, index: usize) {
        let mut weight = DampedSpring::new(0.0, 20.0, 1.05);
        weight.set_target(1.0);
        let idx = index.min(self.slots.len());
        self.slots.insert(
            idx,
            SlotState {
                weight,
                bounce: BounceState::new(),
            },
        );
    }

    /// Begin collapsing a ghost slot smoothly from current weight `-> 0`.
    pub fn remove_slot_animated(&mut self, index: usize) {
        if let Some(slot) = self.slots.get_mut(index) {
            slot.weight.set_target(0.0);
        }
    }

    /// Exact closed-form resting-to-display coordinate mapping:
    /// `X(r) = r + sign(r - p) * (M - 1) * alpha * R * W(min(|r - p| / R, 1))`
    pub fn map_coord(&self, r: f64) -> f64 {
        let alpha = self.hover_alpha.value().clamp(0.0, 1.0);
        let m = self.config.max_scale();
        if alpha <= 0.0 || m <= 1.0 {
            return r;
        }
        let d = r - self.pointer_resting;
        if d == 0.0 {
            return r;
        }
        let radius = self.config.influence_radius();
        let u = (d.abs() / radius).min(1.0);
        let shift = (m - 1.0) * alpha * radius * self.config.kernel.antiderivative(u);
        r + d.signum() * shift
    }

    /// Total resting span of all weighted tiles (excluding outer capsule padding).
    pub fn resting_content_len(&self) -> f64 {
        let s0 = self.config.tile_size;
        let g = self.config.gap;
        let mut total = 0.0;
        let mut active_count = 0.0;
        for slot in &self.slots {
            let w = slot.weight.value().clamp(0.0, 1.0);
            if w > 0.0 {
                total += s0 * w;
                active_count += w;
            }
        }
        if active_count > 1.0 {
            total += g * (active_count - 1.0);
        }
        total
    }

    /// Compute drag-to-reorder insertion index strictly in resting coordinates
    /// so magnified expansion never oscillates drop targets.
    pub fn resting_insertion_index(&self, pointer_resting_pos: f64) -> usize {
        let content_len = self.resting_content_len();
        let mut cursor = -content_len * 0.5;
        let s0 = self.config.tile_size;
        let g = self.config.gap;

        for (i, slot) in self.slots.iter().enumerate() {
            let w = slot.weight.value().clamp(0.0, 1.0);
            let tile_span = s0 * w;
            let midpoint = cursor + tile_span * 0.5;
            if pointer_resting_pos < midpoint {
                return i;
            }
            cursor += tile_span + g * w;
        }
        self.slots.len()
    }

    /// Check whether every active spring and bounce animation is settled within
    /// `0.25` device pixels (`0.25 / dpr` logical pixels).
    pub fn is_settled(&self, dpr: f64) -> bool {
        let dpr_safe = dpr.max(0.5);
        let px_eps = 0.25 / dpr_safe;
        let alpha_eps = (px_eps / self.config.influence_radius().max(1.0)).min(0.002);

        if !self.hover_alpha.is_settled(alpha_eps) {
            return false;
        }
        let weight_eps = (px_eps / self.config.tile_size.max(1.0)).min(0.002);
        for slot in &self.slots {
            if !slot.weight.is_settled(weight_eps) || slot.bounce.is_active() {
                return false;
            }
        }
        true
    }

    /// Advance all springs and bounces analytically by clamped `dt`.
    /// Returns `true` if another frame callback should be scheduled.
    pub fn step(&mut self, dt_secs: f64, dpr: f64) -> bool {
        let dpr_safe = dpr.max(0.5);
        let px_eps = 0.25 / dpr_safe;
        let alpha_eps = (px_eps / self.config.influence_radius().max(1.0)).min(0.002);
        let weight_eps = (px_eps / self.config.tile_size.max(1.0)).min(0.002);

        let mut moving = self.hover_alpha.step(dt_secs, alpha_eps);

        let amp = self.config.bounce_amplitude;
        let head = self.config.max_headroom;
        for slot in &mut self.slots {
            if slot.weight.step(dt_secs, weight_eps) {
                moving = true;
            }
            if slot.bounce.step(dt_secs, amp, head) {
                moving = true;
            }
        }

        // Remove fully collapsed ghost slots once settled at zero.
        self.slots
            .retain(|s| !(s.weight.target() == 0.0 && s.weight.is_settled(weight_eps) && s.weight.value() <= 1e-4));

        moving
    }

    /// Evaluate the exact tile and capsule layout for the current instant.
    pub fn evaluate_layout(&self) -> DockLayoutSnapshot {
        let content_len = self.resting_content_len();
        let rest_start = -content_len * 0.5;
        let rest_end = content_len * 0.5;
        let s0 = self.config.tile_size;
        let g = self.config.gap;

        let mut tiles = Vec::with_capacity(self.slots.len());
        let mut cursor = rest_start;

        for (i, slot) in self.slots.iter().enumerate() {
            let w = slot.weight.value().clamp(0.0, 1.0);
            let tile_rest_w = s0 * w;
            let a = cursor;
            let b = cursor + tile_rest_w;
            let xa = self.map_coord(a);
            let xb = self.map_coord(b);

            tiles.push(TileLayout {
                main_start: xa,
                size: (xb - xa).max(0.0),
                bounce_offset: slot.bounce.offset(),
                opacity: w,
            });

            if i + 1 < self.slots.len() {
                cursor = b + g * w;
            } else {
                cursor = b;
            }
        }

        let disp_start = self.map_coord(rest_start);
        let disp_end = self.map_coord(rest_end);

        DockLayoutSnapshot {
            capsule_start: disp_start - self.config.pad_main,
            capsule_len: (disp_end - disp_start) + self.config.pad_main * 2.0,
            tiles,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernels_have_unit_end_integral_and_compact_support() {
        for kernel in [
            MagnificationKernel::RaisedCosine,
            MagnificationKernel::QuinticSmootherstep,
        ] {
            assert!((kernel.antiderivative(0.0)).abs() < 1e-12);
            assert!((kernel.antiderivative(1.0) - 0.5).abs() < 1e-12);
            assert_eq!(kernel.weight(1.0), 0.0);
            assert_eq!(kernel.weight(1.5), 0.0);

            // Numerical integral cross-check.
            let n = 10_000;
            let du = 1.0 / n as f64;
            let mut sum = 0.0;
            for i in 0..n {
                let u = (i as f64 + 0.5) * du;
                sum += kernel.weight(u) * du;
            }
            assert!((sum - kernel.antiderivative(1.0)).abs() < 1e-5);
        }
    }

    #[test]
    fn zero_cursor_drift_at_pointer() {
        for kernel in [
            MagnificationKernel::RaisedCosine,
            MagnificationKernel::QuinticSmootherstep,
        ] {
            let cfg = PhysicsConfig {
                kernel,
                ..PhysicsConfig::default()
            };
            let mut engine = DockPhysicsEngine::new(cfg, 8);
            engine.hover_alpha.snap(1.0);

            for p in [-180.0, -45.5, 0.0, 27.25, 160.0] {
                engine.pointer_resting = p;
                assert!((engine.map_coord(p) - p).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn monotonicity_and_minimum_gap_preserved_everywhere() {
        let cfg = PhysicsConfig::default();
        let mut engine = DockPhysicsEngine::new(cfg, 9);
        engine.hover_alpha.snap(1.0);

        for sweep in -250..=250 {
            engine.pointer_resting = sweep as f64;
            let layout = engine.evaluate_layout();
            for pair in layout.tiles.windows(2) {
                let gap = pair[1].main_start - (pair[0].main_start + pair[0].size);
                assert!(
                    gap >= cfg.gap - 1e-6,
                    "gap shrunk below resting g={} at p={}: got {}",
                    cfg.gap,
                    sweep,
                    gap
                );
            }
            let max_growth = cfg.max_total_growth();
            let rest_len = engine.resting_content_len();
            let disp_len = layout.capsule_len - cfg.pad_main * 2.0;
            assert!(
                disp_len - rest_len <= max_growth + 1e-6,
                "expansion exceeded pre-allocated slack"
            );
        }
    }

    #[test]
    fn pointer_leave_freezes_p_and_collapses_in_place() {
        let mut engine = DockPhysicsEngine::new(PhysicsConfig::default(), 7);
        engine.set_pointer_resting(33.5);
        for _ in 0..120 {
            engine.step(1.0 / 165.0, 1.0);
        }
        assert!((engine.hover_alpha() - 1.0).abs() < 0.01);

        engine.pointer_leave();
        let frozen_p = engine.pointer_resting();
        while engine.step(1.0 / 165.0, 1.0) {
            assert_eq!(engine.pointer_resting(), frozen_p);
            assert!((engine.map_coord(frozen_p) - frozen_p).abs() < 1e-6);
        }
        assert!(engine.is_settled(1.0));
        assert_eq!(engine.hover_alpha(), 0.0);
    }

    #[test]
    fn three_regime_springs_converge_and_clamp_hitches() {
        for zeta in [0.65, 1.0, 1.35] {
            let mut s = DampedSpring::new(0.0, 18.0, zeta);
            s.set_target(100.0);
            let mut prev = s.value();
            let mut steps = 0;
            while s.step(1.0 / 120.0, 0.25) {
                let cur = s.value();
                if zeta >= 1.0 {
                    assert!(cur >= prev - 1e-9, "overshoot/reversal at zeta={zeta}");
                    assert!(cur <= 100.0001, "overshoot at zeta={zeta}: {cur}");
                }
                prev = cur;
                steps += 1;
                assert!(steps < 1000, "failed to settle at zeta={zeta}");
            }
            assert!(s.is_settled(0.25));
            assert_eq!(s.value(), 100.0);
        }

        // Large dt hitch clamped to 1/30 s.
        let mut s = DampedSpring::new(0.0, 18.0, 1.0);
        s.set_target(100.0);
        assert!(s.step(10.0, 0.25));
        assert!(s.value() > 0.0 && s.value() < 70.0);
    }

    #[test]
    fn bounce_arc_latches_headroom_and_finishes_active_hop() {
        let mut b = BounceState::new();
        b.start(50.0, 30.0); // clamped to headroom 30
        for _ in 0..22 {
            assert!(b.step(0.01, 50.0, 30.0)); // reach apex u = 0.5 without hitting dt clamp
        }
        assert!((b.offset() - 30.0).abs() < 1e-6);

        // Request stop mid-hop: must stay active until hop lands!
        b.stop_after_current_hop();
        assert!(b.is_active());
        for _ in 0..10 {
            assert!(b.step(0.01, 50.0, 30.0));
        }
        assert!(b.offset() > 0.0);

        // Finish landing cleanly.
        while b.step(1.0 / 120.0, 50.0, 30.0) {}
        assert!(!b.is_active());
        assert_eq!(b.offset(), 0.0);
    }

    #[test]
    fn resting_insertion_index_ignores_magnification() {
        let mut engine = DockPhysicsEngine::new(PhysicsConfig::default(), 4);
        engine.hover_alpha.snap(0.0);
        let idx_rest = engine.resting_insertion_index(10.0);

        engine.hover_alpha.snap(1.0);
        engine.pointer_resting = -80.0;
        let idx_mag = engine.resting_insertion_index(10.0);

        assert_eq!(idx_rest, idx_mag);
        assert_eq!(idx_rest, 2);
    }

    #[test]
    fn ghost_slot_removal_collapses_and_prunes() {
        let mut engine = DockPhysicsEngine::new(PhysicsConfig::default(), 4);
        engine.remove_slot_animated(1);
        while engine.step(1.0 / 120.0, 1.0) {}
        assert_eq!(engine.slot_count(), 3);
        assert!(engine.is_settled(1.0));
    }
}
